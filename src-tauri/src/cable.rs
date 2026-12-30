//! Installs VB-CABLE, the virtual output OBS can listen to. Only on the user's request.

use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;

use sha2::{Digest, Sha256};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Threading::{INFINITE, WaitForSingleObject};
use windows::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows::core::{HSTRING, PCWSTR, w};

const URL: &str = "https://download.vb-audio.com/Download_CABLE/VBCABLE_Driver_Pack45.zip";
const SHA256: &str = "b950e39f01af1d04ea623c8f6d8eb9b6ea5c477c637295fabf20631c85116bfb";

pub fn is_cable(device_name: &str) -> bool {
    device_name.contains("VB-Audio Virtual Cable")
}

struct TempDir(PathBuf);
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn windows_tool(name: &str, args: &[&str]) -> Result<(), String> {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let root = std::env::var("SystemRoot").unwrap_or(r"C:\Windows".into());
    let out = Command::new(format!(r"{root}\System32\{name}"))
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("{name} : {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    Err(format!(
        "{name} : {}",
        String::from_utf8_lossy(&out.stderr).trim()
    ))
}

/// Returns once the installer has finished. Windows may still need a restart.
pub fn install() -> Result<(), String> {
    // Never an existing folder: the installer runs as administrator and would load a library left
    // there by another program.
    let now = std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_nanos());
    let path = std::env::temp_dir().join(format!("cascadio-cable-{}-{now}", std::process::id()));
    std::fs::create_dir(&path).map_err(|e| e.to_string())?;
    let dir = TempDir(path);
    let zip = dir.0.join("cable.zip");
    let (zip_s, dir_s) = (zip.display().to_string(), dir.0.display().to_string());

    windows_tool(
        "curl.exe",
        &[
            "-fsSL",
            "--proto",
            "=https",
            "--max-time",
            "60",
            "-o",
            &zip_s,
            URL,
        ],
    )
    .map_err(|e| format!("Téléchargement impossible. {e}"))?;
    let bytes = std::fs::read(&zip).map_err(|e| e.to_string())?;
    let hash: String = Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if hash != SHA256 {
        return Err("Le fichier de VB-Audio a changé : par sécurité, il n'a pas été lancé.".into());
    }
    windows_tool("tar.exe", &["-xf", &zip_s, "-C", &dir_s])?;

    let exe = HSTRING::from(dir.0.join("VBCABLE_Setup_x64.exe").as_path());
    let cwd = HSTRING::from(dir.0.as_path());
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(exe.as_ptr()),
        lpParameters: w!("-i -h"),
        lpDirectory: PCWSTR(cwd.as_ptr()),
        ..Default::default()
    };
    unsafe {
        ShellExecuteExW(&mut info).map_err(|_| "Installation annulée.".to_string())?;
        WaitForSingleObject(info.hProcess, INFINITE);
        let _ = CloseHandle(info.hProcess);
    }
    Ok(())
}
