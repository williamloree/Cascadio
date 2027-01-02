//! Keeps Windows in line with the graph, and publishes what is playing.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{IMMDeviceEnumerator, IMMNotificationClient, eCapture, eRender};

use crate::cable;
use crate::dsp::Frame;
use crate::mixer::{Dest, Mixer};
use crate::model::{Config, Graph, Kind, Source};
use crate::plan::{Plan, SILENT, World, has_ancestor, plan};
use crate::win::{self, Device, Policy, Session};
use crate::{cast, tabs};

const TICK: Duration = Duration::from_millis(100);
/// While a window is open, or just after a change.
const SCAN: Duration = Duration::from_secs(1);
/// Otherwise Windows tells us about new devices and new sessions; this is only a safety net.
const IDLE_SCAN: Duration = Duration::from_secs(5);
/// Time left to an app to follow its new output (some devices take a second to wake up).
const MOVE_TIME: Duration = Duration::from_secs(3);
/// Volume 0 would also cut the copies: this is 80 dB lower, nobody hears it.
const FLOOR: f32 = 1e-4;

pub enum Cmd {
    /// The graph or the pause changed.
    Apply,
    App {
        exe: String,
        volume: Option<f32>,
        muted: Option<bool>,
    },
    /// An output or a microphone.
    Device {
        id: String,
        volume: Option<f32>,
        muted: Option<bool>,
    },
    /// The microphones of the open setup, or the one of Windows when there is none.
    ToggleMics,
    Record {
        id: String,
        on: bool,
    },
    /// `restore`: gives every app back its output and its volume.
    Quit {
        restore: bool,
    },
}

#[derive(Clone, Serialize)]
pub struct AppState {
    pub exe: String,
    pub name: String,
    pub volume: f32,
    pub muted: bool,
    pub level: Frame,
    pub outputs: Vec<String>,
    /// Windows did not move it: the mixer copies it to its output.
    pub copied: bool,
}

#[derive(Clone, Serialize)]
pub struct OutputState {
    pub id: String,
    pub name: String,
    pub volume: f32,
    pub muted: bool,
    pub level: Frame,
    pub default: bool,
    pub stream: bool,
    /// See `Device::hardware`.
    pub hardware: bool,
}

#[derive(Clone, Serialize)]
pub struct MicState {
    pub id: String,
    pub name: String,
    pub default: bool,
    pub muted: bool,
    pub level: Frame,
}

#[derive(Clone, Default, Serialize)]
pub struct Metrics {
    /// Seconds since the routing was last switched on, 0 while paused.
    pub uptime: u64,
    /// Largest delay we add, in ms. 0: Windows plays everything directly.
    pub latency: u32,
    pub lost: u32,
    /// Share of the whole processor, in percent.
    pub cpu: f32,
    pub mixers: usize,
}

#[derive(Clone, Default, Serialize)]
pub struct State {
    pub apps: Vec<AppState>,
    pub outputs: Vec<OutputState>,
    pub mics: Vec<MicState>,
    /// Browser tabs that send their sound.
    pub tabs: Vec<String>,
    /// Level at the exit of each effect or recording block.
    pub levels: HashMap<String, Frame>,
    /// Seconds recorded by each running recording block.
    pub recording: HashMap<String, u64>,
    pub metrics: Metrics,
    pub error: Option<String>,
}

pub struct Shared {
    pub config: Mutex<Config>,
    pub path: PathBuf,
    pub recordings: PathBuf,
    /// Sound goes through us: not the time to restart.
    pub busy: AtomicBool,
    pub state: Mutex<State>,
    /// Executable -> (name, icon).
    pub identities: Mutex<HashMap<String, (String, Option<String>)>>,
}

/// What each app had before us: its output, its channel volumes.
type Owed = (BTreeMap<String, Option<String>>, BTreeMap<String, Vec<f32>>);

struct Engine {
    shared: Arc<Shared>,
    enumerator: IMMDeviceEnumerator,
    /// Missing on a Windows that changed it: every app then goes through the mixer.
    policy: Option<Policy>,
    devices_changed: Arc<AtomicBool>,
    sessions_changed: Arc<AtomicBool>,
    watch: Option<IMMNotificationClient>,
    outputs: Vec<Device>,
    mics: Vec<Device>,
    default: Option<String>,
    default_mic: Option<String>,
    sessions: Vec<Session>,
    parents: HashMap<u32, u32>,
    volumes: HashMap<String, f32>,
    graph: Graph,
    on_since: Option<Instant>,
    routes: BTreeMap<String, String>,
    /// pid -> output we gave it, and when.
    applied: HashMap<u32, (String, Instant)>,
    /// pids that Windows refused to move.
    refused: HashSet<u32>,
    fixed: HashSet<String>,
    recording: HashSet<String>,
    mixers: HashMap<String, Mixer>,
    /// Losses of the mixers already closed.
    lost: u32,
    cpu: (Instant, f64, f32),
    error: Option<String>,
}

