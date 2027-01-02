//! Copies and mixes sound: one mixer per output (or recording) that Windows cannot feed alone.
//! Each source is captured on its own thread; the mixer runs the effects at the output's pace.

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::KernelStreaming::WAVE_FORMAT_EXTENSIBLE;
use windows::Win32::System::Com::StructuredStorage::{
    PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0,
};
use windows::Win32::System::Com::{BLOB, CLSCTX_ALL};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::Win32::System::Variant::VT_BLOB;
use windows::core::{GUID, HRESULT, HSTRING, IUnknown, Interface, Ref, Result, implement};

use crate::dsp::{Frame, Fx};
use crate::model::Source;
use crate::plan::{Input, Mix};
use crate::sounds::{BOARD, Voices};
use crate::{tabs, win};

const RATE: u32 = 48_000;

pub enum Dest {
    Device(String),
    File(PathBuf),
}

#[derive(Default)]
pub struct Stats {
    /// Estimated added delay, in milliseconds.
    pub latency: AtomicU32,
    /// Audible holes since the start.
    pub lost: AtomicU32,
    /// Loudest value per block since it was last read.
    pub levels: Mutex<HashMap<String, Frame>>,
}

pub struct Mixer {
    next: Arc<Mutex<Option<Mix>>>,
    pub stats: Arc<Stats>,
    pub started: Instant,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Mixer {
    pub fn start(dest: Dest, mix: Mix) -> Self {
        let next = Arc::new(Mutex::new(Some(mix)));
        let stats = Arc::new(Stats::default());
        let stop = Arc::new(AtomicBool::new(false));
        let mut d = Desk {
            next: next.clone(),
            stats: stats.clone(),
            mix: Mix::default(),
            lines: HashMap::new(),
            voices: Voices::default(),
            fx: HashMap::new(),
            bufs: vec![],
        };
        let s = stop.clone();
        let thread = std::thread::spawn(move || {
            win::init_com();
            win::thread_priority_pro_audio();
            flush_denormals();
            // On error (device unplugged) the engine sees `alive() == false` and starts again.
            let end = match &dest {
                Dest::Device(id) => play(id, &mut d, &s).map_err(|e| e.to_string()),
                Dest::File(path) => record(path, &mut d, &s).map_err(|e| e.to_string()),
            };
            if let Err(e) = end {
                eprintln!("mixer: {e}");
            }
        });
        Self {
            next,
            stats,
            started: Instant::now(),
            stop,
            thread: Some(thread),
        }
    }

    /// Changes the blocks without cutting the sound.
    pub fn set(&self, mix: Mix) {
        *self.next.lock().unwrap() = Some(mix);
    }

    pub fn alive(&self) -> bool {
        self.thread.as_ref().is_some_and(|t| !t.is_finished())
    }
}

impl Drop for Mixer {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Fading echoes end in numbers so small that the processor becomes very slow: make them zero.
fn flush_denormals() {
    #[cfg(target_arch = "x86_64")]
    unsafe {
        let mut csr = 0u32;
        std::arch::asm!("stmxcsr [{0}]", "or dword ptr [{0}], 0x8040", "ldmxcsr [{0}]", in(reg) &mut csr);
    }
}

/// What one mixer thread owns.
struct Desk {
    next: Arc<Mutex<Option<Mix>>>,
    stats: Arc<Stats>,
    mix: Mix,
    lines: HashMap<Source, Line>,
    voices: Voices,
    fx: HashMap<String, Fx>,
    bufs: Vec<Vec<Frame>>,
}

impl Desk {
    fn update(&mut self) {
        // Never wait for the engine here: a missed turn is caught up 10 ms later.
        let Some(mix) = self.next.try_lock().ok().and_then(|mut n| n.take()) else {
            return;
        };
        let mut used = HashSet::new();
        for step in &mix.steps {
            for s in step.sources.iter().filter(|s| **s != Source::Sounds) {
                used.insert(s.clone());
                if !self.lines.get(s).is_some_and(|l| l.0.alive.load(Relaxed)) {
                    self.lines
                        .insert(s.clone(), Line::open(s.clone(), step.volume));
                }
                self.lines[s].0.volume.store(step.volume.to_bits(), Relaxed);
            }
            if !step.node.kind.is_source() {
                let fx = self.fx.entry(step.node.id.clone());
                fx.or_insert_with(|| Fx::new(&step.node)).set(&step.node);
            }
        }
        self.lines.retain(|s, _| used.contains(s));
        self.fx
            .retain(|id, _| mix.steps.iter().any(|s| s.node.id == *id));
        self.bufs.resize_with(mix.steps.len(), Vec::new);
        self.mix = mix;
    }

