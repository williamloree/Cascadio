//! The effects. Pure computation on 48 kHz stereo frames.

use std::collections::VecDeque;
use std::f32::consts::TAU;

use nnnoiseless::DenoiseState;

use crate::model::{Kind, Node};
use crate::voice::Voice;

pub type Frame = [f32; 2];
const RATE: f32 = 48_000.0;

fn db(v: f32) -> f32 {
    10f32.powf(v / 20.0)
}

/// Share of the way covered in one sample to get there in about `ms`.
fn speed(ms: f32) -> f32 {
    1.0 - (-1.0 / (ms * 0.001 * RATE)).exp()
}

fn peak(f: &Frame) -> f32 {
    f[0].abs().max(f[1].abs())
}

pub struct Fx {
    kind: Kind,
    p: Vec<f32>,
    state: State,
}

enum State {
    /// Gain, balance: gains reached at the end of the last block.
    Gains(Frame),
    Eq(Vec<[f32; 2]>, Vec<Frame>, Vec<Frame>),
    /// Compressor: current reduction in dB. Gate: opening, samples left before closing.
    Dynamics(f32, f32),
    Limiter(Box<Limiter>),
    Denoise(Box<Denoise>),
    Delay(Vec<Frame>, usize),
    Reverb(Box<Reverb>),
    Voice(Voice),
    None,
}

impl Fx {
    pub fn new(node: &Node) -> Self {
        let state = match node.kind {
            Kind::Eq => State::Eq(vec![[0.0; 2]; 10], vec![[0.0; 2]; 10], vec![[0.0; 2]; 10]),
            Kind::Compressor | Kind::Gate => State::Dynamics(0.0, 0.0),
            Kind::Limiter => State::Limiter(Box::default()),
            Kind::Denoise => State::Denoise(Box::new(Denoise::new())),
            Kind::Delay => State::Delay(vec![[0.0; 2]; RATE as usize + 1], 0),
            Kind::Reverb => State::Reverb(Box::new(Reverb::new())),
            Kind::Voice => State::Voice(Voice::new()),
            Kind::Gain | Kind::Balance => State::Gains([0.0; 2]),
            _ => State::None,
        };
        let mut fx = Self {
            kind: node.kind,
            p: vec![],
            state,
        };
        fx.set(node);
        if let State::Gains(g) = &mut fx.state {
            *g = gains(fx.kind, &fx.p);
        }
        fx
    }

    pub fn set(&mut self, node: &Node) {
        self.p = self.kind.params().iter().map(|p| node.param(p.0)).collect();
        if let State::Eq(coefs, ..) = &mut self.state {
            for (i, c) in coefs.iter_mut().enumerate() {
                // Peak filter, one octave wide: https://www.w3.org/TR/audio-eq-cookbook/
                let w = TAU * (31.25 * 2f32.powi(i as i32)) / RATE;
                let a = 10f32.powf(self.p[i] / 40.0);
                let alpha = w.sin() * (2f32.ln() / 2.0 * w / w.sin()).sinh();
                *c = [alpha * a, alpha / a];
            }
        }
    }