pub fn exe_of(path: &str) -> String {
    path.rsplit('\\').next().unwrap_or(path).to_lowercase()
}

/// Draws the windows of many apps, and plays their sound.
const WEBVIEW: &str = "msedgewebview2.exe";

/// The app a web view belongs to: the first parent that is not a web view.
fn host(mut pid: u32, parents: &HashMap<u32, u32>, path: impl Fn(u32) -> String) -> Option<String> {
    // Bounded: Windows reuses pids, so the chain may loop.
    for _ in 0..32 {
        pid = *parents.get(&pid)?;
        let p = path(pid);
        if exe_of(&p) != WEBVIEW {
            return (!p.is_empty()).then_some(p);
        }
    }
    None
}

/// A setup made when every web view was one app keeps working, and what it changed is given back.
fn one_webview(c: &Config) -> bool {
    std::iter::once(&c.graph)
        .chain(c.profiles.values())
        .any(|g| g.nodes.iter().any(|n| n.key == WEBVIEW))
        || c.previous.contains_key(WEBVIEW)
        || c.silenced.contains_key(WEBVIEW)
}

/// Runs until `Cmd::Quit`. The levels are only read and published while `visible`.
/// `mics`: the microphones of the user became muted, or open.
pub fn run(
    shared: Arc<Shared>,
    rx: Receiver<Cmd>,
    visible: impl Fn() -> bool,
    publish: impl Fn(&State),
    mics: impl Fn(bool),
) {
    win::init_com();
    let enumerator = match win::enumerator() {
        Ok(v) => v,
        Err(e) => {
            let state = State {
                error: Some(format!("Le service audio de Windows ne répond pas : {e}")),
                ..Default::default()
            };
            *shared.state.lock().unwrap() = state.clone();
            publish(&state);
            return;
        }
    };
    let devices_changed = Arc::new(AtomicBool::new(true));
    let mut e = Engine {
        shared,
        policy: Policy::new().ok(),
        watch: win::watch_devices(&enumerator, &devices_changed).ok(),
        enumerator,
        devices_changed,
        sessions_changed: Default::default(),
        outputs: vec![],
        mics: vec![],
        default: None,
        default_mic: None,
        sessions: vec![],
        parents: HashMap::new(),
        volumes: HashMap::new(),
        graph: Graph::default(),
        on_since: None,
        routes: BTreeMap::new(),
        applied: HashMap::new(),
        refused: HashSet::new(),
        fixed: HashSet::new(),
        recording: HashSet::new(),
        mixers: HashMap::new(),
        lost: 0,
        cpu: (Instant::now(), 0.0, 0.0),
        error: None,
    };
    let mut muted = false;
    let mut next = Instant::now();
    let mut busy_until = Instant::now() + 2 * MOVE_TIME;
    let restore = loop {
        match rx.recv_timeout(TICK) {
            Ok(Cmd::Quit { restore }) => break restore,
            Err(RecvTimeoutError::Disconnected) => break true,
            Ok(Cmd::Apply) => next = Instant::now(),
            Ok(Cmd::Record { id, on }) => {
                if on {
                    e.recording.insert(id)
                } else {
                    e.recording.remove(&id)
                };
                next = Instant::now();
            }
            Ok(Cmd::ToggleMics) => {
                e.toggle_mics();
                next = Instant::now();
            }
            Ok(cmd) => e.adjust(cmd),
            Err(RecvTimeoutError::Timeout) => {}
        }
        let shown = visible();
        if e.devices_changed.load(Relaxed) || e.sessions_changed.swap(false, Relaxed) {
            next = Instant::now();
        }
        if Instant::now() >= next {
            let before = e.routes.clone();
            e.scan();
            e.apply();
            if e.muted() != muted {
                muted = !muted;
                mics(muted);
            }
            if e.routes != before {
                busy_until = Instant::now() + 2 * MOVE_TIME;
            }
            let quick = shown || Instant::now() < busy_until;
            next = Instant::now() + if quick { SCAN } else { IDLE_SCAN };
        } else if e.mixers.values().any(|m| m.alive()) && e.read_volumes() {
            e.mix(&e.plan());
        }
        e.shared.busy.store(!e.mixers.is_empty(), Relaxed);
        if shown {
            let state = e.state();
            *e.shared.state.lock().unwrap() = state.clone();
            publish(&state);
        }
    };
    e.mixers.clear();
    if restore {
        // First: it may be asked before anything was read.
        e.scan();
        e.graph = Graph::default();
        e.recording.clear();
        e.route(&Plan::default());
    }
    tabs::set_heard(&HashSet::new());
    if let Some(w) = &e.watch {
        let _ = unsafe { e.enumerator.UnregisterEndpointNotificationCallback(w) };
    }
}