    fn render(&mut self, out: &mut [Frame]) {
        self.update();
        let mut levels = self.stats.levels.try_lock();
        for (i, step) in self.mix.steps.iter().enumerate() {
            let (before, rest) = self.bufs.split_at_mut(i);
            let buf = &mut rest[0];
            buf.clear();
            buf.resize(out.len(), [0.0; 2]);
            for s in &step.sources {
                if *s == Source::Sounds {
                    self.voices.add_to(&BOARD, buf, step.gain);
                    continue;
                }
                let mut q = self.lines[s].0.fifo.lock().unwrap();
                q.add_to(buf, step.gain);
                self.stats
                    .lost
                    .fetch_add(std::mem::take(&mut q.lost), Relaxed);
            }
            sum(before, &step.inputs, buf);
            if let Some(fx) = self.fx.get_mut(&step.node.id).filter(|_| !step.node.off) {
                fx.run(buf);
            }
            if let Ok(l) = &mut levels {
                let top = l.entry(step.node.id.clone()).or_default();
                buf.iter()
                    .for_each(|f| (0..2).for_each(|c| top[c] = top[c].max(f[c].abs())));
            }
        }
        out.fill([0.0; 2]);
        sum(&self.bufs, &self.mix.inputs, out);
        for s in out.iter_mut().flatten() {
            *s = if s.is_finite() {
                s.clamp(-1.0, 1.0)
            } else {
                0.0
            };
        }
    }

    fn waiting(&self) -> usize {
        let len = |l: &Line| l.0.fifo.lock().unwrap().q.len();
        self.lines.values().map(len).max().unwrap_or(0)
    }
}

fn sum(bufs: &[Vec<Frame>], inputs: &[Input], out: &mut [Frame]) {
    for i in inputs {
        for (o, f) in out.iter_mut().zip(&bufs[i.step]) {
            o[i.into as usize] += f[i.out as usize];
        }
    }
}

/// Keeps the delay bounded although both devices have their own clock.
struct Fifo {
    q: VecDeque<Frame>,
    /// Frames kept in reserve to absorb irregular packets.
    reserve: usize,
    primed: bool,
    last: Frame,
    /// Frames of silence given since it ran dry.
    dry: usize,
    lost: u32,
}

/// 20 ms.
const TARGET: usize = 960;
/// 60 ms: a browser is less regular than Windows.
const TAB_TARGET: usize = 2_880;
/// Above this the source is far ahead (the output was stalled): jump back to the reserve.
const MAX: usize = 9_600;
/// A longer hole is the app being paused, not a loss.
const PAUSE: usize = 9_600;

impl Fifo {
    fn new(reserve: usize) -> Self {
        Self {
            reserve,
            q: VecDeque::with_capacity(MAX * 2),
            primed: false,
            last: [0.0; 2],
            dry: PAUSE,
            lost: 0,
        }
    }

    fn push(&mut self, f: Frame) {
        // Bounded even if the output never asks for anything.
        if self.q.len() < MAX * 2 {
            self.q.push_back(f);
        }
    }

