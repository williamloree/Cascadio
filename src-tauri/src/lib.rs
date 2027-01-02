mod auth;
mod backup;
pub mod cable;
mod cast;
pub mod dsp;
pub mod engine;
pub mod mixer;
pub mod model;
pub mod plan;
pub mod sounds;
pub mod tablet;
pub mod tabs;
mod updater;
pub mod voice;
pub mod win;

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, RunEvent, WebviewWindow, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

use engine::{Cmd, Shared, State};
use model::{Config, Graph, Kind, Shortcut};
use sounds::Sound;
use tablet::{Does, Tablet};
use voice::Preset;

struct Ctx {
    shared: Arc<Shared>,
    tx: Mutex<Sender<Cmd>>,
    engine: Mutex<Option<JoinHandle<()>>>,
    tablet: tablet::Server,
    cast: cast::Server,
    tabs: tabs::Server,
    /// When the small window last hid itself, in ms.
    mini_hidden: AtomicU64,
    /// Restarting on a new version: the apps keep their outputs meanwhile.
    updating: AtomicBool,
    /// Asked with the button: the window comes back.
    reopen: AtomicBool,
}

type Ctxt<'a> = tauri::State<'a, Ctx>;

impl Ctx {
    fn send(&self, cmd: Cmd) {
        // The engine only stops after a startup error it has already published.
        let _ = self.tx.lock().unwrap().send(cmd);
    }

    fn dir(&self) -> &std::path::Path {
        self.shared
            .path
            .parent()
            .unwrap_or(std::path::Path::new("."))
    }

    fn sounds_dir(&self) -> std::path::PathBuf {
        self.shared.path.with_file_name("sounds")
    }

    fn images_dir(&self) -> std::path::PathBuf {
        self.shared.path.with_file_name("images")
    }
}

/// Name of this PC on the phones, while the YouTube block is in use.
fn cast_name(c: &Config) -> Option<String> {
    let block = c.graph.nodes.iter().find(|n| n.kind == Kind::Cast);
    block.filter(|_| c.enabled).map(|n| n.name.clone())
}

#[derive(Clone, Serialize)]
struct VoiceChoice {
    #[serde(flatten)]
    voice: Preset,
    /// Made by the user.
    own: bool,
}

#[derive(Clone, Serialize)]
struct Settings {
    graph: Graph,
    enabled: bool,
    profile: String,
    /// The other setups.
    profiles: Vec<String>,
    sounds: Vec<Sound>,
    voices: Vec<VoiceChoice>,
    shortcuts: Vec<Shortcut>,
    tablet: Tablet,
    /// Receives the sound of browser tabs.
    tabs: bool,
    version: &'static str,
}

impl From<&Config> for Settings {
    fn from(c: &Config) -> Self {
        let choice = |own| {
            move |v: &Preset| VoiceChoice {
                voice: v.clone(),
                own,
            }
        };
        let ready = voice::PRESETS.iter().map(choice(false));
        Self {
            graph: c.graph.clone(),
            enabled: c.enabled,
            profile: c.profile.clone(),
            profiles: c.profiles.keys().cloned().collect(),
            sounds: c.sounds.clone(),
            voices: ready.chain(c.voices.iter().map(choice(true))).collect(),
            shortcuts: c.shortcuts.clone(),
            tablet: c.tablet.clone(),
            tabs: c.tabs,
            version: updater::VERSION,
        }
    }
}

fn update(
    app: &AppHandle,
    ctx: &Ctx,
    from: Option<&str>,
    change: impl FnOnce(&mut Config) -> Result<(), String>,
) -> Result<(), String> {
    let (settings, cast) = {
        let mut c = ctx.shared.config.lock().unwrap();
        change(&mut c)?;
        c.save(&ctx.shared.path)?;
        (Settings::from(&*c), cast_name(&c))
    };
    ctx.send(Cmd::Apply);
    // The window that made the change already shows it, and may have moved on since.
    for label in app
        .webview_windows()
        .keys()
        .filter(|l| Some(l.as_str()) != from)
    {
        app.emit_to(label, "settings", &settings)
            .map_err(|e| e.to_string())?;
    }
    ctx.cast.set(cast.as_deref())
}

#[tauri::command]
fn get_settings(ctx: Ctxt) -> Settings {
    Settings::from(&*ctx.shared.config.lock().unwrap())
}

#[tauri::command]
fn get_state(ctx: Ctxt) -> State {
    ctx.shared.state.lock().unwrap().clone()
}

