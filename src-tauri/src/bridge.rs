//! A bridge copies one source (an application or a microphone) to one output.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, mpsc};
use std::thread::JoinHandle;
use std::time::Duration;

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::StructuredStorage::{
    PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0,
};
use windows::Win32::System::Com::{BLOB, CLSCTX_ALL};
use windows::Win32::System::Threading::{CreateEventW, WaitForMultipleObjects};
use windows::Win32::System::Variant::VT_BLOB;
use windows::core::{HRESULT, HSTRING, IUnknown, Interface, Ref, Result, implement};

use crate::model::Source;
use crate::win;

const RATE: u32 = 48_000;
type Frame = [f32; 2];

pub struct Bridge {
    gain: Arc<AtomicU32>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Bridge {
    pub fn start(source: Source, output: String, gain: f32) -> Self {
        let gain = Arc::new(AtomicU32::new(gain.to_bits()));
        let stop = Arc::new(AtomicBool::new(false));
        let (g, s) = (gain.clone(), stop.clone());
        let thread = std::thread::spawn(move || {
            win::init_com();
            win::thread_priority_pro_audio();
            // On error (device unplugged, app closed) the engine sees `alive() == false` and retries.
            if let Err(e) = run(&source, &output, &g, &s) {
                eprintln!("bridge {source:?} -> {output}: {e}");
            }
        });
        Self {
            gain,
            stop,
            thread: Some(thread),
        }
    }

    pub fn set_gain(&self, v: f32) {
        self.gain.store(v.to_bits(), Ordering::Relaxed);
    }

    pub fn alive(&self) -> bool {
        self.thread.as_ref().is_some_and(|t| !t.is_finished())
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Keeps the delay bounded although both devices have their own clock.
struct Fifo {
    q: VecDeque<Frame>,
    primed: bool,
    last: Frame,
}

/// 20 ms are kept in reserve to absorb irregular packets.
const TARGET: usize = 960;
/// Above this the source is far ahead (the output was stalled): jump back to TARGET.
const MAX: usize = 9_600;

impl Fifo {
    fn new() -> Self {
        Self {
            q: VecDeque::with_capacity(MAX * 2),
            primed: false,
            last: [0.0; 2],
        }
    }

    fn push(&mut self, f: Frame) {
        self.q.push_back(f);
    }

    fn fill(&mut self, out: &mut [Frame]) {
        if !self.primed && self.q.len() < TARGET + out.len() {
            out.fill([0.0; 2]);
            return;
        }
        self.primed = true;
        if self.q.len() > MAX {
            self.q
                .drain(..self.q.len() - TARGET - out.len().min(MAX - TARGET));
        }
        // One frame skipped or repeated per block corrects the drift inaudibly.
        let left = self.q.len() as isize - out.len() as isize;
        let skip = left > 2 * TARGET as isize;
        let repeat = left < TARGET as isize / 4;
        for (i, o) in out.iter_mut().enumerate() {
            if skip && i == 0 {
                self.q.pop_front();
            }
            if !(repeat && i == 0) {
                match self.q.pop_front() {
                    Some(f) => self.last = f,
                    None => {
                        self.primed = false;
                        self.last = [0.0; 2];
                    }
                }
            }
            *o = self.last;
        }
    }
}

fn format() -> WAVEFORMATEX {
    WAVEFORMATEX {
        wFormatTag: 3, // WAVE_FORMAT_IEEE_FLOAT
        nChannels: 2,
        nSamplesPerSec: RATE,
        nAvgBytesPerSec: RATE * 8,
        nBlockAlign: 8,
        wBitsPerSample: 32,
        cbSize: 0,
    }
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

fn run(source: &Source, output: &str, gain: &AtomicU32, stop: &AtomicBool) -> Result<()> {
    unsafe {
        let fmt = format();
        let convert = AUDCLNT_STREAMFLAGS_EVENTCALLBACK
            | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
            | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;

        let (input, flags) = match source {
            Source::App(pid) => (app_client(*pid)?, convert | AUDCLNT_STREAMFLAGS_LOOPBACK),
            Source::Mic(id) => (device_client(id)?, convert),
        };
        input.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 200_000, 0, &fmt, None)?;
        let in_event = Event(CreateEventW(None, false, false, None)?);
        input.SetEventHandle(in_event.0)?;
        let capture: IAudioCaptureClient = input.GetService()?;

        let out = device_client(output)?;
        out.Initialize(AUDCLNT_SHAREMODE_SHARED, convert, 200_000, 0, &fmt, None)?;
        let out_event = Event(CreateEventW(None, false, false, None)?);
        out.SetEventHandle(out_event.0)?;
        let render: IAudioRenderClient = out.GetService()?;
        let size = out.GetBufferSize()?;

        input.Start()?;
        out.Start()?;
        let mut fifo = Fifo::new();
        while !stop.load(Ordering::Relaxed) {
            // The timeout only lets us notice `stop` and lost devices.
            WaitForMultipleObjects(&[in_event.0, out_event.0], false, 200);

            while capture.GetNextPacketSize()? > 0 {
                let (mut data, mut n, mut fl) = (std::ptr::null_mut(), 0, 0);
                capture.GetBuffer(&mut data, &mut n, &mut fl, None, None)?;
                let silent = fl & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
                for f in std::slice::from_raw_parts(data as *const Frame, n as usize) {
                    fifo.push(if silent { [0.0; 2] } else { *f });
                }
                capture.ReleaseBuffer(n)?;
            }

            let free = size - out.GetCurrentPadding()?;
            if free > 0 {
                let buf = render.GetBuffer(free)? as *mut Frame;
                let buf = std::slice::from_raw_parts_mut(buf, free as usize);
                fifo.fill(buf);
                let g = f32::from_bits(gain.load(Ordering::Relaxed));
                buf.iter_mut().flatten().for_each(|s| *s *= g);
                render.ReleaseBuffer(free, 0)?;
            }
        }
        let _ = input.Stop();
        let _ = out.Stop();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs `secs` of audio where the source is `drift` times faster than the output.
    fn simulate(drift: f64, secs: usize) -> usize {
        let mut f = Fifo::new();
        let mut owed = 0.0;
        for _ in 0..secs * 100 {
            owed += 480.0 * drift;
            while owed >= 1.0 {
                f.push([0.5; 2]);
                owed -= 1.0;
            }
            f.fill(&mut [[0.0; 2]; 480]);
        }
        f.q.len()
    }

    #[test]
    fn delay_stays_bounded_when_clocks_drift() {
        for drift in [0.999, 0.9999, 1.0, 1.0001, 1.001] {
            let left = simulate(drift, 120);
            assert!(
                left <= 2 * TARGET + 480,
                "drift {drift}: {left} frames late"
            );
            assert!(left > 0, "drift {drift}: ran dry");
        }
    }

    #[test]
    fn a_stall_is_caught_up_and_a_gap_is_silent() {
        let mut f = Fifo::new();
        (0..50_000).for_each(|_| f.push([0.5; 2]));
        let mut out = [[0.0; 2]; 480];
        f.fill(&mut out);
        assert!(f.q.len() <= 2 * TARGET);
        f.q.clear();
        f.fill(&mut out);
        assert_eq!(out[479], [0.0; 2]);
    }
}