impl Engine {
    fn scan(&mut self) {
        if self.devices_changed.swap(false, Relaxed) {
            let new = Some(&self.sessions_changed);
            match win::devices(&self.enumerator, eRender, new) {
                Ok(d) => self.outputs = d,
                Err(e) => {
                    self.devices_changed.store(true, Relaxed);
                    self.error = Some(format!("Sorties illisibles : {e}"));
                }
            }
            self.mics = win::devices(&self.enumerator, eCapture, None).unwrap_or_default();
            self.default = win::default_device(&self.enumerator, eRender);
            self.default_mic = win::default_device(&self.enumerator, eCapture);
        }
        self.scan_sessions();

        let c = self.shared.config.lock().unwrap();
        self.graph = if c.enabled {
            c.graph.clone()
        } else {
            Graph::default()
        };
        self.on_since = c
            .enabled
            .then(|| self.on_since.unwrap_or_else(Instant::now));
        drop(c);
        let graph = &self.graph;
        self.recording.retain(|id| graph.node(id).is_some());
        self.find_fixed();
    }

    fn scan_sessions(&mut self) {
        self.sessions = win::sessions(&self.outputs);
        // Our YouTube window plays from a process that other apps also have.
        let page = |s: &Session| exe_of(&s.path) == WEBVIEW;
        let pages = self.sessions.iter().any(page);
        if pages {
            self.parents = win::parents();
            let own = BTreeSet::from([std::process::id()]);
            let together = one_webview(&self.shared.config.lock().unwrap());
            for s in self.sessions.iter_mut().filter(|s| page(s)) {
                if has_ancestor(s.pid, &own, &self.parents) {
                    s.path = cast::APP.into();
                } else if !together && let Some(app) = host(s.pid, &self.parents, win::process_path)
                {
                    s.path = app;
                }
            }
        }
        let mut known = self.shared.identities.lock().unwrap();
        let mut pids: HashMap<String, HashSet<u32>> = HashMap::new();
        for s in &self.sessions {
            let exe = exe_of(&s.path);
            known
                .entry(exe.clone())
                .or_insert_with(|| win::app_identity(&s.path));
            pids.entry(exe).or_default().insert(s.pid);
        }
        drop(known);
        // Listing every process is slow, and only useful to tell apart those of one app.
        let several = pids.values().any(|p| p.len() > 1);
        if !pages {
            self.parents = if several {
                win::parents()
            } else {
                HashMap::new()
            };
        }
        self.read_volumes();
    }

    /// True when a volume changed.
    fn read_volumes(&mut self) -> bool {
        let mut volumes = HashMap::new();
        for s in &self.sessions {
            let read = || unsafe { s.volume.GetMasterVolume() }.unwrap_or(1.0);
            volumes.entry(exe_of(&s.path)).or_insert_with(read);
        }
        let changed = volumes != self.volumes;
        self.volumes = volumes;
        changed
    }

    /// Finds the apps that play elsewhere than where they were sent.
    fn find_fixed(&mut self) {
        for (exe, target) in &self.routes {
            let playing = self
                .sessions
                .iter()
                .filter(|s| s.active && exe_of(&s.path) == *exe);
            let (right, wrong): (Vec<_>, Vec<_>) = playing.partition(|s| s.device == *target);
            if wrong.is_empty() {
                if !right.is_empty() {
                    self.fixed.remove(exe);
                }
                continue;
            }
            let late = wrong.iter().any(|s| {
                let asked = self.applied.get(&s.pid);
                let ignored = asked.is_some_and(|(d, at)| d == target && at.elapsed() > MOVE_TIME);
                let never = self.policy.is_none() || self.refused.contains(&s.pid);
                (ignored || never) && win::levels(&s.meter) != [0.0; 2]
            });
            if late {
                self.fixed.insert(exe.clone());
            }
        }
        self.fixed.retain(|exe| self.routes.contains_key(exe));
    }