#[tauri::command]
fn save_graph(app: AppHandle, win: WebviewWindow, ctx: Ctxt, graph: Graph) -> Result<(), String> {
    graph.check()?;
    update(&app, &ctx, Some(win.label()), |c| {
        c.graph = graph;
        Ok(())
    })
}

#[tauri::command]
fn open_profile(app: AppHandle, ctx: Ctxt, name: String) -> Result<(), String> {
    update(&app, &ctx, None, |c| c.open_profile(&name))
}

#[tauri::command]
fn rename_profile(app: AppHandle, ctx: Ctxt, name: String) -> Result<(), String> {
    update(&app, &ctx, None, |c| c.rename_profile(&name))
}

#[tauri::command]
fn delete_profile(app: AppHandle, ctx: Ctxt, name: String) -> Result<(), String> {
    update(&app, &ctx, None, |c| {
        c.profiles.remove(&name);
        Ok(())
    })
}

#[tauri::command]
fn record(ctx: Ctxt, id: String, on: bool) {
    ctx.send(Cmd::Record { id, on });
}

#[tauri::command]
fn open_recordings(ctx: Ctxt) -> Result<(), String> {
    let dir = &ctx.shared.recordings;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    open_folder(dir)
}

fn open_folder(dir: &std::path::Path) -> Result<(), String> {
    let root = std::env::var("SystemRoot").unwrap_or(r"C:\Windows".into());
    let open = std::process::Command::new(format!(r"{root}\explorer.exe"))
        .arg(dir)
        .spawn();
    open.map(drop).map_err(|e| e.to_string())
}

#[tauri::command]
fn set_tabs(app: AppHandle, ctx: Ctxt, on: bool) -> Result<(), String> {
    ctx.tabs.set(on)?;
    update(&app, &ctx, None, |c| {
        c.tabs = on;
        Ok(())
    })
}

/// Shows the folder of the extension, and gives its path.
#[tauri::command]
fn open_extension(ctx: Ctxt) -> Result<String, String> {
    let dir = tabs::write_extension(ctx.dir())?;
    open_folder(&dir)?;
    Ok(dir.display().to_string())
}

#[tauri::command(async)]
fn search_sounds(query: String) -> Result<Vec<sounds::Found>, String> {
    sounds::search(&query)
}

#[tauri::command(async)]
fn try_sound(path: String) -> Result<(), String> {
    sounds::try_out(&path)
}

#[tauri::command(async)]
fn add_sound(app: AppHandle, ctx: Ctxt, name: String, path: String) -> Result<(), String> {
    let file = sounds::download(&path, &ctx.sounds_dir())?;
    update(&app, &ctx, None, |c| {
        sounds::add(&mut c.sounds, &name, file);
        Ok(())
    })
}

#[tauri::command]
fn remove_sound(app: AppHandle, ctx: Ctxt, name: String) -> Result<(), String> {
    let mut file = None;
    update(&app, &ctx, None, |c| {
        file = sounds::find(&c.sounds, &name).map(|s| s.file.clone());
        c.sounds.retain(|s| Some(&s.file) != file.as_ref());
        c.clean();
        Ok(())
    })?;
    listen_to_keys(&app);
    if let Some(f) = file {
        let _ = std::fs::remove_file(sounds::file_path(&ctx.sounds_dir(), &f));
    }
    Ok(())
}

#[tauri::command(async)]
fn play_sound(ctx: Ctxt, name: String) -> Result<(), String> {
    let sound = sounds::find(&ctx.shared.config.lock().unwrap().sounds, &name).cloned();
    let sound = sound.ok_or_else(|| format!("aucun son ne s'appelle « {name} »"))?;
    sounds::play(&ctx.sounds_dir(), &sound)
}

#[tauri::command]
fn stop_sounds() {
    sounds::BOARD.lock().unwrap().stop();
}

#[tauri::command]
fn set_tablet(app: AppHandle, ctx: Ctxt, tablet: Tablet) -> Result<(), String> {
    if tablet.on {
        ctx.tablet.start(Arc::new(OnTablet(app.clone())))?;
    } else {
        ctx.tablet.stop();
    }
    update(&app, &ctx, None, |c| {
        c.tablet = tablet;
        c.clean();
        Ok(())
    })
}

#[tauri::command(async)]
fn add_image(ctx: Ctxt, data: Vec<u8>) -> Result<String, String> {
    tablet::save_image(&ctx.images_dir(), &data)
}

