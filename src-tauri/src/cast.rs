//! This PC in the "Cast" list of the YouTube app, for as long as the block is in the open setup.
//! Works like a TV: the phone finds us (SSDP), asks us to open YouTube (DIAL), and we open the TV
//! page of YouTube with what it gave us. YouTube does the rest.

use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpListener};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::{Next, from_fn};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};
use tokio::net::UdpSocket;
use tokio::sync::oneshot;

use crate::updater::sha256_hex;

/// The engine gives this name to what plays in our window, as if it were an app.
pub const APP: &str = "youtube";
/// Label of that window.
pub const WINDOW: &str = "cast";
const PORTS: std::ops::Range<u16> = 4690..4700;
const GROUP: Ipv4Addr = Ipv4Addr::new(239, 255, 255, 250);
const SSDP: u16 = 1900;
const SERVICE: &str = "urn:dial-multiscreen-org:service:dial:1";
const DEVICE: &str = "urn:dial-multiscreen-org:device:dial:1";
/// The TV page only opens for a TV, which signs in this form.
const AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
    (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36, \
    Cascadio_TV_PC_2026/1.0 (Cascadio, PC, Wired)";

pub struct Server {
    app: AppHandle,
    /// Shown on the phone.
    name: Arc<Mutex<String>>,
    /// Stops everything when dropped.
    running: Mutex<Option<oneshot::Sender<()>>>,
}

impl Server {
    pub fn new(app: AppHandle) -> Self {
        Self {
            app,
            name: Default::default(),
            running: Mutex::new(None),
        }
    }

    /// Visible under this name, or not at all.
    pub fn set(&self, name: Option<&str>) -> Result<(), String> {
        let mut running = self.running.lock().unwrap();
        let Some(name) = name else {
            if running.take().is_some()
                && let Some(w) = self.app.get_webview_window(WINDOW)
            {
                let _ = w.destroy();
            }
            return Ok(());
        };
        *self.name.lock().unwrap() = name.into();
        if running.is_some() {
            return Ok(());
        }
        let failed = |e| format!("Cascadio ne peut pas apparaître dans Caster : {e}");
        let (port, listener) = PORTS
            .into_iter()
            .find_map(|p| Some((p, TcpListener::bind(("0.0.0.0", p)).ok()?)))
            .ok_or_else(|| failed("aucun port libre".to_string()))?;
        let ssdp = ssdp_socket().map_err(|e| failed(e.to_string()))?;
        listener
            .set_nonblocking(true)
            .map_err(|e| failed(e.to_string()))?;
        let (stop, stopped) = oneshot::channel::<()>();
        let page = Page {
            app: self.app.clone(),
            name: self.name.clone(),
        };
        tauri::async_runtime::spawn(async move {
            let served = async {
                let l = tokio::net::TcpListener::from_std(listener)?;
                axum::serve(l, router(page)).await
            };
            let result = tokio::select! {
                r = served => r,
                r = announce(ssdp, port) => r,
                _ = stopped => Ok(()),
            };
            if let Err(e) = result {
                eprintln!("cast: {e}");
            }
        });
        *running = Some(stop);
        Ok(())
    }
}

/// Windows listens on this port too: it has to be shared.
fn ssdp_socket() -> std::io::Result<std::net::UdpSocket> {
    use socket2::{Domain, Protocol, Socket, Type};
    let s = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    s.set_reuse_address(true)?;
    s.bind(&SocketAddr::from((Ipv4Addr::UNSPECIFIED, SSDP)).into())?;
    s.set_nonblocking(true)?;
    Ok(s.into())
}

/// The same at each launch, so that phones recognise this PC.
fn uuid() -> String {
    let name = std::env::var("COMPUTERNAME").unwrap_or_default();
    let h = sha256_hex(format!("cascadio {name}").as_bytes());
    let part = |a: usize, b: usize| h[a..b].to_string();
    [
        part(0, 8),
        part(8, 12),
        part(12, 16),
        part(16, 20),
        part(20, 32),
    ]
    .join("-")
}

/// What a search is looking for, when it is us.
fn wanted(packet: &str) -> Option<&'static str> {
    let mut lines = packet.lines();
    if !lines.next()?.starts_with("M-SEARCH ") {
        return None;
    }
    let st = lines.find_map(|l| {
        let (name, v) = l.split_once(':')?;
        name.trim().eq_ignore_ascii_case("st").then(|| v.trim())
    })?;
    match st {
        SERVICE | "ssdp:all" => Some(SERVICE),
        DEVICE => Some(DEVICE),
        "upnp:rootdevice" => Some("upnp:rootdevice"),
        _ => None,
    }
}

