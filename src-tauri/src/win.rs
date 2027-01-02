//! Windows audio: devices, application sessions and per-application output.

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::{CloseHandle, FILETIME, PROPERTYKEY};
use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioMeterInformation};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::Threading::*;
use windows::Win32::System::WinRT::{IActivationFactory, RoGetActivationFactory};
use windows::core::{
    GUID, HRESULT, HSTRING, IUnknown, Interface, PCWSTR, PWSTR, Ref, Result, implement, w,
};

pub struct Device {
    pub id: String,
    pub name: String,
    pub volume: Option<IAudioEndpointVolume>,
    pub meter: Option<IAudioMeterInformation>,
    /// Its volume is set in the device itself, not by Windows.
    pub hardware: bool,
    manager: Option<IAudioSessionManager2>,
    watch: Option<IAudioSessionNotification>,
}

impl Drop for Device {
    fn drop(&mut self) {
        if let (Some(m), Some(w)) = (&self.manager, &self.watch) {
            let _ = unsafe { m.UnregisterSessionNotification(w) };
        }
    }
}

pub struct Session {
    pub pid: u32,
    pub path: String,
    pub device: String,
    pub active: bool,
    pub volume: ISimpleAudioVolume,
    pub channels: IChannelAudioVolume,
    pub meter: IAudioMeterInformation,
}

impl Session {
    pub fn channel_volumes(&self) -> Result<Vec<f32>> {
        unsafe {
            let n = self.channels.GetChannelCount()?;
            (0..n).map(|i| self.channels.GetChannelVolume(i)).collect()
        }
    }

    pub fn set_channel_volumes(&self, volume: impl Fn(usize) -> f32) -> Result<()> {
        unsafe {
            for i in 0..self.channels.GetChannelCount()? {
                self.channels
                    .SetChannelVolume(i, volume(i as usize), std::ptr::null())?;
            }
        }
        Ok(())
    }
}

/// Raised by Windows when a device or an application session appears or changes.
#[implement(IMMNotificationClient, IAudioSessionNotification)]
struct Watch(Arc<AtomicBool>);

impl IMMNotificationClient_Impl for Watch_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        self.0.store(true, Relaxed);
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        self.0.store(true, Relaxed);
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        self.0.store(true, Relaxed);
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, _: EDataFlow, _: ERole, _: &PCWSTR) -> Result<()> {
        self.0.store(true, Relaxed);
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

impl IAudioSessionNotification_Impl for Watch_Impl {
    fn OnSessionCreated(&self, _: Ref<IAudioSessionControl>) -> Result<()> {
        self.0.store(true, Relaxed);
        Ok(())
    }
}

/// `changed` becomes true when a device comes, goes or becomes the default one.
pub fn watch_devices(
    e: &IMMDeviceEnumerator,
    changed: &Arc<AtomicBool>,
) -> Result<IMMNotificationClient> {
    let w: IMMNotificationClient = Watch(changed.clone()).into();
    unsafe { e.RegisterEndpointNotificationCallback(&w)? };
    Ok(w)
}

/// Processor time used by a process since it started, in seconds.
fn cpu_seconds(pid: u32) -> Option<f64> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut a, mut b) = (FILETIME::default(), FILETIME::default());
        let (mut kernel, mut user) = (FILETIME::default(), FILETIME::default());
        let r = GetProcessTimes(h, &mut a, &mut b, &mut kernel, &mut user);
        let _ = CloseHandle(h);
        r.ok()?;
        let s = |t: FILETIME| (((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64) as f64;
        Some((s(kernel) + s(user)) / 1e7)
    }
}

/// This program and the web view that draws its windows.
pub fn own_cpu_seconds() -> f64 {
    let (own, parents) = (std::process::id(), parents());
    let mine = |mut pid: u32| {
        (0..8).any(|_| {
            let found = pid == own;
            pid = parents.get(&pid).copied().unwrap_or(0);
            found
        })
    };
    parents
        .keys()
        .filter(|p| mine(**p))
        .filter_map(|p| cpu_seconds(*p))
        .sum()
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

/// `new_session` becomes true when an application starts using one of these devices.
pub fn devices(
    e: &IMMDeviceEnumerator,
    flow: EDataFlow,
    new_session: Option<&Arc<AtomicBool>>,
) -> Result<Vec<Device>> {
    unsafe {
        let list = e.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)?;
        let mut out = Vec::new();
        for i in 0..list.GetCount()? {
            // A device unplugged during the scan is skipped, not fatal.
            let Ok(raw) = list.Item(i) else { continue };
            let Ok(id) = raw.GetId() else { continue };
            let manager = new_session
                .and_then(|_| raw.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None).ok());
            let watch = manager.as_ref().zip(new_session).and_then(|(m, flag)| {
                let w: IAudioSessionNotification = Watch(flag.clone()).into();
                m.RegisterSessionNotification(&w).ok().map(|()| w)
            });
            let volume: Option<IAudioEndpointVolume> = raw.Activate(CLSCTX_ALL, None).ok();
            let own = volume.as_ref().and_then(|v| v.QueryHardwareSupport().ok());
            out.push(Device {
                id: take(id),
                name: prop(&raw, &PKEY_Device_FriendlyName).unwrap_or_default(),
                hardware: own.is_some_and(|s| s & ENDPOINT_HARDWARE_SUPPORT_VOLUME != 0),
                volume,
                meter: raw.Activate(CLSCTX_ALL, None).ok(),
                manager,
                watch,
            });
        }
        Ok(out)
    }
}

