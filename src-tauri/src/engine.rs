//! Keeps Windows in line with the graph, and publishes what is playing.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use windows::Win32::Media::Audio::{IMMDeviceEnumerator, eCapture, eRender};

use crate::bridge::Bridge;
use crate::cable;
use crate::model::{Config, Source};
use crate::plan::{Plan, World, plan};
use crate::win::{self, Device, Policy, Session};

const TICK: Duration = Duration::from_millis(100);
// shortcut: Windows is polled every second, use its device notifications if this ever costs CPU.
const SCAN: Duration = Duration::from_secs(1);

pub enum Cmd {
    /// The graph or the pause changed.
    Apply,
    App {
        exe: String,
        volume: Option<f32>,
        muted: Option<bool>,
    },
    Output {
        id: String,
        volume: Option<f32>,
        muted: Option<bool>,
    },
    Quit,
}

#[derive(Clone, Serialize)]
pub struct AppState {
    pub exe: String,
    pub name: String,
    pub volume: f32,
    pub muted: bool,
    pub peak: f32,
    pub outputs: Vec<String>,
    /// Still playing on its old output: the app must be restarted to move.
    pub stuck: bool,
}

#[derive(Clone, Serialize)]
pub struct OutputState {
    pub id: String,
    pub name: String,
    pub volume: f32,
    pub muted: bool,
    pub peak: f32,
    pub default: bool,
    pub stream: bool,
}

#[derive(Clone, Serialize)]
pub struct MicState {
    pub id: String,
    pub name: String,
    pub peak: f32,
}

#[derive(Clone, Default, Serialize)]
pub struct State {
    pub apps: Vec<AppState>,
    pub outputs: Vec<OutputState>,
    pub mics: Vec<MicState>,
    pub error: Option<String>,
}

pub struct Shared {
    pub config: Mutex<Config>,
    pub path: PathBuf,
    pub state: Mutex<State>,
    /// Executable -> (name, icon).
    pub identities: Mutex<HashMap<String, (String, Option<String>)>>,
}

struct Engine {
    shared: Arc<Shared>,
    enumerator: IMMDeviceEnumerator,
    policy: Policy,
    outputs: Vec<Device>,
    mics: Vec<Device>,
    default: Option<String>,
    sessions: Vec<Session>,
    routes: BTreeMap<String, String>,
    /// pid -> output we gave it, and when.
    applied: HashMap<u32, (String, Instant)>,
    bridges: HashMap<(Source, String), Bridge>,
    error: Option<String>,
}

pub fn exe_of(path: &str) -> String {
    path.rsplit('\\').next().unwrap_or(path).to_lowercase()
}

/// Runs until `Cmd::Quit`. The levels are only read and published while `visible`.
pub fn run(
    shared: Arc<Shared>,
    rx: Receiver<Cmd>,
    visible: impl Fn() -> bool,
    publish: impl Fn(&State),
) {
    win::init_com();
    let start = || Ok::<_, windows::core::Error>((win::enumerator()?, Policy::new()?));
    let (enumerator, policy) = match start() {
        Ok(v) => v,
        Err(e) => {
            let state = State {
                error: Some(format!("Windows refuse l'accès au routage audio : {e}")),
                ..Default::default()
            };
            *shared.state.lock().unwrap() = state.clone();
            publish(&state);
            return;
        }
    };
    let mut e = Engine {
        shared,
        enumerator,
        policy,
        outputs: vec![],
        mics: vec![],
        default: None,
        sessions: vec![],
        routes: BTreeMap::new(),
        applied: HashMap::new(),
        bridges: HashMap::new(),
        error: None,
    };
    let mut next = Instant::now();
    loop {
        match rx.recv_timeout(TICK) {
            Ok(Cmd::Quit) | Err(RecvTimeoutError::Disconnected) => break,
            Ok(Cmd::Apply) => next = Instant::now(),
            Ok(cmd) => e.adjust(cmd),
            Err(RecvTimeoutError::Timeout) => {}
        }
        if Instant::now() >= next {
            next = Instant::now() + SCAN;
            e.scan();
            let (graph, enabled) = {
                let c = e.shared.config.lock().unwrap();
                (c.graph.clone(), c.enabled)
            };
            let wanted = if enabled {
                e.plan(&graph)
            } else {
                Plan::default()
            };
            e.apply(wanted);
        }
        if !visible() {
            continue;
        }
        let state = e.state();
        *e.shared.state.lock().unwrap() = state.clone();
        publish(&state);
    }
    e.scan();
    e.apply(Plan::default());
}

impl Engine {
    fn scan(&mut self) {
        match win::devices(&self.enumerator, eRender) {
            Ok(d) => self.outputs = d,
            Err(e) => self.error = Some(format!("Sorties illisibles : {e}")),
        }
        self.mics = win::devices(&self.enumerator, eCapture).unwrap_or_default();
        self.default = win::default_output(&self.enumerator);
        self.sessions = win::sessions(&self.outputs);
        let mut known = self.shared.identities.lock().unwrap();
        for s in &self.sessions {
            known
                .entry(exe_of(&s.path))
                .or_insert_with(|| win::app_identity(&s.path));
        }
    }

    fn plan(&self, graph: &crate::model::Graph) -> Plan {
        let sessions: Vec<_> = self
            .sessions
            .iter()
            .map(|s| (s.pid, exe_of(&s.path)))
            .collect();
        let outputs: Vec<_> = self.outputs.iter().map(|d| d.id.clone()).collect();
        let mics: Vec<_> = self.mics.iter().map(|d| d.id.clone()).collect();
        plan(
            graph,
            &World {
                sessions: &sessions,
                parents: &win::parents(),
                outputs: &outputs,
                cable: self
                    .outputs
                    .iter()
                    .find(|d| cable::is_cable(&d.name))
                    .map(|d| d.id.as_str()),
                mics: &mics,
            },
        )
    }

