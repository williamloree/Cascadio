//! The tablet page: a grid of buttons drawn on the PC, served on the local network.
//! A tablet can only press what is on the grid.

use std::net::{SocketAddr, TcpListener, UdpSocket};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use axum::extract::{ConnectInfo, DefaultBodyLimit, Path, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::{Next, from_fn};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::oneshot;

use crate::auth::{Auth, Refused, SESSION_SECONDS};
use crate::sounds::Sound;
use crate::updater::sha256_hex;
use crate::voice::{self, Preset};

const PORTS: std::ops::Range<u16> = 4680..4690;
const COOKIE: &str = "cascadio";
const MAX_SIDE: u8 = 8;
const MAX_IMAGE: usize = 1 << 20;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Does {
    Sound,
    Voice,
    Stop,
    /// An effect of the open setup.
    Block,
    /// Mutes the microphones, or opens them again. Only from a keyboard shortcut.
    Mic,
    /// Volume of an output or a microphone, in the whole of Windows.
    Volume,
    /// Mutes one, or opens it again.
    Mute,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Button {
    pub row: u8,
    pub col: u8,
    /// `#rrggbb`
    pub color: String,
    pub does: Does,
    /// File of a sound, name of a voice, id of a block or of a device.
    pub target: String,
    /// Made by `save_image`.
    #[serde(default)]
    pub image: Option<String>,
}

fn image_ok(name: &str) -> bool {
    name.len() == 64 && name.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn image_path(dir: &std::path::Path, name: &str) -> Option<PathBuf> {
    image_ok(name).then(|| dir.join(format!("{name}.webp")))
}

/// Keeps a picture that the interface has already made small.
pub fn save_image(dir: &std::path::Path, data: &[u8]) -> Result<String, String> {
    if data.len() > MAX_IMAGE || data.get(..4) != Some(b"RIFF") || data.get(8..12) != Some(b"WEBP")
    {
        return Err("image refusée".into());
    }
    let name = sha256_hex(data);
    std::fs::create_dir_all(dir)
        .and_then(|()| std::fs::write(dir.join(format!("{name}.webp")), data))
        .map_err(|e| format!("image non enregistrée : {e}"))?;
    Ok(name)
}

/// Removes our pictures that no button shows any more.
pub fn sweep_images(dir: &std::path::Path, used: &[Button]) {
    let files = std::fs::read_dir(dir).into_iter().flatten().flatten();
    for path in files.map(|f| f.path()) {
        let name = path.file_stem().and_then(|n| n.to_str()).unwrap_or("");
        let ours = image_ok(name) && path.extension().is_some_and(|e| e == "webp");
        if ours && !used.iter().any(|b| b.image.as_deref() == Some(name)) {
            let _ = std::fs::remove_file(path);
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tablet {
    pub on: bool,
    pub rows: u8,
    pub cols: u8,
    pub buttons: Vec<Button>,
}

impl Default for Tablet {
    fn default() -> Self {
        Self {
            on: false,
            rows: 3,
            cols: 4,
            buttons: vec![],
        }
    }
}

impl Tablet {
    /// Drops what is outside the grid, on another button, or no longer exists.
    pub fn clean(&mut self, sounds: &[Sound], voices: &[Preset]) {
        self.rows = self.rows.clamp(1, MAX_SIDE);
        self.cols = self.cols.clamp(1, MAX_SIDE);
        let (rows, cols, mut taken) = (self.rows, self.cols, vec![]);
        self.buttons.retain_mut(|b| {
            b.image.take_if(|i| !image_ok(i));
            let hex = b.color.strip_prefix('#');
            let color =
                hex.is_some_and(|h| h.len() == 6 && h.bytes().all(|c| c.is_ascii_hexdigit()));
            let ok = b.row < rows
                && b.col < cols
                && color
                // A block may belong to another setup, a device may be unplugged: they stay.
                && (matches!(b.does, Does::Block | Does::Volume | Does::Mute) || b.label(sounds, voices).is_some())
                && b.target.len() <= 400
                && !taken.contains(&(b.row, b.col));
            taken.push((b.row, b.col));
            ok
        });
    }
}

impl Button {
    pub fn label<'a>(&self, sounds: &'a [Sound], voices: &'a [Preset]) -> Option<&'a str> {
        label(self.does, &self.target, sounds, voices)
    }
}

/// Name of what a button or a shortcut does, if it still exists.
pub fn label<'a>(
    does: Does,
    target: &str,
    sounds: &'a [Sound],
    voices: &'a [Preset],
) -> Option<&'a str> {
    match does {
        Does::Sound => {
            let s = sounds.iter().find(|s| s.file == target);
            s.map(|s| s.name.as_str())
        }
        Does::Voice => voice::find(voices, target).map(|v| &*v.name),
        Does::Stop => Some("Tout arrêter"),
        Does::Block | Does::Mic | Does::Volume | Does::Mute => None,
    }
}

/// What the page needs from the application.
pub trait Host: Send + Sync + 'static {
    /// The grid, as the page draws it.
    fn grid(&self) -> Value;
    /// `value`: where the slider of a volume was put.
    fn press(&self, does: Does, target: &str, value: Option<f32>) -> Result<(), String>;
    /// Content and type of a file of the interface.
    fn file(&self, path: &str) -> Option<(Vec<u8>, String)>;
    /// Picture of a button of the grid.
    fn image(&self, name: &str) -> Option<Vec<u8>>;
}

pub struct Server {
    auth: Arc<Mutex<Auth>>,
    /// Port, and what stops it when dropped.
    running: Mutex<Option<(u16, oneshot::Sender<()>)>>,
}

#[derive(Serialize)]
pub struct Info {
    /// Missing while the page is off.
    url: Option<String>,
    qr: Option<String>,
    code: String,
    locked: bool,
}

impl Server {
    pub fn new(secret: PathBuf) -> Self {
        Self {
            auth: Arc::new(Mutex::new(Auth::load(secret))),
            running: Mutex::new(None),
        }
    }

    pub fn start(&self, host: Arc<dyn Host>) -> Result<(), String> {
        let mut running = self.running.lock().unwrap();
        if running.is_some() {
            return Ok(());
        }
        let mut free = PORTS.filter_map(|p| Some((p, TcpListener::bind(("0.0.0.0", p)).ok()?)));
        let (port, listener) = free
            .next()
            .ok_or("la page tablette n'a trouvé aucun port libre")?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let (stop, stopped) = oneshot::channel::<()>();
        let app = router(Page {
            auth: self.auth.clone(),
            host,
        });
        tauri::async_runtime::spawn(async move {
            let served = async {
                let l = tokio::net::TcpListener::from_std(listener)?;
                let app = app.into_make_service_with_connect_info::<SocketAddr>();
                let until = async move { drop(stopped.await) };
                axum::serve(l, app).with_graceful_shutdown(until).await
            };
            if let Err(e) = served.await {
                eprintln!("tablet page: {e}");
            }
        });
        *running = Some((port, stop));
        Ok(())
    }

    pub fn stop(&self) {
        *self.running.lock().unwrap() = None;
    }

    pub fn renew(&self) {
        self.auth.lock().unwrap().renew();
    }

    pub fn info(&self) -> Info {
        let port = self.running.lock().unwrap().as_ref().map(|r| r.0);
        let auth = self.auth.lock().unwrap();
        let url = port
            .zip(address())
            .map(|(p, ip)| format!("http://{ip}:{p}"));
        // What follows # stays in the browser: the page types the code by itself.
        let qr = url.as_ref().and_then(|u| {
            let code = qrcode::QrCode::new(format!("{u}/#{}", auth.code())).ok()?;
            Some(code.render::<qrcode::render::svg::Color>().build())
        });
        Info {
            url,
            qr,
            code: auth.code().into(),
            locked: auth.locked(),
        }
    }
}

/// Address of this PC on its network. Connecting a UDP socket sends nothing.
/// shortcut: only the main connection, list them all if a VPN takes its place.
pub fn address() -> Option<std::net::Ipv4Addr> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:9").ok()?;
    match s.local_addr().ok()?.ip() {
        std::net::IpAddr::V4(ip) => Some(ip),
        _ => None,
    }
}

#[derive(Clone)]
struct Page {
    auth: Arc<Mutex<Auth>>,
    host: Arc<dyn Host>,
}

fn router(page: Page) -> Router {
    Router::new()
        .route(
            "/",
            get(|State(p): State<Page>| async move { file(&p, "tablet.html") }),
        )
        .route(
            "/assets/{name}",
            get(
                |State(p): State<Page>, Path(name): Path<String>| async move {
                    file(&p, &format!("assets/{name}"))
                },
            ),
        )
        .route("/api/login", post(login))
        .route("/api/grid", get(grid))
        .route("/api/image/{name}", get(image))
        .route("/api/press", post(press))
        .layer(DefaultBodyLimit::max(4096))
        .layer(from_fn(headers))
        .with_state(page)
}

async fn headers(req: Request, next: Next) -> Response {
    let mut r = next.run(req).await;
    let h = r.headers_mut();
    let csp = "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; \
               img-src 'self' data:; connect-src 'self'; frame-ancestors 'none'; \
               base-uri 'none'; form-action 'none'";
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(csp),
    );
    for (name, v) in [
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::REFERRER_POLICY, "no-referrer"),
        (header::CACHE_CONTROL, "no-cache"),
    ] {
        h.insert(name, HeaderValue::from_static(v));
    }
    r
}