    fn add_to(&mut self, out: &mut [Frame], gain: f32) {
        if !self.primed && self.q.len() < self.reserve + out.len() {
            self.dry += out.len();
            return;
        }
        if !self.primed {
            self.lost += u32::from(self.dry < PAUSE);
            self.primed = true;
        }
        if self.q.len() > MAX {
            self.lost += 1;
            self.q
                .drain(..self.q.len() - self.reserve - out.len().min(MAX - self.reserve));
        }
        // One frame skipped or repeated per block corrects the drift inaudibly.
        let left = self.q.len() as isize - out.len() as isize;
        let skip = left > 2 * self.reserve as isize;
        let repeat = left < self.reserve as isize / 4;
        for (i, o) in out.iter_mut().enumerate() {
            if skip && i == 0 {
                self.q.pop_front();
            }
            if !(repeat && i == 0) {
                match self.q.pop_front() {
                    Some(f) => self.last = f,
                    None => {
                        self.dry = if self.primed { 0 } else { self.dry } + 1;
                        self.primed = false;
                        self.last = [0.0; 2];
                    }
                }
            }
            (0..2).for_each(|c| o[c] += self.last[c] * gain);
        }
    }
}

struct LineState {
    fifo: Mutex<Fifo>,
    volume: AtomicU32,
    alive: AtomicBool,
    stop: AtomicBool,
}

/// A source being captured.
struct Line(Arc<LineState>);

impl Line {
    fn open(source: Source, volume: f32) -> Self {
        let reserve = match source {
            Source::Tab(_) => TAB_TARGET,
            _ => TARGET,
        };
        let state = Arc::new(LineState {
            fifo: Mutex::new(Fifo::new(reserve)),
            volume: AtomicU32::new(volume.to_bits()),
            alive: AtomicBool::new(true),
            stop: AtomicBool::new(false),
        });
        let s = state.clone();
        std::thread::spawn(move || {
            win::init_com();
            win::thread_priority_pro_audio();
            // The app closed, the microphone was unplugged: the next plan opens it again if needed.
            if let Err(e) = capture(&source, &s) {
                eprintln!("capture {source:?}: {e}");
            }
            s.alive.store(false, Relaxed);
        });
        Self(state)
    }
}

impl Drop for Line {
    fn drop(&mut self) {
        // Not joined: the mixer thread must never wait.
        self.0.stop.store(true, Relaxed);
    }
}

/// Gives back its level to an app captured below its normal volume (see `plan::SILENT`).
#[derive(Default)]
struct Restore {
    hold: usize,
}

impl Restore {
    /// Gain for a packet whose loudest value is `peak`, when the app is expected at `volume`.
    fn gain(&mut self, peak: f32, volume: f32, frames: usize) -> f32 {
        // Louder than possible: a sound that was not turned down yet. Amplifying it would hurt ears.
        if peak > volume * 1.5 {
            self.hold = RATE as usize / 2;
        }
        let safe = self.hold > 0 || volume >= 1.0;
        self.hold = self.hold.saturating_sub(frames);
        if safe { 1.0 } else { 1.0 / volume.max(1e-9) }
    }
}

/// Stereo from Windows' 7.1 order: FL FR C LFE BL BR SL SR.
fn downmix(f: &[f32]) -> Frame {
    if f.len() < 8 {
        return [f[0], f[1]];
    }
    const K: f32 = std::f32::consts::FRAC_1_SQRT_2;
    [0, 1].map(|c| f[c] + K * (f[2] + f[4 + c] + f[6 + c]))
}

/// Asking for stereo makes Windows turn the sound down by 13 dB when the app plays on a 7.1
/// device, so apps are captured in 7.1 and mixed here.
fn format(channels: u16) -> WAVEFORMATEXTENSIBLE {
    let align = channels * 4;
    WAVEFORMATEXTENSIBLE {
        Format: WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_EXTENSIBLE as u16,
            nChannels: channels,
            nSamplesPerSec: RATE,
            nAvgBytesPerSec: RATE * align as u32,
            nBlockAlign: align,
            wBitsPerSample: 32,
            cbSize: 22,
        },
        Samples: WAVEFORMATEXTENSIBLE_0 {
            wValidBitsPerSample: 32,
        },
        dwChannelMask: if channels == 8 { 0x63F } else { 0x3 },
        // KSDATAFORMAT_SUBTYPE_IEEE_FLOAT
        SubFormat: GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71),
    }
}

const CONVERT: u32 = AUDCLNT_STREAMFLAGS_EVENTCALLBACK
    | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
    | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;

unsafe fn initialize(client: &IAudioClient, flags: u32, channels: u16) -> Result<()> {
    let fmt = format(channels);
    let fmt = &raw const fmt as *const WAVEFORMATEX;
    unsafe { client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 200_000, 0, fmt, None) }
}