    fn plan(&self) -> Plan {
        let sessions: Vec<_> = self
            .sessions
            .iter()
            .map(|s| (s.pid, exe_of(&s.path)))
            .collect();
        let ids = |d: &[Device]| d.iter().map(|d| d.id.clone()).collect::<Vec<_>>();
        plan(
            &self.graph,
            &World {
                sessions: &sessions,
                parents: &self.parents,
                outputs: &ids(&self.outputs),
                cable: self
                    .outputs
                    .iter()
                    .find(|d| cable::is_cable(&d.name))
                    .map(|d| d.id.as_str()),
                mics: &ids(&self.mics),
                tabs: &tabs::list(),
                volumes: &self.volumes,
                fixed: &self.fixed,
                recording: &self.recording,
            },
        )
    }

    fn apply(&mut self) {
        self.error = None;
        let wanted = self.plan();
        self.route(&wanted);
        self.mix(&wanted);
        let steps = wanted.mixes.values().flat_map(|m| &m.steps);
        let tab = |s: &Source| match s {
            Source::Tab(key) => Some(key.clone()),
            _ => None,
        };
        tabs::set_heard(
            &steps
                .flat_map(|s| s.sources.iter().filter_map(tab))
                .collect(),
        );
        self.routes = wanted.routes;
    }

    /// Outputs and channel volumes. What has to be given back is saved before it is changed.
    fn route(&mut self, wanted: &Plan) {
        let (mut previous, mut silenced) = {
            let c = self.shared.config.lock().unwrap();
            (c.previous.clone(), c.silenced.clone())
        };
        let before = (previous.clone(), silenced.clone());
        for s in &self.sessions {
            let exe = exe_of(&s.path);
            if let Some(p) = &self.policy
                && wanted.routes.contains_key(&exe)
            {
                previous.entry(exe.clone()).or_insert_with(|| p.get(s.pid));
            }
            if wanted.silent.contains(&exe) && !silenced.contains_key(&exe) {
                let now = s.channel_volumes().unwrap_or_default();
                // Our own mark, left by a crash that lost the settings.
                let ours = now.iter().all(|v| *v <= SILENT * 2.0);
                silenced.insert(exe, if ours { vec![] } else { now });
            }
        }
        self.save(&before, &previous, &silenced);

        let before = (previous.clone(), silenced.clone());
        for s in &self.sessions {
            let exe = exe_of(&s.path);
            let quiet = wanted.silent.contains(&exe);
            if quiet || silenced.contains_key(&exe) {
                let old = &silenced[&exe];
                let volume = |i| {
                    if quiet {
                        SILENT
                    } else {
                        old.get(i).copied().unwrap_or(1.0)
                    }
                };
                let done = s.channel_volumes().is_ok_and(|now| {
                    now.iter()
                        .enumerate()
                        .all(|(i, v)| (v - volume(i)).abs() < SILENT / 2.0)
                });
                if !done && let Err(e) = s.set_channel_volumes(volume) {
                    self.error = Some(format!("Windows refuse de régler {exe} : {e}"));
                }
            }

            let Some(policy) = &self.policy else { continue };
            let result = match wanted.routes.get(&exe) {
                Some(target) => {
                    if self.applied.get(&s.pid).is_some_and(|(d, _)| d == target) {
                        continue;
                    }
                    self.applied.insert(s.pid, (target.clone(), Instant::now()));
                    policy.set(s.pid, Some(target))
                }
                None => {
                    let Some(old) = previous.get(&exe) else {
                        continue;
                    };
                    self.applied.remove(&s.pid);
                    policy.set(s.pid, old.as_deref())
                }
            };
            if result.is_err() {
                self.applied.remove(&s.pid);
                self.refused.insert(s.pid);
            }
        }
        // A closed app stays in both lists: it gets everything back when it is next seen.
        let seen: HashSet<_> = self.sessions.iter().map(|s| exe_of(&s.path)).collect();
        previous.retain(|exe, _| wanted.routes.contains_key(exe) || !seen.contains(exe));
        silenced.retain(|exe, _| wanted.silent.contains(exe) || !seen.contains(exe));
        self.save(&before, &previous, &silenced);
        self.applied
            .retain(|pid, _| self.sessions.iter().any(|s| s.pid == *pid));
        self.refused
            .retain(|pid| self.sessions.iter().any(|s| s.pid == *pid));
    }

