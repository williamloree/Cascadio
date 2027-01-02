//! Browser tabs. The extension of `extension/` sends the sound of the tabs the user picks, and each
//! of them becomes a source of its own. Only on this PC, and only from that extension.

use std::collections::{BTreeMap, HashSet};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use serde::Deserialize;
use tokio::sync::watch;

use crate::dsp::Frame;

/// Same one in `extension/sound.js`.
const PORT: u16 = 4700;
/// Comes from `key` in the manifest: the same on every PC.
const ORIGIN: &str = "chrome-extension://ndcfmlenlgfjbbcdjpjfkhabmhddfpdi";
const MAX_TABS: usize = 16;
/// A packet is 10 ms of sound, 3840 bytes.
const MAX_PACKET: usize = 1 << 16;

const FILES: [(&str, &[u8]); 6] = [
    (
        "manifest.json",
        include_bytes!("../../extension/manifest.json"),
    ),
    (
        "background.js",
        include_bytes!("../../extension/background.js"),
    ),
    ("sound.html", include_bytes!("../../extension/sound.html")),
    ("sound.js", include_bytes!("../../extension/sound.js")),
    ("packets.js", include_bytes!("../../extension/packets.js")),
    ("icon.png", include_bytes!("../../extension/icon.png")),
];

type Packet = Arc<[Frame]>;

struct Tab {
    /// The mixers that play it.
    listeners: Vec<Sender<Packet>>,
    /// Otherwise the browser plays it as usual.
    heard: watch::Sender<bool>,
}

static TABS: Mutex<BTreeMap<String, Tab>> = Mutex::new(BTreeMap::new());

/// Names of the tabs that send their sound.
pub fn list() -> Vec<String> {
    TABS.lock().unwrap().keys().cloned().collect()
}

pub fn listen(key: &str) -> Option<Receiver<Packet>> {
    let (tx, rx) = channel();
    TABS.lock().unwrap().get_mut(key)?.listeners.push(tx);
    Some(rx)
}

/// The tabs that the setup plays.
pub fn set_heard(keys: &HashSet<String>) {
    for (key, tab) in TABS.lock().unwrap().iter() {
        let now = keys.contains(key);
        tab.heard
            .send_if_modified(|old| std::mem::replace(old, now) != now);
    }
}

/// Named after its site. A second tab of the same site is "site 2". `former`: its name before
/// Cascadio restarted, so that two tabs never exchange their blocks.
fn add(site: &str, former: Option<String>) -> Option<(Place, watch::Receiver<bool>)> {
    let site = site.strip_prefix("www.").unwrap_or(site);
    let ok = |c: char| c.is_alphanumeric() || "-.:[]".contains(c);
    if site.is_empty() || site.len() > 253 || !site.chars().all(ok) {
        return None;
    }
    let mut all = TABS.lock().unwrap();
    if all.len() >= MAX_TABS {
        return None;
    }
    let mut names = (1..).map(|i| {
        if i == 1 {
            site.to_string()
        } else {
            format!("{site} {i}")
        }
    });
    let ours = |f: &String| {
        let number = f.strip_prefix(site).and_then(|n| n.strip_prefix(' '));
        f == site || number.is_some_and(|n| n.parse::<u8>().is_ok())
    };
    let mut key = former.filter(ours).unwrap_or(site.to_string());
    while all.contains_key(&key) {
        key = names.next()?;
    }
    let (heard, rx) = watch::channel(false);
    let listeners = vec![];
    all.insert(key.clone(), Tab { listeners, heard });
    Some((Place(key), rx))
}

/// Leaves the list when dropped.
struct Place(String);

impl Place {
    fn send(&self, data: &[u8]) {
        let sample = |b: &[u8]| {
            let v = f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
            if v.is_finite() {
                v.clamp(-1.0, 1.0)
            } else {
                0.0
            }
        };
        let frames = data.as_chunks::<8>().0.iter();
        let packet: Packet = frames.map(|f| [sample(f), sample(&f[4..])]).collect();
        if let Some(tab) = TABS.lock().unwrap().get_mut(&self.0) {
            tab.listeners.retain(|l| l.send(packet.clone()).is_ok());
        }
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        TABS.lock().unwrap().remove(&self.0);
    }
}

type Changed = Arc<dyn Fn() + Send + Sync>;

pub struct Server {
    /// Called when a tab comes or goes.
    changed: Changed,
    /// Stops everything when it becomes false or is dropped.
    running: Mutex<Option<watch::Sender<bool>>>,
}

impl Server {
    pub fn new(changed: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            changed: Arc::new(changed),
            running: Mutex::new(None),
        }
    }

    pub fn set(&self, on: bool) -> Result<(), String> {
        let mut running = self.running.lock().unwrap();
        if !on {
            *running = None;
            return Ok(());
        }
        if running.is_some() {
            return Ok(());
        }
        let failed = |e| format!("Cascadio ne peut pas recevoir les onglets (port {PORT}) : {e}");
        let listener = TcpListener::bind(("127.0.0.1", PORT)).map_err(failed)?;
        listener.set_nonblocking(true).map_err(failed)?;
        let (stop, mut stopped) = watch::channel(true);
        let page = Page {
            changed: self.changed.clone(),
            running: stopped.clone(),
        };
        let app = Router::new().route("/tab", get(tab)).with_state(page);
        tauri::async_runtime::spawn(async move {
            let served = async {
                let l = tokio::net::TcpListener::from_std(listener)?;
                axum::serve(l, app).await
            };
            let end = tokio::select! {
                r = served => r,
                _ = stopped.changed() => Ok(()),
            };
            if let Err(e) = end {
                eprintln!("tabs: {e}");
            }
        });
        *running = Some(stop);
        Ok(())
    }
}

