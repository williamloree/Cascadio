//! Needs a real Windows PC with silent outputs (Oculus, S/PDIF):
//! cargo test --test live -- --ignored --nocapture --test-threads=1
//! Only touches a PowerShell process started here, playing an almost inaudible tone.
#![cfg(windows)]

use std::path::PathBuf;
use std::process::{Child, Command};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use cascadio_lib::engine::{self, Cmd, Shared, State};
use cascadio_lib::model::{Config, Graph, Kind, Link, Node};
use cascadio_lib::sounds::{self, BOARD};
use cascadio_lib::win::{self, Policy, Session};
use windows::Win32::Media::Audio::{eCapture, eRender};

/// Kills only what the test started, and gives the application its output back even on failure.
struct Player {
    child: Child,
    pids: Vec<u32>,
}
impl Drop for Player {
    fn drop(&mut self) {
        if let Ok(p) = Policy::new() {
            for pid in &self.pids {
                let _ = p.set(*pid, None);
            }
        }
        // Windows remembers these per program: leave nothing behind.
        for s in self.pids.iter().flat_map(|p| sessions_of(*p)) {
            let _ = s.set_channel_volumes(|_| 1.0);
            let _ = unsafe { s.volume.SetMasterVolume(1.0, std::ptr::null()) };
        }
        let id = self.child.id().to_string();
        let _ = Command::new("taskkill")
            .args(["/T", "/F", "/PID", &id])
            .output();
        let _ = self.child.wait();
    }
}