fn file(p: &Page, path: &str) -> Response {
    match p.host.file(path) {
        Some((data, mime)) => ([(header::CONTENT_TYPE, mime)], data).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

fn refuse(status: StatusCode, why: impl Into<String>) -> Response {
    (status, Json(json!({ "error": why.into() }))).into_response()
}

fn text(h: &HeaderMap, name: header::HeaderName) -> &str {
    h.get(name).and_then(|v| v.to_str().ok()).unwrap_or("")
}

/// The page is always opened by address: a name would be another site pointing at this PC.
fn our_address(h: &HeaderMap) -> bool {
    let host = text(h, header::HOST);
    host.parse::<SocketAddr>().is_ok() || host.starts_with("localhost:")
}

/// Sent by our own page, not by another site open in the same browser.
fn our_page(h: &HeaderMap) -> bool {
    let origin = text(h, header::ORIGIN).strip_prefix("http://");
    our_address(h) && origin == Some(text(h, header::HOST))
}

fn known(p: &Page, h: &HeaderMap) -> bool {
    let cookies = text(h, header::COOKIE).split(';');
    let mut ours = cookies.filter_map(|c| c.trim().split_once('='));
    ours.any(|(k, v)| k == COOKIE && p.auth.lock().unwrap().known(v))
}

#[derive(Deserialize)]
struct Login {
    code: String,
}

async fn login(
    State(p): State<Page>,
    ConnectInfo(from): ConnectInfo<SocketAddr>,
    h: HeaderMap,
    Json(b): Json<Login>,
) -> Response {
    if !our_page(&h) {
        return refuse(StatusCode::FORBIDDEN, "page refusée");
    }
    let done = p
        .auth
        .lock()
        .unwrap()
        .login(from.ip(), &b.code, Instant::now());
    match done {
        Ok(token) => {
            let c = format!(
                "{COOKIE}={token}; HttpOnly; SameSite=Strict; Path=/; Max-Age={SESSION_SECONDS}"
            );
            ([(header::SET_COOKIE, c)], Json(json!({}))).into_response()
        }
        Err(Refused::Wrong) => refuse(StatusCode::UNAUTHORIZED, "Code incorrect"),
        Err(Refused::Blocked(s)) => refuse(
            StatusCode::TOO_MANY_REQUESTS,
            format!("Trop d'essais. Réessaie dans {s} s."),
        ),
        Err(Refused::Locked) => refuse(
            StatusCode::LOCKED,
            "Trop d'essais. Demande un nouveau code sur le PC.",
        ),
    }
}

async fn grid(State(p): State<Page>, h: HeaderMap) -> Response {
    if !our_address(&h) || !known(&p, &h) {
        return refuse(StatusCode::UNAUTHORIZED, "code demandé");
    }
    // Asking Windows for the volumes takes a moment.
    let done = tokio::task::spawn_blocking(move || p.host.grid()).await;
    done.map_or_else(
        |e| refuse(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
        |grid| Json(grid).into_response(),
    )
}

async fn image(State(p): State<Page>, h: HeaderMap, Path(name): Path<String>) -> Response {
    if !our_address(&h) || !known(&p, &h) {
        return refuse(StatusCode::UNAUTHORIZED, "code demandé");
    }
    match p.host.image(&name) {
        Some(data) => ([(header::CONTENT_TYPE, "image/webp")], data).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

#[derive(Deserialize)]
struct Press {
    does: Does,
    target: String,
    value: Option<f32>,
}

async fn press(State(p): State<Page>, h: HeaderMap, Json(b): Json<Press>) -> Response {
    if !our_page(&h) || !known(&p, &h) {
        return refuse(StatusCode::UNAUTHORIZED, "code demandé");
    }
    // Reading a sound takes a moment: not on the thread that answers everybody.
    let done = tokio::task::spawn_blocking(move || p.host.press(b.does, &b.target, b.value)).await;
    match done.unwrap_or_else(|e| Err(e.to_string())) {
        Ok(()) => Json(json!({})).into_response(),
        Err(e) => refuse(StatusCode::CONFLICT, e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpStream;

    fn button(row: u8, col: u8, does: Does, target: &str) -> Button {
        Button {
            row,
            col,
            color: "#112233".into(),
            does,
            target: target.into(),
            image: None,
        }
    }

    #[test]
    fn only_buttons_that_work_stay_on_the_grid() {
        let sounds = [Sound {
            name: "Bravo".into(),
            file: "f".into(),
        }];
        let mut red = button(1, 1, Does::Stop, "");
        red.color = "red;x".into();
        let mut t = Tablet {
            rows: 200,
            cols: 2,
            buttons: vec![
                button(0, 0, Does::Sound, "f"),
                button(0, 0, Does::Stop, ""),
                button(0, 1, Does::Sound, "gone"),
                button(0, 2, Does::Stop, ""),
                button(1, 0, Does::Voice, "Robot"),
                button(2, 1, Does::Mic, ""),
                button(2, 0, Does::Block, "gain:1"),
                button(3, 0, Does::Volume, "casque"),
                button(3, 1, Does::Mute, "micro"),
                red,
            ],
            ..Default::default()
        };
        t.clean(&sounds, &[]);
        let left: Vec<_> = t.buttons.iter().map(|b| b.label(&sounds, &[])).collect();
        assert_eq!(left, [Some("Bravo"), Some("Robot"), None, None, None]);
        assert_eq!((t.rows, t.cols), (MAX_SIDE, 2));
    }

    #[test]
    fn pictures_are_checked_and_those_no_longer_shown_go_away() {
        let dir = std::env::temp_dir().join(format!("cascadio-images-{}", std::process::id()));
        assert!(save_image(&dir, b"<svg onload=x>").is_err());
        let [kept, gone] =
            [b"RIFF0000WEBP1", b"RIFF0000WEBP2"].map(|d| save_image(&dir, d).unwrap());
        std::fs::write(dir.join("autre.webp"), "x").unwrap();
        let mut b = button(0, 0, Does::Stop, "");
        b.image = Some(kept.clone());
        sweep_images(&dir, &[b.clone()]);
        assert!(image_path(&dir, &kept).unwrap().exists() && dir.join("autre.webp").exists());
        assert!(!image_path(&dir, &gone).unwrap().exists());
        assert!(image_path(&dir, r"..\config").is_none());
        b.image = Some("../x".into());
        let mut t = Tablet {
            buttons: vec![b],
            ..Default::default()
        };
        t.clean(&[], &[]);
        assert!(t.buttons[0].image.is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }

    struct Fake(Mutex<Vec<String>>);
    impl Host for Fake {
        fn grid(&self) -> Value {
            json!({ "rows": 3 })
        }
        fn press(&self, _: Does, target: &str, _: Option<f32>) -> Result<(), String> {
            self.0.lock().unwrap().push(target.into());
            Ok(())
        }
        fn file(&self, path: &str) -> Option<(Vec<u8>, String)> {
            (path == "tablet.html").then(|| (b"<page>".into(), "text/html".into()))
        }
        fn image(&self, name: &str) -> Option<Vec<u8>> {
            (name == "mine").then(|| b"<image>".into())
        }
    }

    #[test]
    fn nothing_works_without_the_code_or_from_another_site() {
        let dir = std::env::temp_dir().join(format!("cascadio-tablet-{}", std::process::id()));
        let (server, host) = (
            Server::new(dir.join("tablette.json")),
            Arc::new(Fake(Default::default())),
        );
        server.start(host.clone()).unwrap();
        let port = server.running.lock().unwrap().as_ref().unwrap().0;
        let own = format!("127.0.0.1:{port}");
        let ask = |line: &str, host: &str, extra: &str, body: &str| {
            let mut s = TcpStream::connect(&own).unwrap();
            let n = body.len();
            let head = "Connection: close\r\nContent-Type: application/json";
            write!(
                s,
                "{line} HTTP/1.1\r\nHost: {host}\r\n{head}\r\nContent-Length: {n}\r\n{extra}\r\n{body}"
            )
            .unwrap();
            let mut out = String::new();
            s.read_to_string(&mut out).unwrap();
            out
        };
        let status = |r: &str| r[9..12].to_string();
        let origin = format!("Origin: http://{own}\r\n");
        let hit = r#"{"does":"sound","target":"f"}"#;

        assert!(ask("GET /", &own, "", "").contains("<page>"));
        assert_eq!(status(&ask("GET /assets/..%2Fx", &own, "", "")), "404");
        assert_eq!(status(&ask("GET /api/grid", &own, "", "")), "401");
        assert_eq!(status(&ask("POST /api/press", &own, &origin, hit)), "401");
        let wrong = r#"{"code":"x"}"#;
        assert_eq!(status(&ask("POST /api/login", &own, &origin, wrong)), "401");
        let code = json!({ "code": server.info().code }).to_string();
        assert_eq!(status(&ask("POST /api/login", &own, "", &code)), "403");
        let r = ask("POST /api/login", &own, &origin, &code);
        let token = r.split("cascadio=").nth(1).unwrap().split(';').next();
        let cookie = format!("Cookie: a=b; cascadio={}\r\n", token.unwrap());

        assert_eq!(status(&ask("GET /api/grid", &own, &cookie, "")), "200");
        assert_eq!(status(&ask("GET /api/image/mine", &own, "", "")), "401");
        assert!(ask("GET /api/image/mine", &own, &cookie, "").contains("<image>"));
        assert_eq!(status(&ask("GET /api/image/x", &own, &cookie, "")), "404");
        let elsewhere = format!("{cookie}Origin: http://ailleurs.example\r\n");
        let named = ask("GET /api/grid", "ailleurs.example", &cookie, "");
        assert_eq!(status(&named), "401");
        let forged = ask("POST /api/press", &own, &elsewhere, hit);
        assert_eq!(status(&forged), "401");
        assert!(host.0.lock().unwrap().is_empty());
        let both = format!("{cookie}{origin}");
        assert_eq!(status(&ask("POST /api/press", &own, &both, hit)), "200");
        assert_eq!(*host.0.lock().unwrap(), ["f"]);

        server.renew();
        assert_eq!(status(&ask("GET /api/grid", &own, &cookie, "")), "401");
        server.stop();
        assert!(server.info().url.is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}