#[derive(Clone)]
struct Page {
    changed: Changed,
    running: watch::Receiver<bool>,
}

#[derive(Deserialize)]
struct Hello {
    site: String,
    name: Option<String>,
}

/// A browser always says which page or extension is asking, and a page cannot lie about it.
async fn tab(State(p): State<Page>, h: HeaderMap, ws: WebSocketUpgrade) -> Response {
    if h.get(header::ORIGIN).is_none_or(|o| o != ORIGIN) {
        return StatusCode::FORBIDDEN.into_response();
    }
    ws.max_message_size(MAX_PACKET)
        .on_upgrade(move |ws| receive(ws, p))
}

async fn receive(mut ws: WebSocket, mut p: Page) {
    let hello = tokio::time::timeout(Duration::from_secs(5), ws.recv()).await;
    let Ok(Some(Ok(Message::Text(text)))) = hello else {
        return;
    };
    let hello = serde_json::from_str::<Hello>(&text).ok();
    let Some((place, mut heard)) = hello.and_then(|h| add(&h.site, h.name)) else {
        return;
    };
    let name = serde_json::json!({ "name": &place.0 }).to_string();
    if ws.send(Message::Text(name.into())).await.is_err() {
        return;
    }
    (p.changed)();
    loop {
        tokio::select! {
            m = ws.recv() => match m {
                Some(Ok(Message::Binary(data))) => place.send(&data),
                Some(Ok(Message::Close(_)) | Err(_)) | None => break,
                Some(Ok(_)) => {}
            },
            Ok(()) = heard.changed() => {
                let text = serde_json::json!({ "heard": *heard.borrow_and_update() }).to_string();
                if ws.send(Message::Text(text.into())).await.is_err() {
                    break;
                }
            }
            _ = p.running.changed() => break,
        }
    }
    drop(place);
    (p.changed)();
}

/// Puts the extension in `dir`, or brings it up to date.
pub fn write_extension(dir: &Path) -> Result<PathBuf, String> {
    let to = dir.join("extension-onglets");
    let put = |(name, data): &(&str, &[u8])| {
        let path = to.join(name);
        // Written only when it changes: the browser may be reading it.
        if std::fs::read(&path).is_ok_and(|old| old == *data) {
            return Ok(());
        }
        std::fs::write(path, data)
    };
    std::fs::create_dir_all(&to)
        .and_then(|()| FILES.iter().try_for_each(put))
        .map_err(|e| format!("extension non écrite : {e}"))?;
    Ok(to)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpStream;

    #[test]
    fn tabs_come_send_and_go() {
        let (a, mut heard) = add("www.radio.example", None).unwrap();
        let (b, _) = add("radio.example", None).unwrap();
        assert_eq!((&*a.0, &*b.0), ("radio.example", "radio.example 2"));
        for bad in ["", "a b", "x/y", "<b>"] {
            assert!(add(bad, None).is_none(), "{bad}");
        }
        set_heard(&HashSet::from(["radio.example".into()]));
        assert!(heard.has_changed().unwrap() && *heard.borrow_and_update());

        let rx = listen("radio.example").unwrap();
        let data = [0.5f32, -0.25, 9.0, f32::NAN].map(f32::to_le_bytes);
        // A few bytes too many are ignored.
        a.send(&[data.as_flattened(), &[1, 2, 3]].concat());
        assert_eq!(*rx.recv().unwrap(), [[0.5, -0.25], [1.0, 0.0]]);
        drop(a);
        assert!(rx.recv().is_err(), "the mixers see that it is gone");
        assert!(listen("radio.example").is_none());
        drop(b);
        let back = |name: &str| add("radio.example", Some(name.into())).unwrap().0;
        let second = back("radio.example 2");
        assert_eq!(&*second.0, "radio.example 2");
        assert_eq!(&*back("another.example").0, "radio.example");
        assert_eq!(&*back("radio.example 2").0, "radio.example");
    }

    #[test]
    fn only_our_extension_may_send() {
        let server = Server::new(|| {});
        server.set(true).unwrap();
        let ask = |origin: &str| {
            let mut s = TcpStream::connect(("127.0.0.1", PORT)).unwrap();
            write!(
                s,
                "GET /tab HTTP/1.1\r\nHost: 127.0.0.1:{PORT}\r\n{origin}Connection: Upgrade\r\n\
                 Upgrade: websocket\r\nSec-WebSocket-Version: 13\r\n\
                 Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n"
            )
            .unwrap();
            let mut status = [0; 12];
            s.read_exact(&mut status).unwrap();
            String::from_utf8_lossy(&status[9..]).to_string()
        };
        assert_eq!(ask(&format!("Origin: {ORIGIN}\r\n")), "101");
        assert_eq!(ask("Origin: https://ailleurs.example\r\n"), "403");
        assert_eq!(ask(""), "403");
        server.set(false).unwrap();
    }
}