#[tauri::command(async)]
fn get_image(ctx: Ctxt, name: String) -> Option<String> {
    use base64::Engine;
    let data = std::fs::read(tablet::image_path(&ctx.images_dir(), &name)?).ok()?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(data);
    Some(format!("data:image/webp;base64,{b64}"))
}

#[tauri::command]
fn tablet_info(ctx: Ctxt) -> tablet::Info {
    ctx.tablet.info()
}

#[tauri::command]
fn renew_tablet_code(ctx: Ctxt) {
    ctx.tablet.renew();
}

/// Nothing when the block is not in the open setup.
fn block_button(graph: &Graph, b: &tablet::Button) -> Option<serde_json::Value> {
    let node = graph.node(&b.target)?;
    // The microphone at the top of what goes through a switch.
    let mut from = graph.chosen(node).filter(|_| node.kind == Kind::Switch);
    while let Some(up) = from.and_then(|id| graph.inputs(id).first().copied()) {
        from = Some(up);
    }
    Some(serde_json::json!({
        "row": b.row, "col": b.col, "color": b.color, "does": b.does, "target": b.target,
        "image": b.image, "label": node.name, "on": !node.off,
        "level": (node.kind == Kind::Gain).then(|| node.param("level")),
        "from": from.and_then(|id| graph.node(id)).map(|n| &n.name),
        "switch": node.kind == Kind::Switch,
    }))
}

/// Nothing while the device is unplugged.
fn device_button(b: &tablet::Button, names: &[win::Switch]) -> Option<serde_json::Value> {
    let device = names.iter().find(|d| d.id == b.target && d.on)?;
    let ctl = win::volume_of(&b.target).ok()?;
    let (volume, muted) = unsafe {
        (
            ctl.GetMasterVolumeLevelScalar().ok()?,
            ctl.GetMute().ok()?.as_bool(),
        )
    };
    Some(serde_json::json!({
        "row": b.row, "col": b.col, "color": b.color, "does": b.does, "target": b.target,
        "image": b.image, "label": device.name, "on": muted,
        "percent": (b.does == Does::Volume).then_some(volume * 100.0),
    }))
}

/// A button of the tablet, or a shortcut.
fn act(
    app: &AppHandle,
    c: Config,
    does: Does,
    target: &str,
    value: Option<f32>,
) -> Result<(), String> {
    let ctx = app.state::<Ctx>();
    // Said here, because nobody looks at the PC.
    let linked = |kind| {
        let mut nodes = c.graph.nodes.iter().filter(|n| n.kind == kind);
        nodes.any(|n| c.graph.links.iter().any(|l| l.from == n.id))
    };
    match does {
        Does::Stop => stop_sounds(),
        Does::Mic => ctx.send(Cmd::ToggleMics),
        Does::Volume | Does::Mute => {
            win::init_com();
            let change = || -> windows::core::Result<()> {
                let (ctl, none) = (win::volume_of(target)?, std::ptr::null());
                unsafe {
                    match (does, value) {
                        (Does::Mute, _) => ctl.SetMute(!ctl.GetMute()?.as_bool(), none),
                        (_, Some(v)) => {
                            ctl.SetMasterVolumeLevelScalar((v / 100.0).clamp(0.0, 1.0), none)
                        }
                        _ => Ok(()),
                    }
                }
            };
            change().map_err(|_| "cet appareil est débranché")?;
        }
        _ if !c.enabled => return Err("Cascadio est arrêté sur le PC".into()),
        Does::Sound if !linked(Kind::Sounds) => {
            return Err("Sur le PC, relie la soundboard à une sortie".into());
        }
        Does::Voice if !linked(Kind::Voice) => {
            return Err("Sur le PC, place le modificateur de voix après ton micro".into());
        }
        Does::Sound => {
            let sound = c.sounds.iter().find(|s| s.file == target);
            sounds::play(&ctx.sounds_dir(), sound.ok_or("ce son n'existe plus")?)?;
        }
        Does::Block => update(app, &ctx, None, |c| c.graph.press(target, value))?,
        Does::Voice => {
            let preset = voice::find(&c.voices, target).ok_or("cette voix n'existe plus")?;
            update(app, &ctx, None, |c| {
                let voices = c.graph.nodes.iter_mut().filter(|n| n.kind == Kind::Voice);
                for n in voices {
                    n.params = preset.params().map(|(k, v)| (k.into(), v)).into();
                    n.off = false;
                }
                Ok(())
            })?;
        }
    }
    Ok(())
}

