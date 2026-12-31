//! The voice changer: pitch, robot, radio, echo; and the ready-made voices.

use std::f32::consts::TAU;

use serde::Serialize;

use crate::dsp::Frame;

const RATE: f32 = 48_000.0;

/// Same names as the settings of `Kind::Voice`.
#[derive(Clone, Copy, Serialize)]
pub struct Preset {
    pub name: &'static str,
    pub pitch: f32,
    pub robot: f32,
    pub radio: f32,
    pub echo: f32,
}

const fn preset(name: &'static str, pitch: f32, robot: f32, radio: f32, echo: f32) -> Preset {
    Preset {
        name,
        pitch,
        robot,
        radio,
        echo,
    }
}

pub const PRESETS: [Preset; 10] = [
    preset("Normale", 0.0, 0.0, 0.0, 0.0),
    preset("Grave", -4.0, 0.0, 0.0, 0.0),
    preset("Aiguë", 4.0, 0.0, 0.0, 0.0),
    preset("Hélium", 9.0, 0.0, 0.0, 0.0),
    preset("Géant", -8.0, 0.0, 0.0, 15.0),
    preset("Démon", -10.0, 30.0, 0.0, 35.0),
    preset("Robot", 0.0, 100.0, 0.0, 0.0),
    preset("Alien", 6.0, 60.0, 0.0, 25.0),
    preset("Radio", 0.0, 0.0, 100.0, 0.0),
    preset("Grotte", 0.0, 0.0, 0.0, 70.0),
];

impl Preset {
    pub fn params(&self) -> [(&'static str, f32); 4] {
        [
            ("pitch", self.pitch),
            ("robot", self.robot),
            ("radio", self.radio),
            ("echo", self.echo),
        ]
    }
}

pub fn find(name: &str) -> Option<&'static Preset> {
    let name = name.trim().to_lowercase();
    PRESETS.iter().find(|p| p.name.to_lowercase() == name)
}

/// Samples kept, a power of two.
const LINE: usize = 4096;
/// Length of the crossfade when the reading point jumps.
const FADE: usize = 480;
/// Closest reading point: an octave up catches up `FADE` samples during a crossfade.
const NEAR: f32 = FADE as f32 + 4.0;
/// Jumps cover one period of any voice (50 to 200 Hz, or several periods of a higher one).
const JUMPS: std::ops::Range<usize> = 240..960;
const FAR: f32 = NEAR + JUMPS.end as f32;
const ECHO: usize = 9_600;

/// Reads the last 30 ms faster or slower. When it runs out, it jumps to where the sound looks the
/// same, so that the ear does not notice.
pub(crate) struct Voice {
    line: Vec<Frame>,
    at: usize,
    delay: f32,
    /// Reading point being left, and samples of crossfade to go.
    old: f32,
    fade: usize,
    phase: f32,
    /// Two high-pass then two low-pass filters.
    band: [Frame; 4],
    echo: Vec<Frame>,
    echo_at: usize,
}

impl Voice {
    pub fn new() -> Self {
        Self {
            line: vec![[0.0; 2]; LINE],
            at: 0,
            delay: NEAR,
            old: NEAR,
            fade: 0,
            phase: 0.0,
            band: [[0.0; 2]; 4],
            echo: vec![[0.0; 2]; ECHO],
            echo_at: 0,
        }
    }

    pub fn run(&mut self, buf: &mut [Frame], p: &[f32]) {
        let ratio = 2f32.powf(p[0] / 12.0);
        let (robot, radio, echo) = (p[1] / 100.0, p[2] / 100.0, p[3] / 100.0);
        let pole = |hz: f32| 1.0 - (-TAU * hz / RATE).exp();
        let (high, low) = (pole(400.0), pole(2_800.0));
        for f in buf {
            self.at = (self.at + 1) % LINE;
            self.line[self.at] = *f;
            if ratio != 1.0 {
                *f = self.shifted(ratio);
            }
            self.phase = (self.phase + 55.0 / RATE).fract();
            let buzz = 1.0 + robot * ((TAU * self.phase).sin() * 1.4 - 1.0);
            let last = self.echo[self.echo_at];
            for c in 0..2 {
                f[c] *= buzz;
                let mut thin = f[c];
                for b in &mut self.band[..2] {
                    b[c] += (thin - b[c]) * high;
                    thin -= b[c];
                }
                for b in &mut self.band[2..] {
                    b[c] += (thin - b[c]) * low;
                    thin = b[c];
                }
                f[c] += ((thin * 4.0).tanh() * 0.6 - f[c]) * radio;
                self.echo[self.echo_at][c] = f[c] + last[c] * 0.5;
                f[c] += last[c] * echo * 0.7;
            }
            self.echo_at = (self.echo_at + 1) % ECHO;
        }
    }