    pub fn run(&mut self, buf: &mut [Frame]) {
        let p = &self.p;
        match &mut self.state {
            State::Gains(now) => {
                let to = gains(self.kind, p);
                let n = buf.len().max(1) as f32;
                let step = [0, 1].map(|c| (to[c] - now[c]) / n);
                for f in buf {
                    for c in 0..2 {
                        now[c] += step[c];
                        f[c] *= now[c];
                    }
                }
                *now = to;
            }
            State::Eq(coefs, z1, z2) => {
                for (i, [aa, ad]) in coefs.iter().enumerate().filter(|(i, _)| p[*i] != 0.0) {
                    let cos = (TAU * (31.25 * 2f32.powi(i as i32)) / RATE).cos();
                    let a0 = 1.0 + ad;
                    let (b0, b1, b2) = ((1.0 + aa) / a0, -2.0 * cos / a0, (1.0 - aa) / a0);
                    let (a1, a2) = (b1, (1.0 - ad) / a0);
                    for f in buf.iter_mut() {
                        for c in 0..2 {
                            let y = b0 * f[c] + z1[i][c];
                            z1[i][c] = b1 * f[c] - a1 * y + z2[i][c];
                            z2[i][c] = b2 * f[c] - a2 * y;
                            f[c] = y;
                        }
                    }
                }
            }
            State::Dynamics(level, hold) if self.kind == Kind::Compressor => {
                let (attack, release, makeup) = (speed(p[2]), speed(p[3]), p[4]);
                for f in buf {
                    let over = (20.0 * peak(f).max(1e-6).log10() - p[0]).max(0.0);
                    let wanted = over * (1.0 - 1.0 / p[1]);
                    *level += (wanted - *level) * if wanted > *level { attack } else { release };
                    let g = db(makeup - *level);
                    f.iter_mut().for_each(|s| *s *= g);
                }
                *hold = 0.0;
            }
            State::Dynamics(open, hold) => {
                let (limit, attack, release) = (db(p[0]), speed(1.0), speed(p[2]));
                for f in buf {
                    if peak(f) > limit {
                        *hold = p[1] * 0.001 * RATE + 1.0;
                    }
                    *hold = (*hold - 1.0).max(0.0);
                    *open += if *hold > 0.0 {
                        (1.0 - *open) * attack
                    } else {
                        -*open * release
                    };
                    f.iter_mut().for_each(|s| *s *= *open);
                }
            }
            State::Limiter(l) => l.run(buf, db(p[0]), speed(p[1])),
            State::Denoise(d) => buf.iter_mut().for_each(|f| *f = d.next(*f)),
            State::Delay(line, at) => {
                let back = (p[0] * 0.001 * RATE) as usize;
                let (feedback, mix) = (p[1] / 100.0, p[2] / 100.0);
                let len = line.len();
                for f in buf {
                    let old = line[(*at + len - back) % len];
                    for c in 0..2 {
                        line[*at][c] = f[c] + old[c] * feedback;
                        f[c] += (old[c] - f[c]) * mix;
                    }
                    *at = (*at + 1) % len;
                }
            }
            State::Reverb(r) => r.run(buf, p[0] / 100.0, p[1] / 100.0, p[2] / 100.0),
            State::Voice(v) => v.run(buf, p),
            State::None if self.kind == Kind::Saturator => {
                let (drive, mix) = (db(p[0]), p[1] / 100.0);
                for s in buf.iter_mut().flatten() {
                    // Small sounds keep their level, loud ones are rounded.
                    *s += ((*s * drive).tanh() / drive.tanh().max(0.5) - *s) * mix;
                }
            }
            State::None => {}
        }
    }
}

fn gains(kind: Kind, p: &[f32]) -> Frame {
    if kind == Kind::Gain {
        // The bottom of the slider is a real silence.
        return [if p[0] <= -60.0 { 0.0 } else { db(p[0]) }; 2];
    }
    let pan = p[0] / 100.0;
    [
        db(p[1]) * (1.0 - pan.max(0.0)),
        db(p[2]) * (1.0 + pan.min(0.0)),
    ]
}

/// Looks 2 ms ahead, so that a peak is already turned down when it comes out.
const AHEAD: usize = 96;
struct Limiter {
    line: [Frame; AHEAD],
    wanted: [f32; AHEAD],
    smooth: [f32; AHEAD],
    at: usize,
    gain: f32,
}

impl Default for Limiter {
    fn default() -> Self {
        Self {
            line: [[0.0; 2]; AHEAD],
            wanted: [1.0; AHEAD],
            smooth: [1.0; AHEAD],
            at: 0,
            gain: 1.0,
        }
    }
}

impl Limiter {
    fn run(&mut self, buf: &mut [Frame], ceiling: f32, release: f32) {
        for f in buf {
            self.wanted[self.at] = (ceiling / peak(f).max(1e-9)).min(1.0);
            let low = self.wanted.iter().copied().fold(1.0, f32::min);
            self.gain = low.min(self.gain + (low - self.gain) * release);
            self.smooth[self.at] = self.gain;
            let g = self.smooth.iter().sum::<f32>() / AHEAD as f32;
            self.line[self.at] = *f;
            self.at = (self.at + 1) % AHEAD;
            // The oldest frame: every gain in the average has seen it.
            *f = self.line[self.at].map(|s| s * g);
        }
    }
}