/// Asks Windows for the shortcuts of the settings, and only those. On the main thread, always:
/// the plugin may block when two threads change them together.
fn listen_to_keys(app: &AppHandle) {
    let ctx = app.state::<Ctx>();
    let all = ctx.shared.config.lock().unwrap().shortcuts.clone();
    let keys = app.global_shortcut();
    if let Err(e) = keys.unregister_all() {
        eprintln!("shortcuts: {e}");
    }
    for s in all {
        let name = s.keys.clone();
        let done = keys.on_shortcut(name.as_str(), move |app, _, e| {
            if e.state != ShortcutState::Pressed {
                return;
            }
            let (app, s) = (app.clone(), s.clone());
            // Reading a sound must not hold up the windows.
            std::thread::spawn(move || {
                let c = app.state::<Ctx>().shared.config.lock().unwrap().clone();
                if let Err(e) = act(&app, c, s.does, &s.target, None) {
                    eprintln!("shortcut {}: {e}", s.keys);
                }
            });
        });
        if let Err(e) = done {
            eprintln!("shortcut {name}: {e}");
        }
    }
}

/// `keys`: nothing to remove the shortcut. Not `async`, see `listen_to_keys`.
#[tauri::command]
fn set_shortcut(
    app: AppHandle,
    ctx: Ctxt,
    does: Does,
    target: String,
    keys: Option<String>,
) -> Result<(), String> {
    let mut all = ctx.shared.config.lock().unwrap().shortcuts.clone();
    all.retain(|s| s.does != does || s.target != target);
    if let Some(keys) = keys {
        if !model::keys_ok(&keys) {
            return Err("ce raccourci n'est pas possible".into());
        }
        if all.iter().any(|s| s.keys == keys) {
            return Err("Ce raccourci sert déjà ici, pour autre chose.".into());
        }
        let windows = app.global_shortcut();
        if !windows.is_registered(keys.as_str()) {
            windows
                .register(keys.as_str())
                .map_err(|_| "Un autre programme utilise déjà ce raccourci.")?;
        }
        all.push(Shortcut { keys, does, target });
    }
    let done = update(&app, &ctx, None, |c| {
        c.shortcuts = all;
        c.clean();
        Ok(())
    });
    listen_to_keys(&app);
    done
}

#[tauri::command]
fn save_voice(app: AppHandle, ctx: Ctxt, voice: Preset) -> Result<(), String> {
    update(&app, &ctx, None, |c| voice::save(&mut c.voices, voice))
}

#[tauri::command]
fn remove_voice(app: AppHandle, ctx: Ctxt, name: String) -> Result<(), String> {
    update(&app, &ctx, None, |c| {
        c.voices.retain(|v| v.name != name);
        c.clean();
        Ok(())
    })?;
    listen_to_keys(&app);
    Ok(())
}

fn owner(win: &WebviewWindow) -> isize {
    win.hwnd().map_or(0, |h| h.0 as isize)
}

const VOICE_FILE: (&str, &str) = ("Voix Cascadio", "cascadio-voix");
const BACKUP_FILE: (&str, &str) = ("Sauvegarde Cascadio", "cascadio");

#[tauri::command(async)]
fn export_voice(win: WebviewWindow, ctx: Ctxt, name: String) -> Result<(), String> {
    let voice = voice::find(&ctx.shared.config.lock().unwrap().voices, &name).cloned();
    let voice = voice.ok_or("cette voix n'existe plus")?;
    let file = name.replace(['\\', '/', ':', '*', '?', '"', '<', '>', '|'], "_");
    let Some(path) = win::pick_file(owner(&win), Some(file), VOICE_FILE.0, VOICE_FILE.1)? else {
        return Ok(());
    };
    let text = serde_json::to_string_pretty(&voice).map_err(|e| e.to_string())?;
    std::fs::write(path, text).map_err(|e| format!("voix non enregistrée : {e}"))
}

#[tauri::command(async)]
fn import_voice(app: AppHandle, win: WebviewWindow, ctx: Ctxt) -> Result<(), String> {
    let Some(path) = win::pick_file(owner(&win), None, VOICE_FILE.0, VOICE_FILE.1)? else {
        return Ok(());
    };
    let size = std::fs::metadata(&path).map_err(|e| e.to_string())?.len();
    let text = (size < 10_000).then(|| std::fs::read(&path).ok()).flatten();
    let voice = text.and_then(|t| serde_json::from_slice(&t).ok());
    let voice = voice.ok_or("ce fichier n'est pas une voix de Cascadio")?;
    update(&app, &ctx, None, |c| voice::import(&mut c.voices, voice))
}