fn capture(source: &Source, line: &LineState) -> Result<()> {
    unsafe {
        let (client, channels) = match source {
            Source::App(pid) => {
                let c = app_client(*pid)?;
                let flags = CONVERT | AUDCLNT_STREAMFLAGS_LOOPBACK;
                match initialize(&c, flags, 8) {
                    Ok(()) => (c, 8),
                    Err(_) => {
                        let c = app_client(*pid)?;
                        initialize(&c, flags, 2)?;
                        (c, 2)
                    }
                }
            }
            Source::Mic(id) => {
                let c = device_client(id)?;
                initialize(&c, CONVERT, 2)?;
                (c, 2)
            }
            // Read from memory by `Voices`.
            Source::Sounds => return Ok(()),
            Source::Tab(key) => {
                listen(key, line);
                return Ok(());
            }
        };
        let event = Event(CreateEventW(None, false, false, None)?);
        client.SetEventHandle(event.0)?;
        let packets: IAudioCaptureClient = client.GetService()?;
        client.Start()?;
        let mut restore = Restore::default();
        let mut last = Instant::now() - Duration::from_secs(1);
        while !line.stop.load(Relaxed) {
            // The timeout only lets us notice `stop` and lost devices.
            WaitForSingleObject(event.0, 200);
            while packets.GetNextPacketSize()? > 0 {
                let (mut data, mut n, mut fl) = (std::ptr::null_mut(), 0, 0);
                packets.GetBuffer(&mut data, &mut n, &mut fl, None, None)?;
                let mut q = line.fifo.lock().unwrap();
                let hole = fl & AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY.0 as u32 != 0;
                q.lost += u32::from(hole && last.elapsed() < Duration::from_millis(200));
                last = Instant::now();
                if fl & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 {
                    (0..n).for_each(|_| q.push([0.0; 2]));
                } else {
                    let all = std::slice::from_raw_parts(data as *const f32, n as usize * channels);
                    let peak = all.iter().fold(0f32, |m, s| m.max(s.abs()));
                    let volume = f32::from_bits(line.volume.load(Relaxed));
                    let g = restore.gain(peak, volume, n as usize);
                    let frames = all.chunks_exact(channels).map(downmix);
                    frames.for_each(|f| q.push(f.map(|s| s * g)));
                }
                drop(q);
                packets.ReleaseBuffer(n)?;
            }
        }
        let _ = client.Stop();
        Ok(())
    }
}

