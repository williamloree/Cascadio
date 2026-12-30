//! Windows audio: devices, application sessions and per-application output.

use std::collections::HashMap;
use std::ffi::c_void;

use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::{CloseHandle, PROPERTYKEY};
use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioMeterInformation};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::Threading::*;
use windows::Win32::System::WinRT::{IActivationFactory, RoGetActivationFactory};
use windows::core::{GUID, HRESULT, HSTRING, IUnknown, Interface, PWSTR, Result, w};

pub struct Device {
    pub id: String,
    pub name: String,
    pub volume: Option<IAudioEndpointVolume>,
    pub meter: Option<IAudioMeterInformation>,
    pub raw: IMMDevice,
}

pub struct Session {
    pub pid: u32,
    pub path: String,
    pub device: String,
    pub volume: ISimpleAudioVolume,
    pub meter: IAudioMeterInformation,
}

pub fn init_com() {
    // Fails only when the thread already has COM, which is fine.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
}

pub fn enumerator() -> Result<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}

fn take(s: PWSTR) -> String {
    unsafe {
        let out = s.to_string().unwrap_or_default();
        CoTaskMemFree(Some(s.0 as *const c_void));
        out
    }
}

fn prop(d: &IMMDevice, key: &PROPERTYKEY) -> Result<String> {
    unsafe { Ok(d.OpenPropertyStore(STGM_READ)?.GetValue(key)?.to_string()) }
}

pub fn devices(e: &IMMDeviceEnumerator, flow: EDataFlow) -> Result<Vec<Device>> {
    unsafe {
        let list = e.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)?;
        let mut out = Vec::new();
        for i in 0..list.GetCount()? {
            // A device unplugged during the scan is skipped, not fatal.
            let Ok(raw) = list.Item(i) else { continue };
            let Ok(id) = raw.GetId() else { continue };
            out.push(Device {
                id: take(id),
                name: prop(&raw, &PKEY_Device_FriendlyName).unwrap_or_default(),
                volume: raw.Activate(CLSCTX_ALL, None).ok(),
                meter: raw.Activate(CLSCTX_ALL, None).ok(),
                raw,
            });
        }
        Ok(out)
    }
}

pub fn default_output(e: &IMMDeviceEnumerator) -> Option<String> {
    unsafe {
        Some(take(
            e.GetDefaultAudioEndpoint(eRender, eConsole)
                .ok()?
                .GetId()
                .ok()?,
        ))
    }
}

pub fn sessions(devices: &[Device]) -> Vec<Session> {
    let own = std::process::id();
    let mut paths: HashMap<u32, String> = HashMap::new();
    let mut out = Vec::new();
    for d in devices {
        let _ = (|| -> Result<()> {
            unsafe {
                let m: IAudioSessionManager2 = d.raw.Activate(CLSCTX_ALL, None)?;
                let list = m.GetSessionEnumerator()?;
                for i in 0..list.GetCount()? {
                    let Ok(c) = list.GetSession(i) else { continue };
                    let c2: IAudioSessionControl2 = c.cast()?;
                    let pid = c2.GetProcessId().unwrap_or(0);
                    if pid == 0 || pid == own || c.GetState()? == AudioSessionStateExpired {
                        continue;
                    }
                    let path = paths.entry(pid).or_insert_with(|| process_path(pid));
                    if path.is_empty() {
                        continue;
                    }
                    out.push(Session {
                        pid,
                        path: path.clone(),
                        device: d.id.clone(),
                        volume: c.cast()?,
                        meter: c.cast()?,
                    });
                }
            }
            Ok(())
        })();
    }
    out
}

fn process_path(pid: u32) -> String {
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return String::new();
        };
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let r =
            QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(h);
        if r.is_err() {
            String::new()
        } else {
            String::from_utf16_lossy(&buf[..len as usize])
        }
    }
}

/// pid -> parent pid.
pub fn parents() -> HashMap<u32, u32> {
    let mut out = HashMap::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return out;
        };
        let mut e = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut ok = Process32FirstW(snap, &mut e).is_ok();
        while ok {
            out.insert(e.th32ProcessID, e.th32ParentProcessID);
            ok = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
    }
    out
}

/// The undocumented interface behind Windows' own "Volume mixer" output picker.
/// There is no public API for it; EarTrumpet relies on the same one.
pub struct Policy(IUnknown);

// Windows 11 / 10 21H2 and later, then older Windows 10.
const IIDS: [GUID; 2] = [
    GUID::from_u128(0xab3d4648_e242_459f_b02f_541c70306324),
    GUID::from_u128(0x2a59116d_6c4f_45e0_a74f_707e3fef9258),
];
// 6 IInspectable slots + 19 methods we do not use.
const SET: usize = 25;
const GET: usize = 26;

const PREFIX: &str = r"\\?\SWD#MMDEVAPI#";
const RENDER_SUFFIX: &str = "#{e6327cad-dcec-4949-ae8a-991e976a79d2}";

impl Policy {
    pub fn new() -> Result<Self> {
        unsafe {
            let f: IActivationFactory =
                RoGetActivationFactory(&HSTRING::from("Windows.Media.Internal.AudioPolicyConfig"))?;
            let mut last = HRESULT(0);
            for iid in &IIDS {
                let mut p: *mut c_void = std::ptr::null_mut();
                last = f.query(iid, &mut p);
                if last.is_ok() && !p.is_null() {
                    return Ok(Self(IUnknown::from_raw(p)));
                }
            }
            Err(last.into())
        }
    }