/// Answers the phones that search, and says we are here from time to time.
async fn announce(socket: std::net::UdpSocket, port: u16) -> std::io::Result<()> {
    let socket = UdpSocket::from_std(socket)?;
    let id = uuid();
    let about = |ip: Ipv4Addr, kind: &str, st: &str| {
        format!(
            "CACHE-CONTROL: max-age=1800\r\nLOCATION: http://{ip}:{port}/device.xml\r\n\
             SERVER: Windows/10 UPnP/1.1 Cascadio/1\r\n{kind}: {st}\r\nUSN: uuid:{id}::{st}\r\n"
        )
    };
    let mut joined = None;
    let mut buf = [0; 2048];
    loop {
        // Looked up each time: the network may come after us, or change.
        let ip = crate::tablet::address();
        if let Some(ip) = ip {
            if joined != Some(ip) {
                // Already joined when the PC comes back to a former network.
                let _ = socket.join_multicast_v4(GROUP, ip);
                socket2::SockRef::from(&socket).set_multicast_if_v4(&ip)?;
                joined = Some(ip);
            }
            for st in [SERVICE, DEVICE] {
                let text = format!(
                    "NOTIFY * HTTP/1.1\r\nHOST: {GROUP}:{SSDP}\r\nNTS: ssdp:alive\r\n{}\r\n",
                    about(ip, "NT", st)
                );
                let _ = socket.send_to(text.as_bytes(), (GROUP, SSDP)).await;
            }
        }
        let answers = async {
            loop {
                // Windows reports here that a phone left before our answer.
                let Ok((n, from)) = socket.recv_from(&mut buf).await else {
                    continue;
                };
                let text = String::from_utf8_lossy(&buf[..n]);
                if let (Some(ip), Some(st)) = (ip, wanted(&text)) {
                    let text = format!("HTTP/1.1 200 OK\r\nEXT:\r\n{}\r\n", about(ip, "ST", st));
                    let _ = socket.send_to(text.as_bytes(), from).await;
                }
            }
        };
        let _ = tokio::time::timeout(Duration::from_secs(30), answers).await;
    }
}

#[derive(Clone)]
struct Page {
    app: AppHandle,
    name: Arc<Mutex<String>>,
}

fn router(page: Page) -> Router {
    Router::new()
        .route("/device.xml", get(device))
        .route("/apps/YouTube", get(status).post(launch))
        .layer(DefaultBodyLimit::max(4096))
        .layer(from_fn(only_devices))
        .with_state(page)
}

/// A web page must not drive this PC: it says where it comes from, or calls us by a name.
fn from_device(h: &HeaderMap) -> bool {
    let text = |name| h.get(name).and_then(|v| v.to_str().ok()).unwrap_or("");
    text(header::HOST).parse::<SocketAddrV4>().is_ok() && !text(header::ORIGIN).starts_with("http")
}

