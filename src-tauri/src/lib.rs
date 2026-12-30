pub mod bridge;
pub mod cable;
pub mod engine;
pub mod model;
pub mod plan;
pub mod win;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, RunEvent, WindowEvent};
use tauri_plugin_autostart::ManagerExt;

use engine::{Cmd, Shared, State};
use model::{Config, Graph};

struct Ctx {
    shared: Arc<Shared>,
    tx: Mutex<Sender<Cmd>>,
    engine: Mutex<Option<JoinHandle<()>>>,
    /// When the small window last hid itself, in ms.
    mini_hidden: AtomicU64,
}

type Ctxt<'a> = tauri::State<'a, Ctx>;

impl Ctx {
    fn send(&self, cmd: Cmd) {
        // The engine only stops after a startup error it has already published.
        let _ = self.tx.lock().unwrap().send(cmd);
    }
}

#[derive(Clone, Serialize)]
struct Settings {
    graph: Graph,
    enabled: bool,
}

fn update(app: &AppHandle, ctx: &Ctx, change: impl FnOnce(&mut Config)) -> Result<(), String> {
    let settings = {
        let mut c = ctx.shared.config.lock().unwrap();
        change(&mut c);
        c.save(&ctx.shared.path)?;
        Settings {
            graph: c.graph.clone(),
            enabled: c.enabled,
        }
    };
    ctx.send(Cmd::Apply);
    app.emit("settings", settings).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_settings(ctx: Ctxt) -> Settings {
    let c = ctx.shared.config.lock().unwrap();
    Settings {
        graph: c.graph.clone(),
        enabled: c.enabled,
    }
}

#[tauri::command]
fn get_state(ctx: Ctxt) -> State {
    ctx.shared.state.lock().unwrap().clone()
}

#[tauri::command]
fn save_graph(app: AppHandle, ctx: Ctxt, graph: Graph) -> Result<(), String> {
    graph.check()?;
    update(&app, &ctx, |c| c.graph = graph)
}

#[tauri::command]
fn set_enabled(app: AppHandle, ctx: Ctxt, enabled: bool) -> Result<(), String> {
    update(&app, &ctx, |c| c.enabled = enabled)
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
fn get_autostart(app: AppHandle) -> bool {
    app.autolaunch().is_enabled().unwrap_or(false)
}

#[tauri::command]
fn set_autostart(app: AppHandle, on: bool) -> Result<(), String> {
    let a = app.autolaunch();
    if on { a.enable() } else { a.disable() }.map_err(|e| e.to_string())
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
        .tooltip("Aiguillage")
        .menu(&Menu::with_items(app, &[&open, &pause, &quit])?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, e| match e.id().as_ref() {
            "open" => open_main(app.clone()),
            "pause" => {
                if let Err(e) = update(app, &app.state::<Ctx>(), |c| c.enabled = !c.enabled) {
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

pub fn run() {
    let minimized = std::env::args().any(|a| a == "--minimized");
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            open_main(app.clone())
        }))
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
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
            open_main
        ])
        .setup(move |app| {
            let path = app.path().app_config_dir()?.join("config.json");
            let shared = Arc::new(Shared {
                config: Mutex::new(Config::load(&path)),
                path,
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
            });
            // Only now: the pages call commands that need `Ctx` as soon as they load.
            for w in app.config().app.windows.clone() {
                tauri::WebviewWindowBuilder::from_config(app.handle(), &w)?.build()?;
            }
            setup_tray(app)?;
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
                ctx.send(Cmd::Quit);
                // Wait: this is where every app gets its previous output back.
                if let Some(t) = ctx.engine.lock().unwrap().take() {
                    let _ = t.join();
                }
            }
        });
}