/// False when it is cancelled.
#[tauri::command(async)]
fn export_backup(win: WebviewWindow, ctx: Ctxt) -> Result<bool, String> {
    let name = Some("Cascadio".to_string());
    let Some(path) = win::pick_file(owner(&win), name, BACKUP_FILE.0, BACKUP_FILE.1)? else {
        return Ok(false);
    };
    let c = ctx.shared.config.lock().unwrap().clone();
    backup::write(&path, c, ctx.dir()).map(|()| true)
}

/// Replaces everything. Gives the file where the former settings are kept, or nothing when it is
/// cancelled.
#[tauri::command(async)]
fn restore_backup(app: AppHandle, win: WebviewWindow, ctx: Ctxt) -> Result<Option<String>, String> {
    let Some(path) = win::pick_file(owner(&win), None, BACKUP_FILE.0, BACKUP_FILE.1)? else {
        return Ok(None);
    };
    restore(&app, &ctx, &path).map(Some)
}

fn restore(app: &AppHandle, ctx: &Ctx, path: &std::path::Path) -> Result<String, String> {
    let kept = ctx.dir().join("avant-restauration.cascadio");
    // The former settings first, read after: restoring `kept` itself must work.
    let old = ctx.shared.config.lock().unwrap().clone();
    let tmp = ctx.dir().join("avant-restauration.nouveau");
    backup::write(&tmp, old, ctx.dir())?;
    let new = backup::read(path, ctx.dir()).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })?;
    std::fs::rename(&tmp, &kept).map_err(|e| e.to_string())?;
    update(app, ctx, None, |c| {
        let old = std::mem::replace(c, new);
        // Those belong to this PC; a file must not open the tablet page either.
        (c.previous, c.silenced) = (old.previous, old.silenced);
        (c.enabled, c.tablet.on, c.tabs) = (old.enabled, old.tablet.on, old.tabs);
        Ok(())
    })?;
    let handle = app.clone();
    app.run_on_main_thread(move || listen_to_keys(&handle))
        .map_err(|e| e.to_string())?;
    Ok(kept.display().to_string())
}

struct OnTablet(AppHandle);

impl tablet::Host for OnTablet {
    fn grid(&self) -> serde_json::Value {
        let ctx = self.0.state::<Ctx>();
        let c = ctx.shared.config.lock().unwrap().clone();
        let device = |b: &tablet::Button| matches!(b.does, Does::Volume | Does::Mute);
        let mut devices = vec![];
        if c.tablet.buttons.iter().any(device) {
            win::init_com();
            devices = win::switches().unwrap_or_default();
        }
        let block = c.graph.nodes.iter().find(|n| n.kind == Kind::Voice);
        let buttons = c.tablet.buttons.iter().filter_map(|b| {
            let voice = voice::find(&c.voices, &b.target).filter(|_| b.does == Does::Voice);
            let on = voice.zip(block).is_some_and(|(v, n)| {
                let mut params = v.params().into_iter();
                params.all(|(k, x)| n.param(k) == x)
            });
            if b.does == Does::Block {
                return block_button(&c.graph, b);
            }
            if device(b) {
                return device_button(b, &devices);
            }
            let label = b.label(&c.sounds, &c.voices)?;
            Some(serde_json::json!({
                "row": b.row, "col": b.col, "color": b.color, "does": b.does,
                "target": b.target, "image": b.image, "label": label, "on": on,
            }))
        });
        serde_json::json!({
            "rows": c.tablet.rows, "cols": c.tablet.cols, "buttons": buttons.collect::<Vec<_>>(),
        })
    }

    fn press(&self, does: Does, target: &str, value: Option<f32>) -> Result<(), String> {
        let ctx = self.0.state::<Ctx>();
        let c = ctx.shared.config.lock().unwrap().clone();
        let mut all = c.tablet.buttons.iter();
        if !all.any(|b| b.does == does && b.target == target) {
            return Err("ce bouton n'existe plus".into());
        }
        act(&self.0, c, does, target, value)
    }

    fn file(&self, path: &str) -> Option<(Vec<u8>, String)> {
        let f = self.0.asset_resolver().get(path.into())?;
        Some((f.bytes, f.mime_type))
    }

    fn image(&self, name: &str) -> Option<Vec<u8>> {
        let dir = self.0.state::<Ctx>().images_dir();
        std::fs::read(tablet::image_path(&dir, name)?).ok()
    }
}

#[tauri::command]
fn set_enabled(app: AppHandle, ctx: Ctxt, enabled: bool) -> Result<(), String> {
    update(&app, &ctx, None, |c| {
        c.enabled = enabled;
        Ok(())
    })
}