/// The volume of an output or a microphone, while it is plugged.
pub fn volume_of(id: &str) -> Result<IAudioEndpointVolume> {
    unsafe {
        let device = enumerator()?.GetDevice(&HSTRING::from(id))?;
        device.Activate(CLSCTX_ALL, None)
    }
}

#[derive(serde::Serialize)]
pub struct Switch {
    pub id: String,
    pub name: String,
    mic: bool,
    pub on: bool,
}

/// Every plugged device, those switched off in Windows included.
pub fn switches() -> Result<Vec<Switch>> {
    unsafe {
        let states = DEVICE_STATE(DEVICE_STATE_ACTIVE.0 | DEVICE_STATE_DISABLED.0);
        let list = enumerator()?.EnumAudioEndpoints(eAll, states)?;
        let one = |i| -> Result<Switch> {
            let d = list.Item(i)?;
            Ok(Switch {
                id: take(d.GetId()?),
                name: prop(&d, &PKEY_Device_FriendlyName)?,
                mic: d.cast::<IMMEndpoint>()?.GetDataFlow()? == eCapture,
                on: d.GetState()? == DEVICE_STATE_ACTIVE,
            })
        };
        Ok((0..list.GetCount()?).filter_map(|i| one(i).ok()).collect())
    }
}

/// Two notes that go down when the microphones are muted, up when they open again.
pub fn mic_notes(muted: bool) {
    let notes = if muted { [660, 440] } else { [440, 660] };
    std::thread::spawn(move || {
        for n in notes {
            let _ = unsafe { windows::Win32::System::Diagnostics::Debug::Beep(n, 90) };
        }
    });
}

/// Calls one method of the interface behind Windows' sound settings, on a device it has just
/// listed. There is no public API for these either.
fn configure(id: &str, slot: usize, value: i32) -> Result<()> {
    const CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
    const CONFIG: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);
    type F = unsafe extern "system" fn(*mut c_void, PCWSTR, i32) -> HRESULT;
    if !switches()?.iter().any(|d| d.id == id) {
        return Err(windows::Win32::Foundation::ERROR_NOT_FOUND.into());
    }
    unsafe {
        let client: IUnknown = CoCreateInstance(&CLIENT, None, CLSCTX_ALL)?;
        let mut p: *mut c_void = std::ptr::null_mut();
        client.query(&CONFIG, &mut p).ok()?;
        let config = IUnknown::from_raw(p);
        let table = *(config.as_raw() as *const *const *const c_void);
        let f: F = std::mem::transmute(*table.add(slot));
        let id = HSTRING::from(id);
        f(config.as_raw(), PCWSTR(id.as_ptr()), value).ok()
    }
}

// 3 IUnknown slots + 10 methods we do not use.
const DEFAULT: usize = 13;
const VISIBLE: usize = 14;

/// What "Disable" does in the sound settings, for the whole of Windows.
pub fn switch(id: &str, on: bool) -> Result<()> {
    configure(id, VISIBLE, on.into())
}

/// Default output or microphone of Windows, for calls too.
pub fn make_default(id: &str) -> Result<()> {
    let mut roles = [eConsole, eMultimedia, eCommunications].into_iter();
    roles.try_for_each(|r| configure(id, DEFAULT, r.0))
}

pub fn default_device(e: &IMMDeviceEnumerator, flow: EDataFlow) -> Option<String> {
    unsafe {
        Some(take(
            e.GetDefaultAudioEndpoint(flow, eConsole)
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
                let Some(m) = &d.manager else { return Ok(()) };
                let list = m.GetSessionEnumerator()?;
                for i in 0..list.GetCount()? {
                    // A session that cannot be read must not hide the next ones.
                    let _ = (|| -> Result<()> {
                        let c = list.GetSession(i)?;
                        let c2: IAudioSessionControl2 = c.cast()?;
                        let pid = c2.GetProcessId().unwrap_or(0);
                        let state = c.GetState()?;
                        if pid == 0 || pid == own || state == AudioSessionStateExpired {
                            return Ok(());
                        }
                        let path = paths.entry(pid).or_insert_with(|| process_path(pid));
                        if path.is_empty() {
                            return Ok(());
                        }
                        out.push(Session {
                            pid,
                            path: path.clone(),
                            device: d.id.clone(),
                            active: state == AudioSessionStateActive,
                            volume: c.cast()?,
                            channels: c.cast()?,
                            meter: c.cast()?,
                        });
                        Ok(())
                    })();
                }
            }
            Ok(())
        })();
    }
    out
}

