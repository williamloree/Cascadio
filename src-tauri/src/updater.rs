//! Silent update from this repository's GitHub releases: a higher version is downloaded, its
//! SHA-256 and its signature are checked, and it takes the place of the running file.
//! No signature, or a wrong one: nothing is installed. See docs/mises-a-jour.md.

use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::sync::Mutex;
use windows::Win32::Networking::WinHttp::*;
use windows::core::{PCWSTR, w};

pub const REPO: &str = "williamloree/Cascadio";
pub const APP: &str = env!("CARGO_PKG_NAME");
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Minisign (ed25519) public key of the release signing key.
/// The private key lives outside the repo; see docs/mises-a-jour.md.
pub const PUBLIC_KEY: &str = "RWQK61aYBmOWafzBFzQA8LLOgDPwuo4wGw8vuJbaLdd3ZJk5edRE2nVL";

/// Checks a minisign signature (cascadio.exe.minisig) of `data` against `public_key`. The signed
/// comment names the version: an old release, with its old flaws, cannot be served as a new one.
fn verify(data: &[u8], signature: &str, public_key: &str, tag: &str) -> Result<(), String> {
    let pk = minisign_verify::PublicKey::from_base64(public_key)
        .map_err(|e| format!("public key: {e}"))?;
    let sig = minisign_verify::Signature::decode(signature)
        .map_err(|e| format!("invalid signature file: {e}"))?;
    pk.verify(data, &sig, false)
        .map_err(|e| format!("signature rejected ({e}): update refused"))?;
    if sig.trusted_comment() != format!("{APP} {tag}") {
        return Err("the signature is for another version: update refused".into());
    }
    Ok(())
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

struct Handle(*mut core::ffi::c_void);
impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

const MAX_EXE: usize = 50 << 20;
const MAX_TEXT: usize = 64 << 10;

/// HTTPS GET of at most `max` bytes; redirects (release asset downloads) are followed.
pub fn get(url: &str, max: usize) -> Result<Vec<u8>, String> {
    let rest = url.strip_prefix("https://").ok_or("not an HTTPS url")?;
    let (host, path) = match rest.split_once('/') {
        Some((h, p)) => (h, format!("/{p}")),
        None => (rest, "/".to_string()),
    };
    let (whost, wpath) = (wide(host), wide(&path));
    let agent = wide(&format!("{APP}-updater"));
    unsafe {
        let s = Handle(WinHttpOpen(
            PCWSTR(agent.as_ptr()),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        ));
        if s.0.is_null() {
            return Err("WinHttpOpen".into());
        }
        let c = Handle(WinHttpConnect(
            s.0,
            PCWSTR(whost.as_ptr()),
            INTERNET_DEFAULT_HTTPS_PORT,
            0,
        ));
        if c.0.is_null() {
            return Err("connect failed".into());
        }
        let r = Handle(WinHttpOpenRequest(
            c.0,
            w!("GET"),
            PCWSTR(wpath.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        ));
        if r.0.is_null() {
            return Err("request failed".into());
        }
        WinHttpSendRequest(r.0, None, None, 0, 0, 0).map_err(|e| e.to_string())?;
        WinHttpReceiveResponse(r.0, std::ptr::null_mut()).map_err(|e| e.to_string())?;
        let mut code: u32 = 0;
        let mut len = 4u32;
        WinHttpQueryHeaders(
            r.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut code as *mut u32 as *mut _),
            &mut len,
            std::ptr::null_mut(),
        )
        .map_err(|e| e.to_string())?;
        if code != 200 {
            return Err(format!("HTTP {code}"));
        }
        let mut out = Vec::new();
        loop {
            let mut avail = 0u32;
            WinHttpQueryDataAvailable(r.0, &mut avail).map_err(|e| e.to_string())?;
            if avail == 0 {
                break;
            }
            let start = out.len();
            if start + avail as usize > max {
                return Err(format!("response larger than {max} bytes"));
            }
            out.resize(start + avail as usize, 0);
            let mut read = 0u32;
            WinHttpReadData(r.0, out[start..].as_mut_ptr() as *mut _, avail, &mut read)
                .map_err(|e| e.to_string())?;
            out.truncate(start + read as usize);
        }
        Ok(out)
    }
}

pub fn sha256_hex(data: &[u8]) -> String {
    Sha256::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn parse_ver(v: &str) -> Vec<u64> {
    v.trim_start_matches('v')
        .split('.')
        .map(|p| p.parse().unwrap_or(0))
        .collect()
}

pub fn newer(remote: &str, local: &str) -> bool {
    parse_ver(remote) > parse_ver(local)
}

pub fn data_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join(APP)
}

/// Last version already tried: avoids a loop if a release is mis-versioned.
fn tried_file() -> PathBuf {
    data_dir().join("update_tried.txt")
}

pub enum Outcome {
    UpToDate,
    Installed(String),
}

/// Version installed since the start. Locked during a check: the button and the automatic one
/// never replace the exe together.
static INSTALLED: Mutex<Option<String>> = Mutex::new(None);

/// Looks for a newer release and installs it in place of the running exe. Caller restarts.
pub fn check_and_install() -> Result<Outcome, String> {
    let mut installed = INSTALLED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(tag) = &*installed {
        return Ok(Outcome::Installed(tag.clone()));
    }
    let done = install_latest()?;
    if let Outcome::Installed(tag) = &done {
        *installed = Some(tag.clone());
    }
    Ok(done)
}

fn install_latest() -> Result<Outcome, String> {
    let body = get(
        &format!("https://api.github.com/repos/{REPO}/releases/latest"),
        MAX_TEXT,
    )?;
    let rel: Value = serde_json::from_slice(&body).map_err(|e| e.to_string())?;
    let tag = rel
        .get("tag_name")
        .and_then(Value::as_str)
        .ok_or("release without tag")?
        .to_string();
    if !newer(&tag, VERSION) {
        return Ok(Outcome::UpToDate);
    }
    if std::fs::read_to_string(tried_file()).ok().as_deref() == Some(tag.as_str()) {
        return Ok(Outcome::UpToDate);
    }
    let asset = |name: &str| -> Option<String> {
        rel.get("assets")?
            .as_array()?
            .iter()
            .find(|a| a.get("name").and_then(Value::as_str) == Some(name))?
            .get("browser_download_url")?
            .as_str()
            .map(str::to_string)
    };
    let exe_name = format!("{APP}.exe");
    let exe_url = asset(&exe_name).ok_or(format!("{exe_name} missing from release"))?;
    let sha_url = asset(&format!("{exe_name}.sha256"))
        .ok_or(format!("{exe_name}.sha256 missing from release"))?;
    let expected: String = String::from_utf8_lossy(&get(&sha_url, MAX_TEXT)?)
        .chars()
        .take(64)
        .collect::<String>()
        .to_lowercase();
    let sig_url = asset(&format!("{exe_name}.minisig")).ok_or(format!(
        "{exe_name}.minisig missing from release: update refused"
    ))?;
    let sig = String::from_utf8_lossy(&get(&sig_url, MAX_TEXT)?).into_owned();
    let exe = get(&exe_url, MAX_EXE)?;
    if sha256_hex(&exe) != expected {
        return Err("SHA-256 mismatch: download rejected".into());
    }
    // The SHA-256 only guards against corruption; the signature proves the exe is ours.
    verify(&exe, &sig, PUBLIC_KEY, &tag)?;
    let cur = std::env::current_exe().map_err(|e| e.to_string())?;
    let new = cur.with_extension("exe.new");
    let old = cur.with_extension("exe.old");
    std::fs::write(&new, &exe).map_err(|e| format!("write failed: {e}"))?;
    let _ = std::fs::remove_file(&old);
    // Windows allows renaming a running executable.
    std::fs::rename(&cur, &old).map_err(|e| e.to_string())?;
    if let Err(e) = std::fs::rename(&new, &cur) {
        let _ = std::fs::rename(&old, &cur);
        return Err(e.to_string());
    }
    let _ = std::fs::create_dir_all(data_dir());
    let _ = std::fs::write(tried_file(), &tag);
    Ok(Outcome::Installed(tag))
}

/// Removes the previous exe left by the last update. Call at startup.
pub fn cleanup() {
    if let Ok(cur) = std::env::current_exe() {
        let _ = std::fs::remove_file(cur.with_extension("exe.old"));
        let _ = std::fs::remove_file(cur.with_extension("exe.new"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn versions() {
        assert!(newer("v0.2.0", "0.1.9"));
        assert!(newer("v1.0.0", "0.9.9"));
        assert!(newer("v0.10.0", "0.9.0"));
        assert!(!newer("v0.1.0", "0.1.0"));
        assert!(!newer("v0.0.9", "0.1.0"));
    }
    fn keypair() -> (String, minisign::SecretKey) {
        let kp = minisign::KeyPair::generate_unencrypted_keypair(minisign::KeyAlgorithm::Ed25519)
            .unwrap();
        (kp.pk.to_base64(), kp.sk)
    }

    fn sign(sk: &minisign::SecretKey, data: &[u8]) -> String {
        let data = std::io::Cursor::new(data);
        minisign::sign(None, sk, data, Some("cascadio v9.0.0"), None)
            .unwrap()
            .into_string()
    }

    #[test]
    fn only_our_signature_for_this_version_is_accepted() {
        let exe = b"MZ fake cascadio.exe".to_vec();
        let (pk, sk) = keypair();
        let sig = sign(&sk, &exe);
        assert_eq!(verify(&exe, &sig, &pk, "v9.0.0"), Ok(()));
        // An old release under a new number.
        assert!(verify(&exe, &sig, &pk, "v9.0.1").is_err());
        assert!(verify(&exe, &sig.replace("v9.0.0", "v9.0.1"), &pk, "v9.0.1").is_err());
        // One byte changed.
        let mut bad = exe.clone();
        bad[3] ^= 1;
        assert!(verify(&bad, &sig, &pk, "v9.0.0").is_err());
        // Signed by another key, no signature, and the key of the real releases.
        let (_, other) = keypair();
        assert!(verify(&exe, &sign(&other, &exe), &pk, "v9.0.0").is_err());
        assert!(verify(&exe, "", &pk, "v9.0.0").is_err());
        assert!(minisign_verify::PublicKey::from_base64(PUBLIC_KEY).is_ok());
        assert!(verify(&exe, &sig, PUBLIC_KEY, "v9.0.0").is_err());
    }

    #[test]
    fn sha() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
    /// Checks a real release file against the embedded key:
    /// CASCADIO_TAG=v0.2.0 CASCADIO_EXE=cascadio.exe cargo test signed_file -- --ignored  (reads cascadio.exe.minisig)
    #[test]
    #[ignore]
    fn signed_file() {
        let exe = std::env::var("CASCADIO_EXE").unwrap();
        let data = std::fs::read(&exe).unwrap();
        let sig = std::fs::read_to_string(format!("{exe}.minisig")).unwrap();
        verify(
            &data,
            &sig,
            PUBLIC_KEY,
            &std::env::var("CASCADIO_TAG").unwrap(),
        )
        .unwrap();
    }

    /// Network: cargo test http -- --ignored
    #[test]
    #[ignore]
    fn http() {
        let body = get(&format!("https://api.github.com/repos/{REPO}"), MAX_TEXT).unwrap();
        let v: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(v["full_name"], REPO);
    }
}