#[tauri::command]
fn set_app(ctx: Ctxt, exe: String, volume: Option<f32>, muted: Option<bool>) {
    ctx.send(Cmd::App { exe, volume, muted });
}

#[tauri::command]
fn set_device(ctx: Ctxt, id: String, volume: Option<f32>, muted: Option<bool>) {
    ctx.send(Cmd::Device { id, volume, muted });
}

#[tauri::command(async)]
fn list_devices() -> Result<Vec<win::Switch>, String> {
    win::init_com();
    win::switches().map_err(|e| format!("appareils illisibles : {e}"))
}

#[tauri::command(async)]
fn switch_device(id: String, on: bool) -> Result<(), String> {
    win::init_com();
    win::switch(&id, on).map_err(|e| format!("Windows refuse de changer cet appareil : {e}"))
}

#[tauri::command(async)]
fn make_default(id: String) -> Result<(), String> {
    win::init_com();
    win::make_default(&id).map_err(|e| format!("Windows refuse cet appareil par défaut : {e}"))
}

#[tauri::command(async)]
fn toggle_video(app: AppHandle) -> Result<(), String> {
    cast::toggle(&app)
}

#[tauri::command]
fn app_icon(ctx: Ctxt, exe: String) -> Option<String> {
    ctx.shared.identities.lock().unwrap().get(&exe)?.1.clone()
}

/// The version just installed, or nothing when this one is the latest.
#[tauri::command(async)]
fn check_update() -> Result<Option<String>, String> {
    if cfg!(debug_assertions) {
        return Err("version de développement, jamais remplacée".into());
    }
    match updater::check_and_install() {
        Ok(updater::Outcome::Installed(tag)) => Ok(Some(tag)),
        Ok(updater::Outcome::UpToDate) => Ok(None),
        Err(e) => Err(format!("mise à jour impossible : {e}")),
    }
}

#[tauri::command]
fn restart(app: AppHandle, ctx: Ctxt) {
    ctx.reopen.store(true, Ordering::Relaxed);
    ctx.updating.store(true, Ordering::Relaxed);
    app.exit(0);
}

#[tauri::command(async)]
fn install_cable() -> Result<(), String> {
    cable::install()
}

#[tauri::command]
fn get_autostart() -> bool {
    win::starts_with_windows()
}

#[tauri::command]
fn set_autostart(on: bool) -> Result<(), String> {
    win::start_with_windows(on)
}