async fn only_devices(req: Request, next: Next) -> Response {
    if from_device(req.headers()) {
        next.run(req).await
    } else {
        StatusCode::FORBIDDEN.into_response()
    }
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

const XML: (header::HeaderName, &str) = (header::CONTENT_TYPE, "application/xml; charset=utf-8");

/// Checked by `from_device`.
fn base(h: &HeaderMap) -> String {
    let host = h.get(header::HOST).and_then(|v| v.to_str().ok());
    format!("http://{}/apps", host.unwrap_or(""))
}

async fn device(State(p): State<Page>, h: HeaderMap) -> Response {
    let name = escape(&p.name.lock().unwrap());
    let xml = format!(
        "<?xml version=\"1.0\"?><root xmlns=\"urn:schemas-upnp-org:device-1-0\">\
         <specVersion><major>1</major><minor>0</minor></specVersion><device>\
         <deviceType>{DEVICE}</deviceType><friendlyName>{name}</friendlyName>\
         <manufacturer>Cascadio</manufacturer><modelName>PC</modelName>\
         <UDN>uuid:{}</UDN></device></root>",
        uuid()
    );
    let url = (header::HeaderName::from_static("application-url"), base(&h));
    ([XML], [url], xml).into_response()
}

/// Always "stopped": the phone then gives its code, even when a video plays.
/// shortcut: a second phone reloads the page, share the screen id when several people cast at once.
async fn status() -> Response {
    let xml = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
        <service xmlns=\"urn:dial-multiscreen-org:schemas:dial\" dialVer=\"1.7\">\
        <name>YouTube</name><options allowStop=\"false\"/><state>stopped</state></service>";
    ([XML], xml).into_response()
}

/// Page to open for what the phone sent: a form, with the code that links it to the page.
fn page_for(body: &str) -> Option<tauri::Url> {
    let form = |c: char| c.is_ascii_alphanumeric() || "%&=._~+-*".contains(c);
    if !body.chars().all(form) || !body.split('&').any(|f| f.starts_with("pairingCode=")) {
        return None;
    }
    format!("https://www.youtube.com/tv?{body}").parse().ok()
}

async fn launch(State(p): State<Page>, h: HeaderMap, body: String) -> Response {
    let Some(url) = page_for(&body) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    // The window is made by the main thread, which must not hold up the other phones.
    let opened = tauri::async_runtime::spawn_blocking(move || open(&p.app, url)).await;
    match opened {
        Ok(Ok(())) => {
            let at = (header::LOCATION, format!("{}/YouTube/run", base(&h)));
            (StatusCode::CREATED, [at]).into_response()
        }
        e => {
            eprintln!("cast: {e:?}");
            StatusCode::SERVICE_UNAVAILABLE.into_response()
        }
    }
}

/// Shows the video, or hides it again. The sound goes on.
pub fn toggle(app: &AppHandle) -> Result<(), String> {
    let w = app
        .get_webview_window(WINDOW)
        .ok_or("Aucune vidéo : lance-la d'abord depuis ton téléphone, avec Caster.")?;
    let done = if w.is_visible().unwrap_or(false) {
        w.hide()
    } else {
        w.show().and_then(|()| w.set_focus())
    };
    done.map_err(|e| e.to_string())
}

fn open(app: &AppHandle, url: tauri::Url) -> tauri::Result<()> {
    if let Some(w) = app.get_webview_window(WINDOW) {
        return w.navigate(url);
    }
    // Apart from our own pages, which YouTube has nothing to do with.
    let data = app.path().app_local_data_dir()?.join("youtube");
    WebviewWindowBuilder::new(app, WINDOW, WebviewUrl::External(url))
        .title("YouTube - Cascadio")
        .inner_size(800.0, 450.0)
        .user_agent(AGENT)
        .data_directory(data)
        // Only the sound matters: the block has a button to watch.
        .visible(false)
        .build()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_only_who_searches_a_tv() {
        let ask = |st| format!("M-SEARCH * HTTP/1.1\r\nHOST: x:1900\r\nst: {st}\r\n\r\n");
        assert_eq!(wanted(&ask(SERVICE)), Some(SERVICE));
        assert_eq!(wanted(&ask("ssdp:all")), Some(SERVICE));
        assert_eq!(wanted(&ask("urn:other")), None);
        assert_eq!(wanted(&format!("NOTIFY * HTTP/1.1\r\nST: {SERVICE}")), None);
        assert_eq!(wanted(""), None);
    }

    #[test]
    fn opens_only_the_tv_page() {
        let url = page_for("pairingCode=ab-12&theme=cl&v=&t=0.0").unwrap();
        assert_eq!(url.host_str(), Some("www.youtube.com"));
        assert_eq!(url.path(), "/tv");
        for bad in [
            "",
            "theme=cl",
            "pairingCode=a#b",
            "pairingCode=a\r\nb",
            "pairingCode=a/../b",
        ] {
            assert!(page_for(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn a_web_page_is_refused() {
        let ask = |host: &str, origin: Option<&str>| {
            let mut h = HeaderMap::new();
            h.insert(header::HOST, host.parse().unwrap());
            if let Some(o) = origin {
                h.insert(header::ORIGIN, o.parse().unwrap());
            }
            from_device(&h)
        };
        assert!(ask("192.168.1.2:4690", None));
        assert!(ask(
            "192.168.1.2:4690",
            Some("package:com.google.android.youtube")
        ));
        assert!(!ask("192.168.1.2:4690", Some("https://evil.example")));
        assert!(!ask("evil.example:4690", None));
    }

    #[test]
    fn the_name_cannot_break_the_answer() {
        assert_eq!(escape("Salon <b> & co"), "Salon &lt;b&gt; &amp; co");
        assert_eq!(uuid().len(), 36);
    }
}