    unsafe fn slot(&self, i: usize) -> *const c_void {
        unsafe { *(*(self.0.as_raw() as *const *const *const c_void)).add(i) }
    }

    /// `None` gives the application back to the Windows default output.
    pub fn set(&self, pid: u32, device: Option<&str>) -> Result<()> {
        type F = unsafe extern "system" fn(*mut c_void, u32, i32, i32, *mut c_void) -> HRESULT;
        let id = device.map_or(HSTRING::new(), |d| {
            HSTRING::from(format!("{PREFIX}{d}{RENDER_SUFFIX}"))
        });
        unsafe {
            let f: F = std::mem::transmute(self.slot(SET));
            let h: *mut c_void = std::mem::transmute_copy(&id);
            for role in [eMultimedia, eConsole] {
                f(self.0.as_raw(), pid, eRender.0, role.0, h).ok()?;
            }
        }
        Ok(())
    }

    /// The output chosen for this application, `None` when it follows the default.
    pub fn get(&self, pid: u32) -> Option<String> {
        type F = unsafe extern "system" fn(*mut c_void, u32, i32, i32, *mut *mut c_void) -> HRESULT;
        unsafe {
            let f: F = std::mem::transmute(self.slot(GET));
            let mut h: *mut c_void = std::ptr::null_mut();
            f(self.0.as_raw(), pid, eRender.0, eMultimedia.0, &mut h)
                .ok()
                .ok()?;
            let s: HSTRING = std::mem::transmute(h);
            let s = s.to_string();
            Some(
                s.strip_prefix(PREFIX)?
                    .strip_suffix(RENDER_SUFFIX)?
                    .to_string(),
            )
        }
    }
}

pub fn thread_priority_pro_audio() {
    let mut idx = 0;
    // Best effort: without it the thread only gets a normal priority.
    let _ = unsafe { AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &mut idx) };
}

/// Name shown to the user ("Google Chrome") and icon as a PNG data URL.
pub fn app_identity(path: &str) -> (String, Option<String>) {
    let file = std::path::Path::new(path);
    let name = file_description(path)
        .or_else(|| Some(file.file_stem()?.to_string_lossy().into_owned()))
        .unwrap_or_default();
    (name, icon(path))
}

fn file_description(path: &str) -> Option<String> {
    use windows::Win32::Storage::FileSystem::*;
    let p = HSTRING::from(path);
    unsafe {
        let size = GetFileVersionInfoSizeW(&p, None);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(&p, None, size, data.as_mut_ptr().cast()).ok()?;
        let query = |key: &HSTRING| -> Option<(*const u16, usize)> {
            let (mut v, mut len) = (std::ptr::null_mut(), 0);
            VerQueryValueW(data.as_ptr().cast(), key, &mut v, &mut len)
                .as_bool()
                .then_some(())?;
            (len > 0).then_some((v as *const u16, len as usize))
        };
        let (lang, n) = query(&HSTRING::from(r"\VarFileInfo\Translation"))?;
        if n < 4 {
            return None;
        }
        let key = format!(
            r"\StringFileInfo\{:04x}{:04x}\FileDescription",
            *lang,
            *lang.add(1)
        );
        let (s, n) = query(&HSTRING::from(key))?;
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(s, n));
        let s = s.trim_end_matches('\0').trim().to_string();
        (!s.is_empty()).then_some(s)
    }
}

fn icon(path: &str) -> Option<String> {
    use base64::Engine;
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::UI::Shell::ExtractIconExW;
    use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO};
    unsafe {
        let mut h = HICON::default();
        ExtractIconExW(&HSTRING::from(path), 0, Some(&mut h), None, 1);
        if h.is_invalid() {
            return None;
        }
        let mut info = ICONINFO::default();
        let got = GetIconInfo(h, &mut info);
        let _ = DestroyIcon(h);
        got.ok()?;
        let mut bm = BITMAP::default();
        GetObjectW(
            info.hbmColor.into(),
            size_of::<BITMAP>() as i32,
            Some((&raw mut bm).cast()),
        );
        let (w, hgt) = (bm.bmWidth, bm.bmHeight);
        let mut px = vec![0u8; (w * hgt * 4).max(0) as usize];
        let mut bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -hgt,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let dc = GetDC(None);
        let lines = GetDIBits(
            dc,
            info.hbmColor,
            0,
            hgt as u32,
            Some(px.as_mut_ptr().cast()),
            &mut bi,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, dc);
        let _ = DeleteObject(info.hbmColor.into());
        let _ = DeleteObject(info.hbmMask.into());
        if lines == 0 || px.is_empty() {
            return None;
        }
        px.as_chunks_mut::<4>()
            .0
            .iter_mut()
            .for_each(|p| p.swap(0, 2));
        let mut out = Vec::new();
        let mut enc = png::Encoder::new(&mut out, w as u32, hgt as u32);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().ok()?.write_image_data(&px).ok()?;
        let b64 = base64::engine::general_purpose::STANDARD.encode(out);
        Some(format!("data:image/png;base64,{b64}"))
    }
}