#[tauri::command]
fn open_main(app: AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn toggle_mini(app: &AppHandle, click: PhysicalPosition<f64>) {
    let Some(w) = app.get_webview_window("mini") else {
        return;
    };
    // Clicking the icon first takes the focus away, which hides the window: do not reopen it.
    if now_ms() - app.state::<Ctx>().mini_hidden.load(Ordering::Relaxed) < 300 {
        return;
    }
    let (Ok(size), Ok(Some(screen))) = (w.outer_size(), app.monitor_from_point(click.x, click.y))
    else {
        return;
    };
    let area = screen.work_area();
    let (left, top) = (area.position.x, area.position.y);
    let right = left + area.size.width as i32 - size.width as i32 - 12;
    let bottom = top + area.size.height as i32 - size.height as i32 - 12;
    let x = (click.x as i32 - size.width as i32 / 2)
        .min(right)
        .max(left);
    let y = (click.y as i32).min(bottom).max(top);
    let _ = w.set_position(PhysicalPosition::new(x, y));
    let _ = w.show();
    let _ = w.set_focus();
}

fn setup_tray(app: &tauri::App) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Ouvrir le schéma", true, None::<&str>)?;
    let pause = MenuItem::with_id(app, "pause", "Pause / reprise", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quitter", true, None::<&str>)?;
    let mut tray = TrayIconBuilder::with_id("main")
        .tooltip("Cascadio")
        .menu(&Menu::with_items(app, &[&open, &pause, &quit])?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, e| match e.id().as_ref() {
            "open" => open_main(app.clone()),
            "pause" => {
                if let Err(e) = update(app, &app.state::<Ctx>(), None, |c| {
                    c.enabled = !c.enabled;
                    Ok(())
                }) {
                    eprintln!("pause: {e}");
                }
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, e| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                position,
                ..
            } = e
            {
                toggle_mini(tray.app_handle(), position);
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

/// A red dot on the icon near the clock: the window is closed most of the time.
fn show_mics(app: &AppHandle, muted: bool) {
    let handle = app.clone();
    // Never waited for: at the end, the main thread waits for the engine, which calls this.
    let _ = app.run_on_main_thread(move || {
        let (Some(tray), Some(icon)) = (handle.tray_by_id("main"), handle.default_window_icon())
        else {
            return;
        };
        let (w, h) = (icon.width(), icon.height());
        let mut px = icon.rgba().to_vec();
        if muted {
            red_dot(&mut px, w);
        }
        let _ = tray.set_icon(Some(tauri::image::Image::new_owned(px, w, h)));
        let text = if muted {
            "Cascadio : micro coupé"
        } else {
            "Cascadio"
        };
        let _ = tray.set_tooltip(Some(text));
    });
}

/// In the bottom right corner, with a white edge. `px`: a square picture, four bytes a point.
fn red_dot(px: &mut [u8], side: u32) {
    let (r, c) = (side as f32 * 0.28, side as f32 * 0.72 - 0.5);
    for (i, p) in px.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = ((i as u32 % side) as f32, (i as u32 / side) as f32);
        let d = (x - c).hypot(y - c);
        if d <= r {
            let edge = d > r * 0.75;
            *p = if edge { [255; 4] } else { [226, 44, 44, 255] };
        }
    }
}

fn any_window(app: &AppHandle) -> bool {
    let shown = |w: &WebviewWindow| w.is_visible().unwrap_or(false);
    app.webview_windows().values().any(shown)
}

/// Installs a new version without a word, and restarts on it once nobody can notice: no window
/// open and no sound going through us. Otherwise it is used at the next launch.
fn auto_update(app: AppHandle) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(60));
        loop {
            match updater::check_and_install() {
                Ok(updater::Outcome::Installed(tag)) => {
                    eprintln!("update: {tag} installed");
                    break;
                }
                Ok(updater::Outcome::UpToDate) => {}
                Err(e) => eprintln!("update: {e}"),
            }
            std::thread::sleep(Duration::from_secs(6 * 3600));
        }
        let ctx = app.state::<Ctx>();
        while any_window(&app) || ctx.shared.busy.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_secs(10));
        }
        ctx.updating.store(true, Ordering::Relaxed);
        app.exit(0);
    });
}

/// Settings from the former names of this app: Patchou, and Aiguillage before it.
fn import_old_settings(path: &std::path::Path) {
    let Some((dir, all)) = path.parent().and_then(|d| Some((d, d.parent()?))) else {
        return;
    };
    let old = |name: &str| all.join(name).join("config.json");
    let (patchou, aiguillage) = (
        old("fr.williamloree.patchou"),
        old("fr.williamloree.aiguillage"),
    );
    let from = if patchou.exists() {
        &patchou
    } else {
        &aiguillage
    };
    if path.exists() || !from.exists() {
        return;
    }
    let copied = std::fs::create_dir_all(dir).and_then(|()| std::fs::copy(from, path));
    if copied.is_ok() && from == &aiguillage {
        let mut c = Config::load(path);
        // The sound went from left to right, it now goes down, and the blocks are larger.
        for n in &mut c.graph.nodes {
            (n.x, n.y) = (n.y * 1.7, n.x * 1.3);
        }
        let _ = c.save(path);
    }
}

const QUIT: &str = "--quit";