/// Until the tab stops sending, or nobody needs it.
fn listen(key: &str, line: &LineState) {
    let Some(packets) = tabs::listen(key) else {
        return;
    };
    while !line.stop.load(Relaxed) {
        // The timeout only lets us notice `stop`.
        match packets.recv_timeout(Duration::from_millis(200)) {
            Ok(frames) => {
                let mut q = line.fifo.lock().unwrap();
                frames.iter().for_each(|f| q.push(*f));
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
    }
}

fn play(id: &str, desk: &mut Desk, stop: &AtomicBool) -> Result<()> {
    unsafe {
        let out = device_client(id)?;
        initialize(&out, CONVERT, 2)?;
        let event = Event(CreateEventW(None, false, false, None)?);
        out.SetEventHandle(event.0)?;
        let render: IAudioRenderClient = out.GetService()?;
        let size = out.GetBufferSize()?;
        out.Start()?;
        while !stop.load(Relaxed) {
            WaitForSingleObject(event.0, 200);
            let queued = out.GetCurrentPadding()?;
            let free = size - queued;
            if free > 0 {
                // One Windows period (10 ms) is spent on the way in, the rest is waiting here.
                let frames = desk.waiting() as u32 + queued;
                desk.stats
                    .latency
                    .store(10 + frames / (RATE / 1000), Relaxed);
                let buf = render.GetBuffer(free)? as *mut Frame;
                desk.render(std::slice::from_raw_parts_mut(buf, free as usize));
                render.ReleaseBuffer(free, 0)?;
            }
        }
        let _ = out.Stop();
        Ok(())
    }
}

/// 16-bit WAV files hold at most 4 GB, about 6 hours: go on in a second file.
const WAV_MAX: u32 = 4_000_000_000;

struct Wav {
    file: std::io::BufWriter<std::fs::File>,
    bytes: u32,
}

impl Wav {
    fn create(path: &Path) -> std::io::Result<Self> {
        std::fs::create_dir_all(path.parent().unwrap_or(Path::new(".")))?;
        let file = std::fs::File::create_new(path)?;
        let mut w = Self {
            file: std::io::BufWriter::new(file),
            bytes: 0,
        };
        w.header()?;
        Ok(w)
    }

    /// Written again every second: the file stays readable even after a crash.
    fn header(&mut self) -> std::io::Result<()> {
        self.file.seek(SeekFrom::Start(0))?;
        self.file.write_all(b"RIFF")?;
        self.file.write_all(&(36 + self.bytes).to_le_bytes())?;
        self.file.write_all(b"WAVEfmt \x10\0\0\0\x01\0\x02\0")?;
        self.file.write_all(&RATE.to_le_bytes())?;
        self.file.write_all(&(RATE * 4).to_le_bytes())?;
        self.file.write_all(b"\x04\0\x10\0data")?;
        self.file.write_all(&self.bytes.to_le_bytes())?;
        self.file.seek(SeekFrom::End(0))?;
        Ok(())
    }

    fn write(&mut self, frames: &[Frame]) -> std::io::Result<()> {
        for s in frames.iter().flatten() {
            self.file
                .write_all(&((s * 32767.0).round() as i16).to_le_bytes())?;
        }
        self.bytes += frames.len() as u32 * 4;
        Ok(())
    }
}

fn record(path: &Path, desk: &mut Desk, stop: &AtomicBool) -> std::io::Result<()> {
    let mut wav = Wav::create(path)?;
    let (start, mut done, mut part) = (Instant::now(), 0u64, 1);
    let mut buf = Vec::new();
    while !stop.load(Relaxed) {
        std::thread::sleep(Duration::from_millis(10));
        let due = (start.elapsed().as_secs_f64() * RATE as f64) as u64;
        // After the computer slept, the missing hours are not written.
        let n = (due - done).min(RATE as u64);
        buf.resize(n as usize, [0.0; 2]);
        desk.render(&mut buf);
        wav.write(&buf)?;
        if due / RATE as u64 != done / RATE as u64 {
            wav.header()?;
        }
        done = due;
        if wav.bytes > WAV_MAX {
            wav.header()?;
            part += 1;
            let name = path.file_stem().unwrap_or_default().to_string_lossy();
            wav = Wav::create(&path.with_file_name(format!("{name} ({part}).wav")))?;
        }
    }
    wav.header()?;
    wav.file.flush()
}

#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Done(mpsc::Sender<()>);

impl IActivateAudioInterfaceCompletionHandler_Impl for Done_Impl {
    fn ActivateCompleted(&self, _: Ref<IActivateAudioInterfaceAsyncOperation>) -> Result<()> {
        let _ = self.0.send(());
        Ok(())
    }
}

/// Captures one process and its children, whatever output they play on.
fn app_client(pid: u32) -> Result<IAudioClient> {
    unsafe {
        let mut params = AUDIOCLIENT_ACTIVATION_PARAMS {
            ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
            Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
                ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                    TargetProcessId: pid,
                    ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
                },
            },
        };
        // ManuallyDrop: the blob points to our stack, PropVariantClear must not free it.
        let prop = std::mem::ManuallyDrop::new(PROPVARIANT {
            Anonymous: PROPVARIANT_0 {
                Anonymous: std::mem::ManuallyDrop::new(PROPVARIANT_0_0 {
                    vt: VT_BLOB,
                    wReserved1: 0,
                    wReserved2: 0,
                    wReserved3: 0,
                    Anonymous: PROPVARIANT_0_0_0 {
                        blob: BLOB {
                            cbSize: size_of_val(&params) as u32,
                            pBlobData: &raw mut params as *mut u8,
                        },
                    },
                }),
            },
        });
        let (tx, rx) = mpsc::channel();
        let handler: IActivateAudioInterfaceCompletionHandler = Done(tx).into();
        let op = ActivateAudioInterfaceAsync(
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
            &IAudioClient::IID,
            Some(&*prop),
            &handler,
        )?;
        let _ = rx.recv_timeout(Duration::from_secs(5));
        let mut hr = HRESULT(0);
        let mut client: Option<IUnknown> = None;
        op.GetActivateResult(&mut hr, &mut client)?;
        hr.ok()?;
        client.ok_or_else(windows::core::Error::empty)?.cast()
    }
}