    fn shifted(&mut self, ratio: f32) -> Frame {
        self.delay += 1.0 - ratio;
        self.old += 1.0 - ratio;
        if self.fade == 0 && !(NEAR..=FAR).contains(&self.delay) {
            self.old = self.delay;
            self.delay = self.alike(self.delay < NEAR);
            self.fade = FADE;
        }
        let new = self.read(self.delay);
        if self.fade == 0 {
            return new;
        }
        self.fade -= 1;
        let (old, k) = (self.read(self.old), self.fade as f32 / FADE as f32);
        [0, 1].map(|c| new[c] + (old[c] - new[c]) * k)
    }

    fn read(&self, delay: f32) -> Frame {
        let (whole, part) = (delay as usize, delay.fract());
        let [a, b] = [0, 1].map(|k| self.line[(self.at + 2 * LINE - whole - k) % LINE]);
        [0, 1].map(|c| a[c] + (b[c] - a[c]) * part)
    }

    /// The reading point, one jump away, whose surroundings look most like the current ones.
    fn alike(&self, back: bool) -> f32 {
        let mono = |delay: usize| {
            let f = self.line[(self.at + 2 * LINE - delay) % LINE];
            f[0] + f[1]
        };
        let here = self.delay as usize;
        let score = |jump: usize| {
            let there = if back { here + jump } else { here - jump };
            let (mut same, mut power) = (0.0, 1e-9);
            for k in (0..FADE).step_by(4) {
                let y = mono(there + k);
                same += mono(here + k) * y;
                power += y * y;
            }
            same / power.sqrt()
        };
        let mut best = (f32::MIN, JUMPS.start);
        for jump in JUMPS.step_by(2) {
            let s = score(jump);
            if s > best.0 {
                best = (s, jump);
            }
        }
        let jump = best.1 as f32;
        self.delay + if back { jump } else { -jump }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Kind;

    /// A second of voice-like sound (fundamental and two harmonics).
    fn sung(hz: f32) -> Vec<Frame> {
        let s = |i: usize, n: f32| (TAU * hz * n * i as f32 / RATE).sin() / n;
        (0..48_000)
            .map(|i| [(s(i, 1.0) + s(i, 2.0) + s(i, 3.0)) * 0.2; 2])
            .collect()
    }

    /// Strength of one frequency over the last half second.
    fn at(buf: &[Frame], hz: f32) -> f32 {
        let tail = &buf[24_000..];
        let part = |shift: f32| {
            let wave = |i: usize| (TAU * (hz * i as f32 / RATE + shift)).sin();
            let sum: f32 = tail.iter().enumerate().map(|(i, f)| f[0] * wave(i)).sum();
            sum * 2.0 / tail.len() as f32
        };
        part(0.0).hypot(part(0.25))
    }

    #[test]
    fn the_pitch_moves_and_the_level_stays() {
        for (pitch, hz) in [(12.0, 150.0), (5.0, 220.0), (-5.0, 220.0), (-12.0, 200.0)] {
            let mut buf = sung(hz);
            Voice::new().run(&mut buf, &[pitch, 0.0, 0.0, 0.0]);
            let wanted = hz * 2f32.powf(pitch / 12.0);
            // Jumps move the phase a little: look around the exact frequency.
            let near = (-8..=8).map(|d| at(&buf, wanted + d as f32 * 0.5));
            let got = near.fold(0.0, f32::max);
            assert!(got > 0.12, "{pitch}: {got} at {wanted} Hz");
            let step = buf[2_000..].windows(2).map(|w| (w[1][0] - w[0][0]).abs());
            let top = step.fold(0.0, f32::max);
            assert!(top < 0.06, "{pitch}: a click of {top}");
        }
    }

    #[test]
    fn a_normal_voice_is_untouched_and_presets_are_within_limits() {
        let (mut buf, before) = (sung(200.0), sung(200.0));
        Voice::new().run(&mut buf, &[0.0; 4]);
        let far = |(a, b): (&Frame, &Frame)| (a[0] - b[0]).abs() > 1e-6;
        assert!(!buf.iter().zip(&before).any(far));
        for p in &PRESETS {
            for (name, v) in p.params() {
                let spec = Kind::Voice.params().iter().find(|s| s.0 == name).unwrap();
                assert!((spec.1..=spec.2).contains(&v), "{} {name}", p.name);
            }
        }
        assert_eq!(find(" démon ").unwrap().name, "Démon");
    }
}