pub fn run() {
    let mut args = std::env::args();
    if args.any(|a| a == "--after")
        && let Some(pid) = args.next().and_then(|p| p.parse().ok())
    {
        win::wait_for_exit(pid);
    }
    let minimized = std::env::args().any(|a| a == "--minimized");
    // From the installer: gives everything back to Windows, then leaves.
    let quit = std::env::args().any(|a| a == QUIT);
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            if args.iter().any(|a| a == QUIT) {
                app.exit(0);
            } else {
                open_main(app.clone());
            }
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            get_settings,
            get_state,
            save_graph,
            set_enabled,
            set_app,
            set_device,
            app_icon,
            toggle_video,
            install_cable,
            check_update,
            restart,
            get_autostart,
            set_autostart,
            open_main,
            open_profile,
            rename_profile,
            delete_profile,
            record,
            open_recordings,
            set_tabs,
            open_extension,
            search_sounds,
            try_sound,
            add_sound,
            remove_sound,
            play_sound,
            stop_sounds,
            set_tablet,
            add_image,
            get_image,
            tablet_info,
            renew_tablet_code,
            list_devices,
            switch_device,
            make_default,
            save_voice,
            remove_voice,
            export_voice,
            import_voice,
            export_backup,
            restore_backup,
            set_shortcut
        ])
        .setup(move |app| {
            let path = app.path().app_config_dir()?.join("config.json");
            import_old_settings(&path);
            let shared = Arc::new(Shared {
                config: Mutex::new(Config::load(&path)),
                path,
                recordings: app.path().audio_dir()?.join("Cascadio"),
                busy: Default::default(),
                state: Default::default(),
                identities: Default::default(),
            });
            let (tx, rx) = channel();
            let (s, handle) = (shared.clone(), app.handle().clone());
            let engine = std::thread::spawn(move || {
                let shown = || {
                    let all = ["main", "mini"]
                        .iter()
                        .filter_map(|l| handle.get_webview_window(l));
                    all.filter(|w| w.is_visible().unwrap_or(false))
                        .collect::<Vec<_>>()
                };
                engine::run(
                    s,
                    rx,
                    || !shown().is_empty(),
                    |state| {
                        for w in shown() {
                            let _ = w.emit_to(w.label(), "state", state);
                        }
                    },
                    |muted| show_mics(&handle, muted),
                )
            });
            let tablet = tablet::Server::new(shared.path.with_file_name("tablette.json"));
            let tablet_on = shared.config.lock().unwrap().tablet.on;
            let tabs_on = shared.config.lock().unwrap().tabs;
            let handle = app.handle().clone();
            app.manage(Ctx {
                shared,
                tablet,
                cast: cast::Server::new(app.handle().clone()),
                tabs: tabs::Server::new(move || handle.state::<Ctx>().send(Cmd::Apply)),
                tx: Mutex::new(tx),
                engine: Mutex::new(Some(engine)),
                mini_hidden: AtomicU64::new(0),
                updating: AtomicBool::new(false),
                reopen: AtomicBool::new(false),
            });
            if quit {
                app.handle().exit(0);
                return Ok(());
            }
            listen_to_keys(app.handle());
            // Only now, never while one is being added.
            let ctx = app.state::<Ctx>();
            let buttons = ctx.shared.config.lock().unwrap().tablet.buttons.clone();
            tablet::sweep_images(&ctx.images_dir(), &buttons);
            let on_tablet = Arc::new(OnTablet(app.handle().clone()));
            if tablet_on && let Err(e) = app.state::<Ctx>().tablet.start(on_tablet) {
                eprintln!("tablet page: {e}");
            }
            if tabs_on {
                let ready = tabs::write_extension(ctx.dir());
                if let Err(e) = ready.and_then(|_| ctx.tabs.set(true)) {
                    eprintln!("{e}");
                }
            }
            let name = cast_name(&ctx.shared.config.lock().unwrap());
            if let Err(e) = ctx.cast.set(name.as_deref()) {
                eprintln!("{e}");
            }
            // Only now: the pages call commands that need `Ctx` as soon as they load.
            for w in app.config().app.windows.clone() {
                tauri::WebviewWindowBuilder::from_config(app.handle(), &w)?.build()?;
            }
            setup_tray(app)?;
            // A development build must not be replaced by a release.
            if !cfg!(debug_assertions) {
                updater::cleanup();
                auto_update(app.handle().clone());
            }
            if !minimized {
                open_main(app.handle().clone());
            }
            Ok(())
        })
        .on_window_event(|w, e| match e {
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                let _ = w.hide();
            }
            WindowEvent::Focused(false) if w.label() == "mini" => {
                w.state::<Ctx>()
                    .mini_hidden
                    .store(now_ms(), Ordering::Relaxed);
                let _ = w.hide();
            }
            _ => {}
        })
        .build(tauri::generate_context!())
        .expect("tauri could not start")
        .run(|app, e| {
            if let RunEvent::Exit = e {
                let ctx = app.state::<Ctx>();
                let updating = ctx.updating.load(Ordering::Relaxed);
                ctx.send(Cmd::Quit { restore: !updating });
                // Wait: this is where every app gets its previous output back.
                if let Some(t) = ctx.engine.lock().unwrap().take() {
                    let _ = t.join();
                }
                if updating && let Ok(exe) = std::env::current_exe() {
                    let own = std::process::id().to_string();
                    let mut next = std::process::Command::new(exe);
                    next.args(["--after", &own]);
                    if !ctx.reopen.load(Ordering::Relaxed) {
                        next.arg("--minimized");
                    }
                    let next = next.spawn();
                    if let Err(e) = next {
                        eprintln!("restart: {e}");
                    }
                }
            }
        });
}
