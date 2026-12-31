mod auth;
pub mod cable;
mod cast;
pub mod dsp;
pub mod engine;
pub mod mixer;
pub mod model;
pub mod plan;
pub mod sounds;
pub mod tablet;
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

use engine::{Cmd, Shared, State};
use model::{Config, Graph, Kind};
use sounds::Sound;
use tablet::{Does, Tablet};

struct Ctx {
    shared: Arc<Shared>,
    tx: Mutex<Sender<Cmd>>,
    engine: Mutex<Option<JoinHandle<()>>>,
    tablet: tablet::Server,
    cast: cast::Server,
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
struct Settings {
    graph: Graph,
    enabled: bool,
    profile: String,
    /// The other setups.
    profiles: Vec<String>,
    sounds: Vec<Sound>,
    voices: [voice::Preset; 10],
    tablet: Tablet,
    version: &'static str,
}

impl From<&Config> for Settings {
    fn from(c: &Config) -> Self {
        Self {
            graph: c.graph.clone(),
            enabled: c.enabled,
            profile: c.profile.clone(),
            profiles: c.profiles.keys().cloned().collect(),
            sounds: c.sounds.clone(),
            voices: voice::PRESETS,
            tablet: c.tablet.clone(),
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
    let root = std::env::var("SystemRoot").unwrap_or(r"C:\Windows".into());
    let open = std::process::Command::new(format!(r"{root}\explorer.exe"))
        .arg(dir)
        .spawn();
    open.map(drop).map_err(|e| e.to_string())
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
        c.tablet.clean(&c.sounds);
        Ok(())
    })?;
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
        c.tablet.clean(&c.sounds);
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

struct OnTablet(AppHandle);

impl tablet::Host for OnTablet {
    fn grid(&self) -> serde_json::Value {
        let ctx = self.0.state::<Ctx>();
        let c = ctx.shared.config.lock().unwrap();
        let block = c.graph.nodes.iter().find(|n| n.kind == Kind::Voice);
        let buttons = c.tablet.buttons.iter().filter_map(|b| {
            let voice = voice::find(&b.target).filter(|_| b.does == Does::Voice);
            let on = voice.zip(block).is_some_and(|(v, n)| {
                let mut params = v.params().into_iter();
                params.all(|(k, x)| n.param(k) == x)
            });
            if b.does == Does::Block {
                return block_button(&c.graph, b);
            }
            let label = b.label(&c.sounds)?;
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
        // Said here, because nobody looks at the PC.
        let linked = |kind| {
            let mut nodes = c.graph.nodes.iter().filter(|n| n.kind == kind);
            nodes.any(|n| c.graph.links.iter().any(|l| l.from == n.id))
        };
        match does {
            Does::Stop => stop_sounds(),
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
            Does::Block => update(&self.0, &ctx, None, |c| c.graph.press(target, value))?,
            Does::Voice => {
                let preset = voice::find(target).ok_or("cette voix n'existe plus")?;
                update(&self.0, &ctx, None, |c| {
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

pub fn run() {
    let mut args = std::env::args();
    if args.any(|a| a == "--after")
        && let Some(pid) = args.next().and_then(|p| p.parse().ok())
    {
        win::wait_for_exit(pid);
    }
    let minimized = std::env::args().any(|a| a == "--minimized");
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            open_main(app.clone())
        }))
        .invoke_handler(tauri::generate_handler![
            get_settings,
            get_state,
            save_graph,
            set_enabled,
            set_app,
            set_device,
            app_icon,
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
            make_default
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
                )
            });
            let tablet = tablet::Server::new(shared.path.with_file_name("tablette.json"));
            let tablet_on = shared.config.lock().unwrap().tablet.on;
            app.manage(Ctx {
                shared,
                tablet,
                cast: cast::Server::new(app.handle().clone()),
                tx: Mutex::new(tx),
                engine: Mutex::new(Some(engine)),
                mini_hidden: AtomicU64::new(0),
                updating: AtomicBool::new(false),
                reopen: AtomicBool::new(false),
            });
            // Only now, never while one is being added.
            let ctx = app.state::<Ctx>();
            let buttons = ctx.shared.config.lock().unwrap().tablet.buttons.clone();
            tablet::sweep_images(&ctx.images_dir(), &buttons);
            let on_tablet = Arc::new(OnTablet(app.handle().clone()));
            if tablet_on && let Err(e) = app.state::<Ctx>().tablet.start(on_tablet) {
                eprintln!("tablet page: {e}");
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
            // Closing the video stops it.
            WindowEvent::CloseRequested { api, .. } if w.label() != cast::WINDOW => {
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
