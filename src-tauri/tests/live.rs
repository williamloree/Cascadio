//! Needs a real Windows PC with two outputs: cargo test --test live -- --ignored --nocapture
//! Only touches a PowerShell process started here, playing an almost inaudible tone.
#![cfg(windows)]

use std::process::{Child, Command};
use std::time::Duration;

use aiguillage_lib::bridge::Bridge;
use aiguillage_lib::model::Source;
use aiguillage_lib::win::{self, Policy, Session};
use windows::Win32::Media::Audio::eRender;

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
    let path = std::env::temp_dir().join("aiguillage-tone.wav");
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

fn sessions_of(pid: u32) -> Vec<Session> {
    let e = win::enumerator().unwrap();
    win::sessions(&win::devices(&e, eRender).unwrap())
        .into_iter()
        .filter(|s| s.pid == pid)
        .collect()
}

/// Some outputs take more than a second to wake up.
fn wait_until_heard(pid: u32, device: &str) {
    for _ in 0..80 {
        let heard = sessions_of(pid).iter().any(|s| {
            s.device == device && unsafe { s.meter.GetPeakValue() }.unwrap_or(0.0) > 0.005
        });
        if heard {
            return;
        }
        wait(50);
    }
}

/// Loudest level over half a second for `pid`, per device.
fn levels(pid: u32) -> Vec<(String, f32)> {
    let s = sessions_of(pid);
    let mut out: Vec<(String, f32)> = s.iter().map(|s| (s.device.clone(), 0.0)).collect();
    for _ in 0..25 {
        for (o, s) in out.iter_mut().zip(&s) {
            o.1 = o.1.max(unsafe { s.meter.GetPeakValue() }.unwrap_or(0.0));
        }
        wait(20);
    }
    out
}

fn device_level(id: &str) -> f32 {
    let e = win::enumerator().unwrap();
    let d = win::devices(&e, eRender)
        .unwrap()
        .into_iter()
        .find(|d| d.id == id)
        .unwrap();
    let m = d.meter.unwrap();
    let mut max = 0f32;
    for _ in 0..25 {
        max = max.max(unsafe { m.GetPeakValue() }.unwrap_or(0.0));
        wait(20);
    }
    max
}

#[test]
#[ignore = "needs real audio outputs"]
fn an_app_moves_without_doubling_and_is_copied_to_a_second_output() {
    win::init_com();
    let e = win::enumerator().unwrap();
    let default = win::default_output(&e).unwrap();
    let outs = win::devices(&e, eRender).unwrap();
    for d in &outs {
        println!(
            "{} {}{}",
            d.id,
            d.name,
            if d.id == default { " (default)" } else { "" }
        );
    }
    let mut others: Vec<_> = outs.iter().filter(|d| d.id != default).collect();
    // Prefer outputs nobody listens to.
    others.sort_by_key(|d| !(d.name.contains("Oculus") || d.name.contains("num")));
    let (a, b) = (&others[0], &others[1]);
    println!("A = {}, B = {}", a.name, b.name);

    let player = modern_player();
    let pid = player.pids[0];
    let l = levels(pid);
    println!("start: {l:?}");
    assert!(l.iter().any(|(d, v)| *d == default && *v > 0.005));

    let policy = Policy::new().unwrap();
    assert_eq!(policy.get(pid), None);
    policy.set(pid, Some(&a.id)).unwrap();
    assert_eq!(policy.get(pid).as_deref(), Some(a.id.as_str()));
    wait_until_heard(pid, &a.id);
    let l = levels(pid);
    println!("moved to A: {l:?}");
    assert!(
        l.iter().any(|(d, v)| *d == a.id && *v > 0.005),
        "must play on A"
    );
    assert!(
        l.iter().all(|(d, v)| *d == a.id || *v < 0.001),
        "must be silent elsewhere"
    );

    let bridge = Bridge::start(Source::App(pid), b.id.clone(), 1.0);
    wait(1500);
    assert!(bridge.alive());
    let copy = device_level(&b.id);
    println!("copy on B: {copy}");
    assert!(copy > 0.005);

    for s in sessions_of(pid) {
        unsafe { s.volume.SetMasterVolume(0.25, std::ptr::null()) }.unwrap();
    }
    wait(700);
    println!("copy on B with app volume 25 %: {}", device_level(&b.id));
    for s in sessions_of(pid) {
        unsafe { s.volume.SetMasterVolume(1.0, std::ptr::null()) }.unwrap();
    }

    bridge.set_gain(0.0);
    wait(500);
    assert!(device_level(&b.id) < 0.001);
    drop(bridge);

    policy.set(pid, None).unwrap();
    assert_eq!(policy.get(pid), None);
    wait_until_heard(pid, &default);
    let l = levels(pid);
    println!("back: {l:?}");
    assert!(l.iter().any(|(d, v)| *d == default && *v > 0.005));
}

#[test]
#[ignore = "needs real audio outputs"]
fn the_engine_follows_the_graph_and_gives_the_output_back_on_quit() {
    use aiguillage_lib::engine::{self, Cmd, Shared};
    use aiguillage_lib::model::{Config, Graph, Kind, Link, Node};
    use std::sync::{Arc, Mutex, mpsc::channel};

    win::init_com();
    let e = win::enumerator().unwrap();
    let default = win::default_output(&e).unwrap();
    let target = win::devices(&e, eRender)
        .unwrap()
        .into_iter()
        .find(|d| d.id != default && (d.name.contains("Oculus") || d.name.contains("num")))
        .expect("a silent output");
    let player = modern_player();
    let pid = player.pids[0];

    let node = |id: &str, kind, key: &str| Node {
        id: id.into(),
        kind,
        key: key.into(),
        name: id.into(),
        x: 0.0,
        y: 0.0,
        gain: 1.0,
    };
    let graph = Graph {
        nodes: vec![
            node("a", Kind::App, "powershell.exe"),
            node("o", Kind::Output, &target.id),
        ],
        links: vec![Link {
            from: "a".into(),
            to: "o".into(),
        }],
    };
    let dir = std::env::temp_dir().join(format!("aiguillage-engine-{}", std::process::id()));
    let shared = Arc::new(Shared {
        config: Mutex::new(Config {
            graph,
            ..Default::default()
        }),
        path: dir.join("config.json"),
        state: Default::default(),
        identities: Default::default(),
    });
    let (tx, rx) = channel();
    let s = shared.clone();
    let thread = std::thread::spawn(move || engine::run(s, rx, || true, |_| {}));
    wait(2500);
    let state = shared.state.lock().unwrap().clone();
    let app = state
        .apps
        .iter()
        .find(|a| a.exe == "powershell.exe")
        .unwrap();
    println!(
        "{} plays on {:?}, error {:?}",
        app.name, app.outputs, state.error
    );
    for a in &state.apps {
        let icon = shared.identities.lock().unwrap()[&a.exe].1.is_some();
        println!("  seen: {} ({}), icon: {icon}", a.name, a.exe);
    }
    assert_eq!(app.outputs, std::slice::from_ref(&target.id));
    assert!(!app.stuck && state.error.is_none());
    // Written before quitting: a crash must not lose what has to be given back.
    assert!(
        Config::load(&shared.path)
            .previous
            .contains_key("powershell.exe")
    );

    tx.send(Cmd::Quit).unwrap();
    thread.join().unwrap();
    assert_eq!(Policy::new().unwrap().get(pid), None);
    assert!(Config::load(&shared.path).previous.is_empty());
    std::fs::remove_dir_all(dir).unwrap();
}