fn wait(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

fn tone() -> std::path::PathBuf {
    let path = std::env::temp_dir().join("cascadio-tone.wav");
    let n = 48_000u32;
    let mut wav = Vec::new();
    wav.extend(b"RIFF");
    wav.extend((36 + n * 2).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    wav.extend([1u8, 0, 1, 0]);
    wav.extend(48_000u32.to_le_bytes());
    wav.extend(96_000u32.to_le_bytes());
    wav.extend([2u8, 0, 16, 0]);
    wav.extend(b"data");
    wav.extend((n * 2).to_le_bytes());
    for i in 0..n {
        let s = (i as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin() * 0.02;
        wav.extend(((s * 32767.0) as i16).to_le_bytes());
    }
    std::fs::write(&path, wav).unwrap();
    path
}

fn powershell(script: &str) -> Player {
    let child = Command::new("powershell")
        .args(["-NoProfile", "-Command", script])
        .spawn()
        .unwrap();
    let pid = child.id();
    let player = Player {
        child,
        pids: vec![pid],
    };
    for _ in 0..60 {
        if !sessions_of(pid).is_empty() {
            wait(700);
            return player;
        }
        wait(200);
    }
    panic!("the tone never started");
}

/// Current Windows media stack: follows its output while playing.
fn modern_player() -> Player {
    let url = tone().display().to_string().replace('\\', "/");
    powershell(&format!(
        "[void][Windows.Media.Playback.MediaPlayer,Windows.Media.Playback,ContentType=WindowsRuntime]; \
         [void][Windows.Media.Core.MediaSource,Windows.Media.Core,ContentType=WindowsRuntime]; \
         $p = New-Object Windows.Media.Playback.MediaPlayer; $p.IsLoopingEnabled = $true; \
         $p.Source = [Windows.Media.Core.MediaSource]::CreateFromUri('file:///{url}'); \
         $p.Play(); Start-Sleep 40"
    ))
}

/// Old Windows API: stays on its output until it is restarted.
fn old_player() -> Player {
    let file = tone().display().to_string();
    powershell(&format!(
        "(New-Object Media.SoundPlayer '{file}').PlayLooping(); Start-Sleep 40"
    ))
}

fn sessions_of(pid: u32) -> Vec<Session> {
    let e = win::enumerator().unwrap();
    win::sessions(&win::devices(&e, eRender, Some(&Default::default())).unwrap())
        .into_iter()
        .filter(|s| s.pid == pid)
        .collect()
}

/// Two outputs nobody listens to. The meter of the first one may be stuck (seen on S/PDIF).
fn silent_outputs() -> [String; 2] {
    let e = win::enumerator().unwrap();
    let default = win::default_device(&e, eRender).unwrap();
    let all = win::devices(&e, eRender, None).unwrap();
    let ids = all
        .iter()
        .filter(|d| d.id != default && (d.name.contains("Oculus") || d.name.contains("num")))
        .map(|d| d.id.clone());
    let mut ids: Vec<_> = ids.map(|id| (heard(&id)[0] < 0.0001, id)).collect();
    ids.sort();
    assert!(
        ids.last().expect("a silent output").0,
        "no output is silent right now"
    );
    let mut ids = ids.into_iter().map(|i| i.1);
    [
        ids.next().expect("a silent output"),
        ids.next().expect("a second silent output"),
    ]
}

/// Loudest left and right on a device over half a second.
fn heard(id: &str) -> [f32; 2] {
    let e = win::enumerator().unwrap();
    let all = win::devices(&e, eRender, None).unwrap();
    let meter = all
        .iter()
        .find(|d| d.id == id)
        .unwrap()
        .meter
        .clone()
        .unwrap();
    let mut max = [0f32; 2];
    for _ in 0..25 {
        let l = win::levels(&meter);
        (0..2).for_each(|c| max[c] = max[c].max(l[c]));
        wait(20);
    }
    max
}

/// The tone is at 0.02.
fn near(v: f32, expected: f32) -> bool {
    (v - expected).abs() < expected * 0.15
}

fn node(id: &str, kind: Kind, key: &str, params: &[(&str, f32)]) -> Node {
    Node {
        id: id.into(),
        kind,
        key: key.into(),
        name: id.into(),
        x: 0.0,
        y: 0.0,
        params: params.iter().map(|(k, v)| (k.to_string(), *v)).collect(),
        off: false,
    }
}

struct Running {
    shared: Arc<Shared>,
    tx: Sender<Cmd>,
    thread: Option<JoinHandle<()>>,
    dir: PathBuf,
}

impl Running {
    fn start(name: &str, extra: Vec<Node>, links: &[(&str, &str)]) -> Self {
        let mut nodes = vec![node("app", Kind::App, "powershell.exe", &[])];
        nodes.extend(extra);
        let both = |(f, t): &(&str, &str)| {
            let (from, to) = (f.to_string(), t.to_string());
            [0, 1].map(|c| Link {
                from: from.clone(),
                to: to.clone(),
                out: c,
                into: c,
            })
        };
        let graph = Graph {
            nodes,
            links: links.iter().flat_map(both).collect(),
        };
        graph.check().unwrap();
        let dir = std::env::temp_dir().join(format!("cascadio-{name}-{}", std::process::id()));
        let shared = Arc::new(Shared {
            config: Mutex::new(Config {
                graph,
                ..Default::default()
            }),
            path: dir.join("config.json"),
            recordings: dir.clone(),
            busy: Default::default(),
            state: Default::default(),
            identities: Default::default(),
        });
        let (tx, rx) = channel();
        let s = shared.clone();
        let thread = std::thread::spawn(move || engine::run(s, rx, || true, |_| {}, |_| {}));
        Self {
            shared,
            tx,
            thread: Some(thread),
            dir,
        }
    }

    fn state(&self) -> State {
        self.shared.state.lock().unwrap().clone()
    }

    fn quit(&mut self) {
        let _ = self.tx.send(Cmd::Quit { restore: true });
        self.thread.take().unwrap().join().unwrap();
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if self.thread.is_some() {
            self.quit();
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// The meter of a session ignores its volumes: only the one of its device tells what is heard.
fn assert_unheard(pid: u32) {
    for s in sessions_of(pid) {
        println!(
            "the original, 80 dB lower: its device is at {:?}",
            heard(&s.device)
        );
        assert!(s.channel_volumes().unwrap().iter().all(|v| *v < 2e-4));
    }
}

fn assert_given_back(pid: u32, run: &Running) {
    assert_eq!(Policy::new().unwrap().get(pid), None);
    for s in sessions_of(pid) {
        assert!(s.channel_volumes().unwrap().iter().all(|v| *v == 1.0));
    }
    let c = Config::load(&run.shared.path);
    assert!(c.previous.is_empty() && c.silenced.is_empty());
}

#[test]
#[ignore = "needs real audio outputs"]
fn a_direct_link_moves_the_app_and_a_second_output_gets_the_same_level() {
    win::init_com();
    let [a, b] = silent_outputs();
    let player = modern_player();
    let pid = player.pids[0];
    let outs = vec![
        node("a", Kind::Output, &a, &[]),
        node("b", Kind::Output, &b, &[]),
    ];
    let mut run = Running::start("direct", outs, &[("app", "a"), ("app", "b")]);
    wait(4000);
    let level = |s: &Session| {
        if s.device == a {
            win::levels(&s.meter)[0]
        } else {
            0.0
        }
    };
    let on_a = (0..20).map(|_| {
        wait(20);
        sessions_of(pid).iter().map(level).fold(0.0, f32::max)
    });
    let (on_a, on_b, state) = (on_a.fold(0.0, f32::max), heard(&b), run.state());
    let app = state
        .apps
        .iter()
        .find(|x| x.exe == "powershell.exe")
        .unwrap();
    println!(
        "A {on_a:?}, B {on_b:?}, plays on {:?}, {:?} ms",
        app.outputs, state.metrics.latency
    );
    assert!(near(on_a, 0.02) && near(on_b[0], 0.02));
    assert!(!app.copied && app.outputs == std::slice::from_ref(&a) && state.error.is_none());
    // Written before quitting: a crash must not lose what has to be given back.
    assert!(
        Config::load(&run.shared.path)
            .previous
            .contains_key("powershell.exe")
    );

    // The copy to other headphones follows the volume of the app.
    run.tx
        .send(Cmd::App {
            exe: app.exe.clone(),
            volume: Some(0.5),
            muted: None,
        })
        .unwrap();
    wait(500);
    let half = heard(&b);
    println!("B at 50 %: {half:?}");
    assert!(near(half[0], 0.01));
    run.quit();
    assert_given_back(pid, &run);
}

#[test]
#[ignore = "needs real audio outputs"]
fn an_effect_is_heard_alone_and_the_app_gets_its_volume_back() {
    win::init_com();
    let [_, a] = silent_outputs();
    let player = modern_player();
    let pid = player.pids[0];
    let blocks = vec![
        node("pan", Kind::Balance, "", &[("position", -100.0)]),
        node("rec", Kind::Record, "", &[]),
        node("a", Kind::Output, &a, &[]),
    ];
    let mut run = Running::start(
        "effect",
        blocks,
        &[("app", "pan"), ("pan", "a"), ("pan", "rec")],
    );
    wait(2000);
    run.tx
        .send(Cmd::Record {
            id: "rec".into(),
            on: true,
        })
        .unwrap();
    wait(2000);
    let (on_a, state) = (heard(&a), run.state());
    println!(
        "A {on_a:?}, levels {:?}, {:?} ms",
        state.levels, state.metrics.latency
    );
    println!("lost {}, cpu {} %", state.metrics.lost, state.metrics.cpu);
    assert!(near(on_a[0], 0.02) && on_a[1] < 0.0005, "only on the left");
    assert_unheard(pid);
    assert!(
        Config::load(&run.shared.path)
            .silenced
            .contains_key("powershell.exe")
    );

    run.tx
        .send(Cmd::Record {
            id: "rec".into(),
            on: false,
        })
        .unwrap();
    wait(400);
    let is_wav = |p: &PathBuf| p.extension().is_some_and(|e| e == "wav");
    let files = std::fs::read_dir(&run.dir)
        .unwrap()
        .map(|f| f.unwrap().path());
    let wav = std::fs::read(files.into_iter().find(is_wav).expect("a recording")).unwrap();
    let left = wav[44..]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| i16::from_le_bytes([c[0], c[1]]))
        .max()
        .unwrap();
    println!("recorded {} bytes, left {left}", wav.len());
    assert!(wav.len() > 200_000 && near(left as f32 / 32767.0, 0.02));
    run.quit();
    assert_given_back(pid, &run);
}

#[test]
#[ignore = "needs real audio outputs"]
fn an_old_app_that_does_not_move_is_copied_without_restarting_it() {
    win::init_com();
    let [_, a] = silent_outputs();
    let player = old_player();
    let pid = player.pids[0];
    let outs = vec![node("a", Kind::Output, &a, &[])];
    let mut run = Running::start("old", outs, &[("app", "a")]);
    wait(7000);
    let (on_a, state) = (heard(&a), run.state());
    let app = state
        .apps
        .iter()
        .find(|x| x.exe == "powershell.exe")
        .unwrap();
    println!(
        "A {on_a:?}, copied {}, plays on {:?}",
        app.copied, app.outputs
    );
    assert!(app.copied && near(on_a[0], 0.02));
    assert_unheard(pid);
    run.quit();
    assert_given_back(pid, &run);
}

/// Nothing is played: the sound goes from Myinstants to a WAV file.
#[test]
#[ignore = "needs the network"]
fn a_sound_goes_through_the_voice_changer_into_a_recording() {
    win::init_com();
    let blocks = vec![
        node("board", Kind::Sounds, "board", &[]),
        node("voice", Kind::Voice, "", &[("pitch", -5.0)]),
        node("rec", Kind::Record, "", &[]),
    ];
    let mut run = Running::start("sounds", blocks, &[("board", "voice"), ("voice", "rec")]);
    let found = sounds::search("applause").unwrap();
    let first = serde_json::to_value(&found[0]).unwrap();
    let file = sounds::download(first["path"].as_str().unwrap(), &run.dir).unwrap();
    let mut all = vec![];
    sounds::add(&mut all, "Bravo", file);
    let record = |on| {
        run.tx
            .send(Cmd::Record {
                id: "rec".into(),
                on,
            })
            .unwrap()
    };
    record(true);
    wait(1500);
    let quiet = run.state().levels.get("voice").copied().unwrap_or_default();
    sounds::play(&run.dir, &all[0]).unwrap();
    let loudest = |ms: u64| {
        let level = |_| {
            wait(50);
            run.state().levels.get("voice").map_or(0.0, |l| l[0])
        };
        (0..ms / 50).map(level).fold(0.0, f32::max)
    };
    let heard = loudest(1500);
    BOARD.lock().unwrap().stop();
    wait(500);
    let stopped = loudest(300);
    record(false);
    wait(500);
    let wav = std::fs::read_dir(&run.dir).unwrap().flatten();
    let wav = wav
        .map(|f| f.path())
        .find(|p| p.extension().is_some_and(|e| e == "wav"));
    let size = std::fs::metadata(wav.unwrap()).unwrap().len();
    println!("before {quiet:?}, playing {heard}, stopped {stopped}, {size} bytes");
    assert!(quiet == [0.0; 2] && heard > 0.02 && stopped < 1e-4 && size > 100_000);
    run.quit();
}

/// Asks Windows for the state each device already has: nothing changes.
#[test]
#[ignore = "needs real audio devices"]
fn devices_can_be_switched() {
    win::init_com();
    let states = || {
        let all = serde_json::to_value(win::switches().unwrap()).unwrap();
        all.as_array().unwrap().clone()
    };
    let before = states();
    println!("{before:#?}");
    assert!(!before.is_empty());
    for d in &before {
        win::switch(d["id"].as_str().unwrap(), d["on"].as_bool().unwrap()).unwrap();
    }
    assert_eq!(states(), before);
    let e = win::enumerator().unwrap();
    for flow in [eRender, eCapture] {
        let now = win::default_device(&e, flow).unwrap();
        win::make_default(&now).unwrap();
        assert_eq!(win::default_device(&e, flow), Some(now));
    }
    assert!(win::switch("unknown", false).is_err());
}
