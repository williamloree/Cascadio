pub mod cable;
pub mod dsp;
pub mod engine;
pub mod mixer;
pub mod model;
pub mod plan;
pub mod sounds;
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

struct Ctx {
    shared: Arc<Shared>,
    tx: Mutex<Sender<Cmd>>,
    engine: Mutex<Option<JoinHandle<()>>>,
    /// When the small window last hid itself, in ms.
    mini_hidden: AtomicU64,
    /// Restarting on a new version: the apps keep their outputs meanwhile.
    updating: AtomicBool,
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
    let settings = {
        let mut c = ctx.shared.config.lock().unwrap();
        change(&mut c)?;
        c.save(&ctx.shared.path)?;
        Settings::from(&*c)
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
    Ok(())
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

/// Only from outside: the window changes its own graph, so that it can be undone.
fn set_voice(app: &AppHandle, name: &str) -> Result<(), String> {
    let preset = voice::find(name).ok_or_else(|| format!("aucune voix ne s'appelle « {name} »"))?;
    update(app, &app.state::<Ctx>(), None, |c| {
        let voices = c.graph.nodes.iter_mut().filter(|n| n.kind == Kind::Voice);
        voices.for_each(|n| n.params = preset.params().map(|(k, v)| (k.into(), v)).into());
        Ok(())
    })
}

/// `--son "name"`, `--voix "name"` and `--stop`, sent by Deckette from a phone. False: neither of them.
fn remote(app: &AppHandle, args: &[String]) -> bool {
    if args.iter().any(|a| a == "--stop") {
        stop_sounds();
        return true;
    }
    let Some(at) = args.iter().position(|a| a == "--son" || a == "--voix") else {
        return false;
    };
    let voice = args[at] == "--voix";
    let (app, name) = (app.clone(), args.get(at + 1).cloned().unwrap_or_default());
    std::thread::spawn(move || {
        let done = if voice {
            set_voice(&app, &name)
        } else {
            play_sound(app.state(), name)
        };
        if let Err(e) = done {
            eprintln!("from outside: {e}");
        }
    });
    true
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
fn set_output(ctx: Ctxt, id: String, volume: Option<f32>, muted: Option<bool>) {
    ctx.send(Cmd::Output { id, volume, muted });
}

#[tauri::command]
fn app_icon(ctx: Ctxt, exe: String) -> Option<String> {
    ctx.shared.identities.lock().unwrap().get(&exe)?.1.clone()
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
    let quiet = ["--minimized", "--son", "--voix", "--stop"];
    let minimized = std::env::args().any(|a| quiet.contains(&a.as_str()));
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            if !remote(app, &args) {
                open_main(app.clone())
            }
        }))
        .invoke_handler(tauri::generate_handler![
            get_settings,
            get_state,
            save_graph,
            set_enabled,
            set_app,
            set_output,
            app_icon,
            install_cable,
            get_autostart,
            set_autostart,
            open_main,
            open_profile,
            rename_profile,
            delete_profile,
            record,
            open_recordings,
            search_sounds,
            add_sound,
            remove_sound,
            play_sound,
            stop_sounds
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
            app.manage(Ctx {
                shared,
                tx: Mutex::new(tx),
                engine: Mutex::new(Some(engine)),
                mini_hidden: AtomicU64::new(0),
                updating: AtomicBool::new(false),
            });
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
                    let next = std::process::Command::new(exe)
                        .args(["--minimized", "--after", &own])
                        .spawn();
                    if let Err(e) = next {
                        eprintln!("restart: {e}");
                    }
                }
            }
        });
}