    fn save(
        &mut self,
        before: &Owed,
        previous: &BTreeMap<String, Option<String>>,
        silenced: &BTreeMap<String, Vec<f32>>,
    ) {
        if (&before.0, &before.1) == (previous, silenced) {
            return;
        }
        let mut c = self.shared.config.lock().unwrap();
        c.previous = previous.clone();
        c.silenced = silenced.clone();
        if let Err(e) = c.save(&self.shared.path) {
            self.error = Some(e);
        }
    }

    fn mix(&mut self, wanted: &Plan) {
        let lost = &mut self.lost;
        self.mixers.retain(|key, m| {
            let keep = m.alive() && wanted.mixes.contains_key(key);
            if !keep {
                *lost += m.stats.lost.load(Relaxed);
            }
            keep
        });
        for (key, mix) in &wanted.mixes {
            if let Some(m) = self.mixers.get(key) {
                m.set(mix.clone());
                continue;
            }
            let dest = if self.recording.contains(key) {
                let name = format!("Cascadio {}.wav", win::timestamp());
                Dest::File(self.shared.recordings.join(name))
            } else {
                Dest::Device(key.clone())
            };
            self.mixers
                .insert(key.clone(), Mixer::start(dest, mix.clone()));
        }
    }

    fn adjust(&mut self, cmd: Cmd) {
        let none = std::ptr::null();
        match cmd {
            Cmd::App { exe, volume, muted } => {
                let volume = volume.map(|v| v.clamp(FLOOR, 1.0));
                if let Some(v) = volume {
                    // The mixer is told first: a copy may dip for an instant, never jump.
                    self.volumes.insert(exe.clone(), v);
                    self.mix(&self.plan());
                }
                for s in self.sessions.iter().filter(|s| exe_of(&s.path) == exe) {
                    unsafe {
                        if let Some(v) = volume {
                            let _ = s.volume.SetMasterVolume(v, none);
                        }
                        if let Some(m) = muted {
                            let _ = s.volume.SetMute(m, none);
                        }
                    }
                }
            }
            Cmd::Device { id, volume, muted } => {
                let mut all = self.outputs.iter().chain(&self.mics);
                let device = all.find(|d| d.id == id);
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
            Cmd::Apply | Cmd::ToggleMics | Cmd::Record { .. } | Cmd::Quit { .. } => {}
        }
    }

    /// Those of the open setup, or the one of Windows when there is none.
    fn own_mics(&self) -> Vec<&IAudioEndpointVolume> {
        // Not `self.graph`, which is empty during a pause.
        let c = self.shared.config.lock().unwrap();
        let placed = |d: &&Device| {
            let mut nodes = c.graph.nodes.iter();
            nodes.any(|n| n.kind == Kind::Mic && n.key == d.id)
        };
        let mut mics: Vec<_> = self.mics.iter().filter(placed).collect();
        if mics.is_empty() {
            let default = self.default_mic.as_ref();
            mics.extend(self.mics.iter().find(|d| Some(&d.id) == default));
        }
        mics.iter().filter_map(|d| d.volume.as_ref()).collect()
    }

    /// Nobody can hear the user: one microphone still open is enough to say no.
    fn muted(&self) -> bool {
        let all = self.own_mics();
        let off = |v: &&IAudioEndpointVolume| unsafe { v.GetMute() }.is_ok_and(|m| m.as_bool());
        !all.is_empty() && all.iter().all(off)
    }

    fn toggle_mics(&self) {
        let mute = !self.muted();
        for v in self.own_mics() {
            let _ = unsafe { v.SetMute(mute, std::ptr::null()) };
        }
        // What Windows really did, not what was asked.
        if !self.own_mics().is_empty() {
            win::mic_notes(self.muted());
        }
    }

    fn metrics(&mut self) -> Metrics {
        let (at, used, _) = self.cpu;
        if at.elapsed() > Duration::from_secs(2) {
            let now = win::own_cpu_seconds();
            let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
            // A page that closed takes its past time away with it.
            let share = (now - used).max(0.0) / at.elapsed().as_secs_f64() / cores as f64;
            self.cpu = (
                Instant::now(),
                now,
                if used > 0.0 {
                    share as f32 * 100.0
                } else {
                    0.0
                },
            );
        }
        let stats = || self.mixers.values().map(|m| &m.stats);
        Metrics {
            uptime: self.on_since.map_or(0, |t| t.elapsed().as_secs()),
            latency: stats().map(|s| s.latency.load(Relaxed)).max().unwrap_or(0),
            lost: self.lost + stats().map(|s| s.lost.load(Relaxed)).sum::<u32>(),
            cpu: self.cpu.2,
            mixers: self.mixers.len(),
        }
    }

    fn state(&mut self) -> State {
        let metrics = self.metrics();
        let level = |d: &Device| d.meter.as_ref().map_or([0.0; 2], win::levels);
        let names = self.shared.identities.lock().unwrap();
        let mut apps: BTreeMap<String, AppState> = BTreeMap::new();
        for s in self.sessions.iter().filter(|s| s.path != cast::APP) {
            let exe = exe_of(&s.path);
            let now = win::levels(&s.meter);
            let a = apps.entry(exe.clone()).or_insert_with(|| AppState {
                name: names.get(&exe).map_or(exe.clone(), |(n, _)| n.clone()),
                volume: unsafe { s.volume.GetMasterVolume() }.unwrap_or(1.0),
                muted: unsafe { s.volume.GetMute() }.is_ok_and(|m| m.as_bool()),
                level: [0.0; 2],
                outputs: vec![],
                copied: self.fixed.contains(&exe),
                exe,
            });
            (0..2).for_each(|c| a.level[c] = a.level[c].max(now[c]));
            if s.active && !a.outputs.contains(&s.device) {
                a.outputs.push(s.device.clone());
            }
        }
        drop(names);
        let mut levels: HashMap<String, Frame> = HashMap::new();
        for m in self.mixers.values() {
            for (id, f) in m.stats.levels.lock().unwrap().drain() {
                let l = levels.entry(id).or_default();
                (0..2).for_each(|c| l[c] = l[c].max(f[c]));
            }
        }
        let volume = |d: &Device| unsafe { d.volume.as_ref()?.GetMasterVolumeLevelScalar().ok() };
        let muted = |d: &Device| unsafe { d.volume.as_ref()?.GetMute().ok() };
        State {
            apps: apps.into_values().collect(),
            outputs: self
                .outputs
                .iter()
                .map(|d| OutputState {
                    id: d.id.clone(),
                    name: d.name.clone(),
                    volume: volume(d).unwrap_or(1.0),
                    muted: muted(d).is_some_and(|m| m.as_bool()),
                    level: level(d),
                    default: self.default.as_ref() == Some(&d.id),
                    stream: cable::is_cable(&d.name),
                    hardware: d.hardware,
                })
                .collect(),
            mics: self
                .mics
                .iter()
                // The other end of the stream output is not a microphone.
                .filter(|d| !cable::is_cable(&d.name))
                .map(|d| MicState {
                    default: self.default_mic.as_ref() == Some(&d.id),
                    muted: muted(d).is_some_and(|m| m.as_bool()),
                    id: d.id.clone(),
                    name: d.name.clone(),
                    level: level(d),
                })
                .collect(),
            tabs: tabs::list(),
            levels,
            recording: self
                .recording
                .iter()
                .filter_map(|id| {
                    Some((id.clone(), self.mixers.get(id)?.started.elapsed().as_secs()))
                })
                .collect(),
            metrics,
            error: self.error.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tests::node;

    #[test]
    fn a_web_view_takes_the_name_of_its_app() {
        let path = |pid| match pid {
            1 => "C:\\app\\Compagnon.exe".to_string(),
            2 | 3 | 5 => "C:\\edge\\msedgewebview2.exe".to_string(),
            _ => String::new(),
        };
        let parents = HashMap::from([(3, 2), (2, 1), (5, 9), (6, 7), (7, 6)]);
        assert_eq!(host(3, &parents, path), Some(path(1)));
        assert_eq!(host(5, &parents, path), None, "its app is gone");
        assert_eq!(host(1, &parents, path), None);

        let mut c = Config::default();
        assert!(!one_webview(&c));
        c.silenced.insert(WEBVIEW.into(), vec![]);
        assert!(one_webview(&c));
        let mut c = Config::default();
        let mut g = Graph::default();
        g.nodes.push(node(WEBVIEW, Kind::App));
        c.profiles.insert("Autre".into(), g);
        assert!(one_webview(&c));
    }
}