struct Denoise {
    states: [Box<DenoiseState<'static>>; 2],
    input: Vec<Frame>,
    output: VecDeque<Frame>,
}

impl Denoise {
    fn new() -> Self {
        Self {
            states: [DenoiseState::new(), DenoiseState::new()],
            input: Vec::with_capacity(DenoiseState::FRAME_SIZE),
            output: std::iter::repeat_n([0.0; 2], DenoiseState::FRAME_SIZE).collect(),
        }
    }

    fn next(&mut self, f: Frame) -> Frame {
        self.input.push(f);
        if self.input.len() == DenoiseState::FRAME_SIZE {
            let mut out = [[0f32; DenoiseState::FRAME_SIZE]; 2];
            for c in 0..2 {
                // RNNoise works on the scale of 16-bit samples.
                let input: Vec<f32> = self.input.iter().map(|f| f[c] * 32768.0).collect();
                self.states[c].process_frame(&mut out[c], &input);
            }
            let [l, r] = out;
            self.output
                .extend(l.iter().zip(&r).map(|(l, r)| [l / 32768.0, r / 32768.0]));
            self.input.clear();
        }
        self.output.pop_front().unwrap_or_default()
    }
}

/// Freeverb (public domain, Jezar at Dreampoint), delays scaled to 48 kHz.
struct Reverb {
    combs: Vec<[(Vec<f32>, usize, f32); 2]>,
    passes: Vec<[(Vec<f32>, usize); 2]>,
}

impl Reverb {
    fn new() -> Self {
        let line = |n: usize| vec![0.0; n * 48_000 / 44_100];
        Self {
            combs: [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617]
                .map(|n| [(line(n), 0, 0.0), (line(n + 23), 0, 0.0)])
                .into(),
            passes: [556, 441, 341, 225]
                .map(|n| [(line(n), 0), (line(n + 23), 0)])
                .into(),
        }
    }