/// Only the file name when Windows protects the process, as with some games.
pub fn process_path(pid: u32) -> String {
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return process_name(pid);
        };
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let r =
            QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(h);
        if r.is_err() {
            process_name(pid)
        } else {
            String::from_utf16_lossy(&buf[..len as usize])
        }
    }
}

fn process_name(pid: u32) -> String {
    let mut name = String::new();
    each_process(|e| {
        if e.th32ProcessID == pid {
            let len = e.szExeFile.iter().position(|c| *c == 0);
            name = String::from_utf16_lossy(&e.szExeFile[..len.unwrap_or(e.szExeFile.len())]);
        }
    });
    name
}

/// pid -> parent pid.
pub fn parents() -> HashMap<u32, u32> {
    let mut out = HashMap::new();
    each_process(|e| {
        out.insert(e.th32ProcessID, e.th32ParentProcessID);
    });
    out
}

fn each_process(mut f: impl FnMut(&PROCESSENTRY32W)) {
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return;
        };
        let mut e = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut ok = Process32FirstW(snap, &mut e).is_ok();
        while ok {
            f(&e);
            ok = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
    }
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
            let s = s.to_string_lossy();
            Some(
                s.strip_prefix(PREFIX)?
                    .strip_suffix(RENDER_SUFFIX)?
                    .to_string(),
            )
        }
    }
}

/// Left and right, the centre counting for both.
pub fn levels(m: &IAudioMeterInformation) -> [f32; 2] {
    unsafe {
        let mut v = vec![0f32; m.GetMeteringChannelCount().unwrap_or(0) as usize];
        if v.is_empty() || m.GetChannelsPeakValues(&mut v).is_err() {
            return [0.0; 2];
        }
        let centre = v.get(2).copied().unwrap_or(0.0);
        [
            v[0].max(centre),
            v.get(1).copied().unwrap_or(v[0]).max(centre),
        ]
    }
}

/// "2026-12-30 15h04m22", local time.
pub fn timestamp() -> String {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    format!(
        "{}-{:02}-{:02} {:02}h{:02}m{:02}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    )
}

/// Returns when the process has ended, or after 15 seconds.
pub fn wait_for_exit(pid: u32) {
    unsafe {
        if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            WaitForSingleObject(h, 15_000);
            let _ = CloseHandle(h);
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
        // The length is written in the program's file, which may lie: stay inside `data`.
        let left = data.as_ptr_range().end as usize - s as usize;
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(s, n.min(left / 2)));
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

const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const RUN_NAME: PCWSTR = w!("Cascadio");

pub fn starts_with_windows() -> bool {
    use windows::Win32::System::Registry::*;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN,
            RUN_NAME,
            RRF_RT_REG_SZ,
            None,
            None,
            None,
        )
    }
    .is_ok()
}

pub fn start_with_windows(on: bool) -> std::result::Result<(), String> {
    use windows::Win32::System::Registry::*;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    // The quotes matter: without them, a path with a space may start another program.
    let line = HSTRING::from(format!("\"{}\" --minimized", exe.display()));
    let done = unsafe {
        if on {
            let size = (line.len() as u32 + 1) * 2;
            let data = Some(line.as_ptr() as *const c_void);
            RegSetKeyValueW(HKEY_CURRENT_USER, RUN, RUN_NAME, REG_SZ.0, data, size)
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, RUN_NAME)
        }
    };
    done.ok().map_err(|e| e.to_string())
}

/// Windows' own file picker. `save`: the name offered for a new file, else an existing one is
/// opened. `None` when it is cancelled.
pub fn pick_file(
    owner: isize,
    save: Option<String>,
    label: &str,
    extension: &str,
) -> std::result::Result<Option<std::path::PathBuf>, String> {
    use windows::Win32::Foundation::{ERROR_CANCELLED, HWND};
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::Win32::UI::Shell::*;
    let pattern = HSTRING::from(format!("*.{extension}"));
    let (label, extension) = (HSTRING::from(label), HSTRING::from(extension));
    let pick = move || -> Result<Option<std::path::PathBuf>> {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
            let class = if save.is_some() {
                &FileSaveDialog
            } else {
                &FileOpenDialog
            };
            let d: IFileDialog = CoCreateInstance(class, None, CLSCTX_ALL)?;
            d.SetFileTypes(&[COMDLG_FILTERSPEC {
                pszName: PCWSTR(label.as_ptr()),
                pszSpec: PCWSTR(pattern.as_ptr()),
            }])?;
            d.SetDefaultExtension(&extension)?;
            d.SetOptions(d.GetOptions()? | FOS_FORCEFILESYSTEM)?;
            if let Some(name) = save {
                d.SetFileName(&HSTRING::from(name))?;
            }
            match d.Show(Some(HWND(owner as *mut c_void))) {
                Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => return Ok(None),
                r => r?,
            }
            Ok(Some(
                take(d.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?).into(),
            ))
        }
    };
    // This window needs a thread of its own kind, see COINIT_APARTMENTTHREADED.
    let done = std::thread::spawn(pick).join();
    let done = done.map_err(|_| "le choix du fichier a échoué".to_string())?;
    done.map_err(|e| format!("le choix du fichier a échoué : {e}"))
}
