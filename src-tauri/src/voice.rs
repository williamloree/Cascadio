//! The voice changer: pitch, robot, radio, echo; and the ready-made voices.

use std::borrow::Cow;
use std::f32::consts::TAU;

use serde::{Deserialize, Serialize};

use crate::dsp::Frame;
use crate::model::Kind;

const RATE: f32 = 48_000.0;

/// Same names as the settings of `Kind::Voice`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    pub name: Cow<'static, str>,
    pub pitch: f32,
    pub robot: f32,
    pub radio: f32,
    pub echo: f32,
}

const fn preset(name: &'static str, pitch: f32, robot: f32, radio: f32, echo: f32) -> Preset {
    Preset {
        name: Cow::Borrowed(name),
        pitch,
        robot,
        radio,
        echo,
    }
}

pub static PRESETS: [Preset; 10] = [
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

    /// It may come from a file someone shared.
    pub fn valid(&self) -> bool {
        let name = self.name.trim();
        let limits = Kind::Voice.params().iter();
        name == self.name
            && (1..=MAX_NAME).contains(&name.chars().count())
            && !name.chars().any(char::is_control)
            && limits
                .zip(self.params())
                .all(|(l, (_, v))| (l.1..=l.2).contains(&v))
    }
}

const MAX_NAME: usize = 40;
const MAX_OWN: usize = 100;

/// `own`: the voices made by the user.
pub fn find<'a>(own: &'a [Preset], name: &str) -> Option<&'a Preset> {
    let name = name.trim().to_lowercase();
    let mut all = PRESETS.iter().chain(own);
    all.find(|p| p.name.to_lowercase() == name)
}

/// Keeps a voice. The user's own one of the same name is replaced.
pub fn save(own: &mut Vec<Preset>, mut voice: Preset) -> Result<(), String> {
    voice.name = voice.name.trim().to_string().into();
    if !voice.valid() {
        return Err(format!("Un nom de 1 à {MAX_NAME} caractères."));
    }
    if let Some(ready) = find(&[], &voice.name) {
        return Err(format!("« {} » est une voix de Cascadio.", ready.name));
    }
    let name = voice.name.to_lowercase();
    if let Some(old) = own.iter_mut().find(|v| v.name.to_lowercase() == name) {
        // The name as it was: buttons and shortcuts know it.
        voice.name = old.name.clone();
        *old = voice;
    } else if own.len() == MAX_OWN {
        return Err(format!("{MAX_OWN} voix au plus."));
    } else {
        own.push(voice);
    }
    Ok(())
}

/// Adds a shared voice, never in place of another one.
pub fn import(own: &mut Vec<Preset>, mut voice: Preset) -> Result<(), String> {
    if !voice.valid() {
        return Err("les réglages de cette voix sont hors limites".into());
    }
    if find(own, &voice.name) == Some(&voice) {
        return Ok(());
    }
    let base: String = voice.name.chars().take(MAX_NAME - 4).collect();
    let mut i = 2;
    while find(own, &voice.name).is_some() {
        voice.name = format!("{} {i}", base.trim_end()).into();
        i += 1;
    }
    save(own, voice)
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
            assert!(p.valid(), "{}", p.name);
            let names = p.params().map(|(n, _)| n);
            assert!(names.iter().eq(Kind::Voice.params().iter().map(|s| &s.0)));
        }
        assert_eq!(find(&[], " démon ").unwrap().name, "Démon");
    }

    #[test]
    fn own_voices_are_saved_replaced_and_imported_beside_the_others() {
        let voice = |name: &str, pitch: f32| Preset {
            name: name.to_string().into(),
            pitch,
            ..PRESETS[0].clone()
        };
        let mut own = vec![];
        save(&mut own, voice(" Ogre ", -5.0)).unwrap();
        save(&mut own, voice("ogre", -6.0)).unwrap();
        assert_eq!(own, [voice("Ogre", -6.0)]);
        assert!(save(&mut own, voice("robot", 1.0)).is_err());
        assert!(save(&mut own, voice("  ", 1.0)).is_err());

        import(&mut own, voice("Ogre", -6.0)).unwrap();
        assert_eq!(own.len(), 1, "already there");
        import(&mut own, voice("Ogre", 3.0)).unwrap();
        import(&mut own, voice("Robot", 3.0)).unwrap();
        let names: Vec<_> = own.iter().map(|v| &*v.name).collect();
        assert_eq!(names, ["Ogre", "Ogre 2", "Robot 2"]);
        for bad in [99.0, f32::NAN] {
            assert!(import(&mut own, voice("Faux", bad)).is_err());
        }
        assert_eq!(own[0].pitch, -6.0);
    }
}