fn device_client(id: &str) -> Result<IAudioClient> {
    unsafe {
        win::enumerator()?
            .GetDevice(&HSTRING::from(id))?
            .Activate(CLSCTX_ALL, None)
    }
}

struct Event(HANDLE);
impl Drop for Event {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs `secs` of audio where the source is `drift` times faster than the output.
    fn simulate(drift: f64, secs: usize) -> (usize, u32) {
        let mut f = Fifo::new(TARGET);
        let mut owed = 0.0;
        for _ in 0..secs * 100 {
            owed += 480.0 * drift;
            while owed >= 1.0 {
                f.push([0.5; 2]);
                owed -= 1.0;
            }
            f.add_to(&mut [[0.0; 2]; 480], 1.0);
        }
        (f.q.len(), f.lost)
    }

    #[test]
    fn delay_stays_bounded_when_clocks_drift() {
        for drift in [0.999, 0.9999, 1.0, 1.0001, 1.001] {
            let (left, lost) = simulate(drift, 120);
            assert!(
                left <= 2 * TARGET + 480,
                "drift {drift}: {left} frames late"
            );
            assert!(left > 0 && lost == 0, "drift {drift}: ran dry");
        }
    }

    #[test]
    fn a_hole_is_counted_and_a_pause_is_not() {
        let mut f = Fifo::new(TARGET);
        let feed = |f: &mut Fifo, n| (0..n).for_each(|_| f.push([0.5; 2]));
        let play = |f: &mut Fifo, blocks| {
            let mut out = [[0.0; 2]; 480];
            for _ in 0..blocks {
                out = [[0.0; 2]; 480];
                f.add_to(&mut out, 1.0);
            }
            out[479]
        };
        feed(&mut f, 19_000);
        assert_eq!(play(&mut f, 1), [0.5; 2]);
        assert!(
            f.q.len() <= 2 * TARGET && f.lost == 1,
            "a stall is caught up"
        );
        assert_eq!(play(&mut f, 8), [0.0; 2]);
        feed(&mut f, 1_500);
        play(&mut f, 1);
        assert_eq!(f.lost, 2, "short hole");
        play(&mut f, 100);
        feed(&mut f, 1_500);
        assert_eq!(play(&mut f, 1), [0.5; 2]);
        assert_eq!(f.lost, 2, "a pause is not a loss");
    }

    #[test]
    fn a_silenced_app_gets_its_level_back_and_a_surprise_is_never_amplified() {
        let mut r = Restore::default();
        assert_eq!(r.gain(0.5, 1.0, 480), 1.0);
        assert!((r.gain(0.5e-4, 1e-4, 480) * 1e-4 - 1.0).abs() < 1e-3);
        // A new sound of the same app arrives at full level.
        assert_eq!(r.gain(0.3, 1e-4, 480), 1.0);
        assert_eq!(r.gain(0.5e-4, 1e-4, 480), 1.0, "held for a while");
        for _ in 0..60 {
            r.gain(0.0, 1e-4, 480);
        }
        assert!(r.gain(0.5e-4, 1e-4, 480) > 9_000.0);
        assert!(r.gain(0.0, 0.0, 480).is_finite());
    }

    #[test]
    fn surround_is_mixed_down() {
        assert_eq!(
            downmix(&[0.1, 0.2, 0.0, 0.9, 0.0, 0.0, 0.0, 0.0]),
            [0.1, 0.2]
        );
        assert!(downmix(&[0.0, 0.0, 0.0, 0.0, 0.5, 0.0, 0.0, 0.0])[0] > 0.3);
        assert_eq!(downmix(&[0.1, 0.2]), [0.1, 0.2]);
    }

    #[test]
    fn a_recording_is_a_valid_wav() {
        let path = std::env::temp_dir().join(format!("cascadio-{}.wav", std::process::id()));
        let mut w = Wav::create(&path).unwrap();
        w.write(&[[1.0, -1.0]; 100]).unwrap();
        w.header().unwrap();
        drop(w);
        let b = std::fs::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(
            (b.len(), &b[..4], &b[36..40]),
            (444, &b"RIFF"[..], &b"data"[..])
        );
        assert_eq!(b[40..48], [144, 1, 0, 0, 0xff, 0x7f, 1, 0x80]);
    }
}