    fn run(&mut self, buf: &mut [Frame], size: f32, damping: f32, mix: f32) {
        let (feedback, damp) = (0.7 + 0.28 * size, damping * 0.4);
        for f in buf {
            let input = (f[0] + f[1]) * 0.015;
            for c in 0..2 {
                let mut wet = 0.0;
                for comb in &mut self.combs {
                    let (line, at, low) = &mut comb[c];
                    let y = line[*at];
                    *low = y * (1.0 - damp) + *low * damp;
                    line[*at] = input + *low * feedback;
                    *at = (*at + 1) % line.len();
                    wet += y;
                }
                for pass in &mut self.passes {
                    let (line, at) = &mut pass[c];
                    let y = line[*at];
                    line[*at] = wet + y * 0.5;
                    *at = (*at + 1) % line.len();
                    wet = y - wet;
                }
                f[c] += (wet * 3.0 - f[c]) * mix;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tests::node;

    fn sine(hz: f32, level: f32) -> Vec<Frame> {
        (0..48_000)
            .map(|i| [(TAU * hz * i as f32 / RATE).sin() * level; 2])
            .collect()
    }

    /// Loudest value per channel over the last half second.
    fn after(kind: Kind, params: &[(&str, f32)], mut buf: Vec<Frame>) -> Frame {
        let mut n = node("fx", kind);
        n.params = params.iter().map(|(k, v)| (k.to_string(), *v)).collect();
        let mut fx = Fx::new(&n);
        buf.chunks_mut(441).for_each(|b| fx.run(b));
        let tail = &buf[24_000..];
        [0, 1].map(|c| tail.iter().map(|f| f[c].abs()).fold(0.0, f32::max))
    }

    fn near(a: f32, b: f32) {
        assert!((a - b).abs() < 0.03 * b.max(0.01), "{a} is not {b}");
    }

    #[test]
    fn gain_and_position() {
        near(
            after(Kind::Gain, &[("level", 6.0)], sine(440.0, 0.1))[0],
            0.1995,
        );
        assert_eq!(
            after(Kind::Gain, &[("level", -60.0)], sine(440.0, 0.1)),
            [0.0; 2]
        );
        let [l, r] = after(Kind::Balance, &[("position", 50.0)], sine(440.0, 0.1));
        near(l, 0.05);
        near(r, 0.1);
        let [l, r] = after(Kind::Balance, &[("position", -100.0)], sine(440.0, 0.1));
        assert!(l > 0.09 && r == 0.0);
    }

    #[test]
    fn the_equalizer_only_moves_its_band() {
        near(
            after(Kind::Eq, &[("1000", 12.0)], sine(1000.0, 0.1))[0],
            0.398,
        );
        near(after(Kind::Eq, &[("1000", 12.0)], sine(60.0, 0.1))[0], 0.1);
        near(
            after(Kind::Eq, &[("1000", -12.0)], sine(1000.0, 0.1))[0],
            0.0251,
        );
        near(after(Kind::Eq, &[], sine(1000.0, 0.1))[0], 0.1);
    }

    #[test]
    fn dynamics() {
        // 0 dB in, threshold -20, ratio 4: 15 dB of reduction.
        let c = &[
            ("threshold", -20.0),
            ("ratio", 4.0),
            ("attack", 0.1),
            ("release", 1000.0),
        ];
        near(after(Kind::Compressor, c, sine(1000.0, 1.0))[0], db(-15.0));
        near(after(Kind::Compressor, c, sine(1000.0, 0.05))[0], 0.05);
        assert!(after(Kind::Gate, &[("threshold", -40.0)], sine(440.0, 0.005))[0] < 1e-4);
        near(
            after(Kind::Gate, &[("threshold", -40.0)], sine(440.0, 0.1))[0],
            0.1,
        );
    }

    #[test]
    fn nothing_goes_over_the_limiter() {
        let mut buf = sine(97.0, 0.2);
        // Sudden peaks, the hard case.
        (0..48_000).step_by(1777).for_each(|i| buf[i] = [3.0, -5.0]);
        let mut n = node("fx", Kind::Limiter);
        n.params = [("ceiling".to_string(), -6.0)].into();
        Fx::new(&n).run(&mut buf);
        let top = buf.iter().map(peak).fold(0.0, f32::max);
        assert!(top <= db(-6.0) + 1e-4 && top > 0.45, "{top}");
    }

    #[test]
    fn every_effect_at_its_limits_stays_finite() {
        use Kind::*;
        for kind in [
            Gain, Balance, Eq, Compressor, Limiter, Gate, Denoise, Saturator, Delay, Reverb, Voice,
        ] {
            for side in [1, 2, 3] {
                let params: Vec<_> = kind
                    .params()
                    .iter()
                    .map(|p| (p.0, [p.1, p.2, p.3][side - 1]))
                    .collect();
                let [l, r] = after(kind, &params, sine(440.0, 1.0));
                assert!(
                    l.is_finite() && r.is_finite() && l < 40.0,
                    "{kind:?} {side}: {l} {r}"
                );
            }
        }
    }

    #[test]
    fn delay_and_reverb_ring_after_the_sound() {
        for (kind, params) in [
            (Kind::Delay, vec![("time", 700.0), ("mix", 50.0)]),
            (Kind::Reverb, vec![("mix", 50.0)]),
        ] {
            let mut buf = vec![[0.0; 2]; 48_000];
            buf[0] = [1.0; 2];
            assert!(after(kind, &params, buf)[0] > 0.0005, "{kind:?}");
        }
    }

    #[test]
    fn noise_is_turned_down() {
        let mut seed = 1u32;
        let mut buf = Vec::new();
        for _ in 0..10 * 48_000 {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            buf.push([(seed >> 8) as f32 / (1 << 24) as f32 * 0.1 - 0.05; 2]);
        }
        let power = |b: &[Frame]| b.iter().map(|f| f[0] * f[0]).sum::<f32>() / b.len() as f32;
        let before = power(&buf);
        Fx::new(&node("fx", Kind::Denoise)).run(&mut buf);
        let per_second: Vec<_> = buf
            .chunks(48_000)
            .map(|b| 10.0 * (power(b) / before).log10())
            .collect();
        println!("{per_second:?} dB");
        assert!(per_second[9] < -10.0, "{per_second:?}");
    }
}