    fn apply(&mut self, wanted: Plan) {
        self.error = None;
        let mut previous = self.shared.config.lock().unwrap().previous.clone();
        let before = previous.clone();
        let mut done = Vec::new();
        for s in &self.sessions {
            let exe = exe_of(&s.path);
            let result = match wanted.routes.get(&exe) {
                Some(target) => {
                    if self.applied.get(&s.pid).is_some_and(|(d, _)| d == target) {
                        continue;
                    }
                    previous
                        .entry(exe.clone())
                        .or_insert_with(|| self.policy.get(s.pid));
                    self.applied.insert(s.pid, (target.clone(), Instant::now()));
                    self.policy.set(s.pid, Some(target))
                }
                None => {
                    let Some(old) = previous.get(&exe) else {
                        continue;
                    };
                    self.applied.remove(&s.pid);
                    done.push(exe.clone());
                    self.policy.set(s.pid, old.as_deref())
                }
            };
            if let Err(e) = result {
                self.applied.remove(&s.pid);
                self.error = Some(format!("Windows refuse de déplacer {exe} : {e}"));
            }
        }
        // A closed app stays in `previous`: it gets its output back when it is next seen.
        previous.retain(|exe, _| !done.contains(exe));
        self.applied
            .retain(|pid, _| self.sessions.iter().any(|s| s.pid == *pid));
        if previous != before {
            let mut c = self.shared.config.lock().unwrap();
            c.previous = previous;
            if let Err(e) = c.save(&self.shared.path) {
                self.error = Some(e);
            }
        }

        self.bridges.retain(|(s, o), b| {
            b.alive() && wanted.bridges.iter().any(|(ws, wo, _)| ws == s && wo == o)
        });
        for (source, output, gain) in wanted.bridges {
            self.bridges
                .entry((source.clone(), output.clone()))
                .or_insert_with(|| Bridge::start(source, output, gain))
                .set_gain(gain);
        }
        self.routes = wanted.routes;
    }

    fn adjust(&self, cmd: Cmd) {
        let none = std::ptr::null();
        match cmd {
            Cmd::App { exe, volume, muted } => {
                for s in self.sessions.iter().filter(|s| exe_of(&s.path) == exe) {
                    unsafe {
                        if let Some(v) = volume {
                            let _ = s.volume.SetMasterVolume(v.clamp(0.0, 1.0), none);
                        }
                        if let Some(m) = muted {
                            let _ = s.volume.SetMute(m, none);
                        }
                    }
                }
            }
            Cmd::Output { id, volume, muted } => {
                let device = self.outputs.iter().find(|d| d.id == id);
                if let Some(ctl) = device.and_then(|d| d.volume.as_ref()) {
                    unsafe {
                        if let Some(v) = volume {
                            let _ = ctl.SetMasterVolumeLevelScalar(v.clamp(0.0, 1.0), none);
                        }
                        if let Some(m) = muted {
                            let _ = ctl.SetMute(m, none);
                        }
                    }
                }
            }
            Cmd::Apply | Cmd::Quit => {}
        }
    }

    fn state(&self) -> State {
        let peak = |d: &Device| {
            d.meter
                .as_ref()
                .and_then(|m| unsafe { m.GetPeakValue() }.ok())
                .unwrap_or(0.0)
        };
        let names = self.shared.identities.lock().unwrap();
        let mut apps: BTreeMap<String, AppState> = BTreeMap::new();
        for s in &self.sessions {
            let exe = exe_of(&s.path);
            let level = unsafe { s.meter.GetPeakValue() }.unwrap_or(0.0);
            let a = apps.entry(exe.clone()).or_insert_with(|| AppState {
                name: names.get(&exe).map_or(exe.clone(), |(n, _)| n.clone()),
                volume: unsafe { s.volume.GetMasterVolume() }.unwrap_or(1.0),
                muted: unsafe { s.volume.GetMute() }.is_ok_and(|m| m.as_bool()),
                peak: 0.0,
                outputs: vec![],
                stuck: false,
                exe,
            });
            a.peak = a.peak.max(level);
            if level > 0.001 {
                if !a.outputs.contains(&s.device) {
                    a.outputs.push(s.device.clone());
                }
                a.stuck |= self
                    .applied
                    .get(&s.pid)
                    .is_some_and(|(d, at)| *d != s.device && at.elapsed() > Duration::from_secs(3));
            }
        }
        State {
            apps: apps.into_values().collect(),
            outputs: self
                .outputs
                .iter()
                .map(|d| OutputState {
                    id: d.id.clone(),
                    name: d.name.clone(),
                    volume: d
                        .volume
                        .as_ref()
                        .and_then(|v| unsafe { v.GetMasterVolumeLevelScalar() }.ok())
                        .unwrap_or(1.0),
                    muted: d
                        .volume
                        .as_ref()
                        .and_then(|v| unsafe { v.GetMute() }.ok())
                        .is_some_and(|m| m.as_bool()),
                    peak: peak(d),
                    default: self.default.as_ref() == Some(&d.id),
                    stream: cable::is_cable(&d.name),
                })
                .collect(),
            mics: self
                .mics
                .iter()
                // The other end of the stream output is not a microphone.
                .filter(|d| !cable::is_cable(&d.name))
                .map(|d| MicState {
                    id: d.id.clone(),
                    name: d.name.clone(),
                    peak: peak(d),
                })
                .collect(),
            error: self.error.clone(),
        }
    }
}
