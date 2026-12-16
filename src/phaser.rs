//! The phaser, from the 2026-12-16 ear test (NAPKIN "PHASER · signature", sketch-1797427383):
//! round 1 starred SYNCED, ENVELOPE, CROSS; round 2 SYNC 2 BARS and ENV SMOOTH; round 3, on the
//! phaser's sound itself, DRIFT, DUAL and CLEAN.
//!
//! The engine is round 3's CLEAN core, the same maths as the Python render:
//! - a chain of first-order allpass stages in trapezoidal (TPT) form, the bilinear allpass;
//! - the feedback from the last stage solved in the same sample (zero-delay), so the peaks
//!   between the notches stay in tune all the way up; no filter and no saturation in the loop;
//! - each stage sits at its own fixed ratio of the sweep (SPREAD, like real parts), and wanders
//!   on its own a little (DRIFT, a slow smooth random value per stage);
//! - DUAL: a second chain of the same size, 2.3× higher, the two averaged (round 3's DUAL).
//! Motion is FREE (a cosine LFO), SYNC (a cosine locked to the host's bars; 2 bars by default)
//! or HITS (an envelope follower, 6 ms up and Glide down: the notches glide up on the hits).
//! CROSS moves the right side's sweep away from the left's, up to opposite.
//! Everything is linear, so silence in, silence out.

use crate::dsp::{coef, Rng};
use std::f32::consts::{PI, TAU};

/// Most stages per chain.
pub const MAX_STAGES: usize = 12;
/// Most feedback.
pub const MAX_FEEDBACK: f32 = 0.9;
/// The sweep's range at Depth 100 %: six octaves (round 3's 150..3500 Hz is Depth 76 %).
const SPAN: f32 = 64.;
/// Each stage's place in the sweep (round 3's SPREAD, four more for 12 stages).
pub const SPREAD: [f32; MAX_STAGES] = [0.62, 1.30, 0.85, 1.55, 0.72, 1.12, 0.93, 1.40, 0.78, 1.22, 0.68, 1.48];
/// DUAL: the second chain sits this much higher.
pub const DUAL_RATIO: f32 = 2.3;
/// Drift 100 %: each stage wanders up to ±24 % (round 3's DRIFT star, ±12 %, is Drift 50 %).
const DRIFT_MAX: f32 = 0.24;
/// The stages' tunings are worked out every this many samples (the sweep is slow).
const COEF_EVERY: u32 = 4;
/// HITS attack, seconds.
const ATTACK: f32 = 0.006;
/// Level trim so the presets sit about as loud as dry (measured on the ear-test clip).
const TRIM: f32 = 1.0;
/// Dual's phased power next to one chain's (measured on the ear-test clip).
const DUAL_POWER: f32 = 0.45;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    Free,
    Sync,
    Hits,
}

/// What the engine runs, in plain units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    pub motion: Motion,
    /// FREE rate, Hz.
    pub rate: f32,
    /// SYNC: one sweep (up and back) per this many beats.
    pub beats: f32,
    /// 0..1: how far the sweep goes.
    pub depth: f32,
    /// The middle of the sweep, Hz.
    pub centre: f32,
    /// 0..MAX_FEEDBACK.
    pub feedback: f32,
    /// Stages per chain: 4, 8 or 12.
    pub stages: usize,
    pub dual: bool,
    /// 0..1.
    pub drift: f32,
    /// 0..1: the right side's sweep from the same as the left to opposite.
    pub cross: f32,
    /// HITS: input level (linear) that pushes the sweep all the way.
    pub sens: f32,
    /// HITS: how slowly the notches glide back down, seconds.
    pub glide: f32,
    /// 0..1. 0.5: dry + phased equally (the classic phaser); 1: only the phased sound.
    pub mix: f32,
    /// Output gain, linear.
    pub output: f32,
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            motion: Motion::Sync,
            rate: 0.2,
            beats: 8.,
            depth: 0.76,
            centre: 725.,
            feedback: 0.6,
            stages: 8,
            dual: false,
            drift: 0.5,
            cross: 1.,
            sens: 0.25,
            glide: 0.4,
            mix: 0.5,
            output: 1.,
        }
    }
}

/// The host's tempo and, when it plays, where it is (beats from the song start, at this sample).
#[derive(Clone, Copy, Debug)]
pub struct Transport {
    pub tempo: f32,
    pub beat: Option<f64>,
}

impl Default for Transport {
    fn default() -> Self {
        Self { tempo: 120., beat: None }
    }
}

/// What the window draws: each side's stage frequencies now (Hz; the first `stages` are chain 1,
/// the next `stages` chain 2 when dual), the sweep's middle per side and the hits envelope (0..1).
#[derive(Clone, Copy, Debug)]
pub struct Now {
    pub fc: [[f32; 2 * MAX_STAGES]; 2],
    pub base: [f32; 2],
    pub env: f32,
}

impl Default for Now {
    fn default() -> Self {
        Self { fc: [[725.; 2 * MAX_STAGES]; 2], base: [725.; 2], env: 0. }
    }
}

/// Sweep position (0..1, 1 = highest) → the sweep's frequency, Hz.
pub fn sweep_hz(u: f32, depth: f32, centre: f32) -> f32 {
    centre * SPAN.powf(depth * (u - 0.5))
}

/// The phaser's response at `f` Hz as the engine mixes it (dry `a` + phased `b`), for chains of
/// `n` stages at `fc` (two chains when `dual`), relative to the response at 0 Hz. `sr` gives the
/// trapezoidal stages' warping. Used by the window.
#[allow(clippy::too_many_arguments)]
pub fn response(f: f32, fc: &[f32], n: usize, dual: bool, g: f32, a: f32, b: f32, sr: f32) -> f32 {
    let tf = (PI * f.min(sr * 0.49) / sr).tan();
    let chain = |list: &[f32]| {
        let ph: f32 = list.iter().map(|&c| -2. * (tf / (PI * c.min(sr * 0.45) / sr).tan()).atan()).sum();
        let (hr, hi) = (ph.cos(), ph.sin());
        let (dr, di) = (1. - g * hr, -g * hi);
        let den = dr * dr + di * di;
        ((hr * dr + hi * di) / den, (hi * dr - hr * di) / den)
    };
    let (wr, wi) = if dual {
        let (ar, ai) = chain(&fc[..n]);
        let (br, bi) = chain(&fc[n..2 * n]);
        ((ar + br) / 2., (ai + bi) / 2.)
    } else {
        chain(&fc[..n])
    };
    let (r, i) = (a + b * wr, b * wi);
    let dc = (a + b / (1. - g)).abs().max(1e-6);
    (r * r + i * i).sqrt() / dc
}

/// A slow smooth random value in −1..1 (value noise with smoothstep), as the Python render's.
#[derive(Clone)]
struct Wander {
    a: f32,
    b: f32,
    ph: f32,
    rate: f32,
    rng: Rng,
}

impl Wander {
    fn new(rate: f32, seed: u32) -> Self {
        let mut rng = Rng::new(seed);
        let a = rng.uniform();
        let b = rng.uniform();
        let ph = rng.uniform();
        Self { a, b, ph, rate, rng }
    }
    /// Moves on by `dt` seconds.
    fn next(&mut self, dt: f32) -> f32 {
        self.ph += self.rate * dt;
        while self.ph >= 1. {
            self.ph -= 1.;
            self.a = self.b;
            self.b = self.rng.uniform();
        }
        let s = self.ph * self.ph * (3. - 2. * self.ph);
        2. * (self.a + (self.b - self.a) * s) - 1.
    }
}

/// One chain of TPT allpass stages with zero-delay feedback.
#[derive(Clone)]
struct Chain {
    s: [f32; MAX_STAGES],
    g: [f32; MAX_STAGES],
}

impl Chain {
    fn new() -> Self {
        Self { s: [0.; MAX_STAGES], g: [0.5; MAX_STAGES] }
    }
    fn reset(&mut self) {
        self.s = [0.; MAX_STAGES];
    }
    #[inline]
    fn run(&mut self, x: f32, n: usize, fb: f32) -> f32 {
        // The chain is linear in its input: y = A·u + B. Solve u = x + fb·y in this sample.
        let (mut a, mut b) = (1f32, 0f32);
        for k in 0..n {
            let ak = 2. * self.g[k] - 1.;
            a *= ak;
            b = ak * b + 2. * (1. - self.g[k]) * self.s[k];
        }
        let u = (x + fb * b) / (1. - fb * a);
        let mut v = u;
        for k in 0..n {
            let w = self.g[k] * (v - self.s[k]);
            let lp = w + self.s[k];
            self.s[k] = lp + w;
            v = 2. * lp - v;
        }
        if !v.is_finite() {
            self.reset();
            return 0.;
        }
        v
    }
}

struct Side {
    chains: [Chain; 2],
    wander: [Wander; 2 * MAX_STAGES],
    drift: [f32; 2 * MAX_STAGES],
}

impl Side {
    fn new(seed: u32) -> Self {
        Self {
            chains: [Chain::new(), Chain::new()],
            wander: std::array::from_fn(|k| Wander::new(0.35 + 0.11 * (k % MAX_STAGES) as f32, seed.wrapping_mul(31).wrapping_add(k as u32 * 7919 + 1))),
            drift: [0.; 2 * MAX_STAGES],
        }
    }
}

pub struct Engine {
    sr: f32,
    sides: [Side; 2],
    /// FREE / SYNC phase in cycles.
    phase: f64,
    env: f32,
    att: f32,
    tick: u32,
    pub now: Now,
}

impl Engine {
    pub fn new(sr: f32) -> Self {
        Self { sr, sides: [Side::new(0x0a11_0001), Side::new(0x0b22_0002)], phase: 0., env: 0., att: coef(sr, ATTACK), tick: 0, now: Now::default() }
    }

    pub fn reset(&mut self) {
        for s in &mut self.sides {
            for c in &mut s.chains {
                c.reset();
            }
        }
        self.env = 0.;
    }

    /// Works out the stage tunings for where the sweep is now (before the first sample).
    pub fn settle(&mut self, c: &Controls) {
        self.tick = 0;
        let u = self.positions([0., 0.], c, &Transport::default(), false);
        self.tune(u, c);
    }

    /// Sweep positions 0..1 per side. `advance`: move the LFO / envelope on by one sample.
    fn positions(&mut self, x: [f32; 2], c: &Controls, t: &Transport, advance: bool) -> [f32; 2] {
        let cosu = |p: f64| 0.5 - 0.5 * (TAU * p.rem_euclid(1.) as f32).cos();
        match c.motion {
            Motion::Free => {
                if advance {
                    self.phase = (self.phase + c.rate as f64 / self.sr as f64).rem_euclid(1.);
                }
                [cosu(self.phase), cosu(self.phase + c.cross as f64 * 0.5)]
            }
            Motion::Sync => {
                let beats = c.beats.max(0.1) as f64;
                if advance {
                    self.phase = match t.beat {
                        Some(b) => (b / beats).rem_euclid(1.),
                        None => (self.phase + t.tempo.max(20.) as f64 / 60. / beats / self.sr as f64).rem_euclid(1.),
                    };
                }
                [cosu(self.phase), cosu(self.phase + c.cross as f64 * 0.5)]
            }
            Motion::Hits => {
                if advance {
                    let level = x[0].abs().max(x[1].abs());
                    let k = if level > self.env { self.att } else { coef(self.sr, c.glide) };
                    self.env += (level - self.env) * k;
                }
                let e = (self.env / c.sens.max(1e-4)).min(1.).powf(0.7);
                // Cross 0: the right a touch off the left (as ENV SMOOTH); 100 %: the mirror.
                let r = e * 0.9 + 0.05;
                [e, r + (1. - e - r) * c.cross]
            }
        }
    }

    fn tune(&mut self, u: [f32; 2], c: &Controls) {
        let n = c.stages.clamp(1, MAX_STAGES);
        let dt = COEF_EVERY as f32 / self.sr;
        let amp = DRIFT_MAX * c.drift.clamp(0., 1.);
        let top = self.sr * 0.45;
        for (side, &us) in u.iter().enumerate() {
            let base = sweep_hz(us, c.depth, c.centre);
            self.now.base[side] = base;
            let s = &mut self.sides[side];
            for k in 0..2 * MAX_STAGES {
                s.drift[k] = s.wander[k].next(dt);
            }
            for ch in 0..if c.dual { 2 } else { 1 } {
                let mult = if ch == 1 { DUAL_RATIO } else { 1. };
                for k in 0..n {
                    let f = (base * mult * SPREAD[k] * (1. + amp * s.drift[ch * MAX_STAGES + k])).clamp(10., top);
                    let g = (PI * f / self.sr).tan();
                    s.chains[ch].g[k] = g / (1. + g);
                    self.now.fc[side][ch * n + k] = f;
                }
            }
        }
    }

    /// One frame. `channels` is 1 or 2.
    pub fn process(&mut self, x: [f32; 2], channels: usize, c: &Controls, t: &Transport) -> [f32; 2] {
        let input = if channels == 1 { [x[0], x[0]] } else { x };
        let u = self.positions(input, c, t, true);
        if self.tick == 0 {
            self.tune(u, c);
        }
        self.tick = (self.tick + 1) % COEF_EVERY;
        let n = c.stages.clamp(1, MAX_STAGES);
        let g = c.feedback.clamp(0., MAX_FEEDBACK);
        // Mix: 0..0.5 brings the phased sound in, 0.5..1 takes the dry out; equal at 50 %, as in
        // the ear test. Trimmed by the mix's power on a broad sound (the phased part's power
        // grows as 1 / (1 − g²) with feedback) so it stays about as loud as dry.
        let a = (2. * (1. - c.mix)).min(1.);
        let b = (2. * c.mix).min(1.);
        // Dual averages two chains that are not in step, so the phased part carries less power.
        let wet_power = if c.dual { DUAL_POWER } else { 1. } / (1. - g * g);
        let trim = TRIM / (a * a + b * b * wet_power).sqrt().max(0.3);
        let mut y = [0f32; 2];
        for (k, out) in y.iter_mut().enumerate().take(channels.min(2)) {
            let s = &mut self.sides[k];
            let w1 = s.chains[0].run(input[k], n, g);
            let wet = if c.dual { 0.5 * (w1 + s.chains[1].run(input[k], n, g)) } else { w1 };
            *out = (a * input[k] + b * wet) * trim * c.output;
        }
        if channels == 1 {
            y[1] = y[0];
        }
        self.now.env = (self.env / c.sens.max(1e-4)).min(1.);
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(c: &Controls, input: impl Fn(f32) -> f32, secs: f32) -> Vec<[f32; 2]> {
        let sr = 48_000.;
        let mut e = Engine::new(sr);
        e.settle(c);
        let t = Transport::default();
        (0..(secs * sr) as usize)
            .map(|i| {
                let v = input(i as f32 / sr);
                e.process([v, v], 2, c, &t)
            })
            .collect()
    }

    fn noise(t: f32) -> f32 {
        let x = (t * 48_000.) as u32;
        let h = x.wrapping_mul(2_654_435_761).rotate_left(13).wrapping_mul(2_246_822_519);
        (h >> 8) as f32 / (1u32 << 24) as f32 * 2. - 1.
    }

    fn rms(y: &[[f32; 2]]) -> f32 {
        (y.iter().map(|f| f[0] * f[0] + f[1] * f[1]).sum::<f32>() / (2 * y.len()) as f32).sqrt()
    }

    #[test]
    fn silence_in_silence_out() {
        for dual in [false, true] {
            for stages in [4, 8, 12] {
                let c = Controls { feedback: MAX_FEEDBACK, drift: 1., stages, dual, ..Default::default() };
                assert!(run(&c, |_| 0., 1.).iter().all(|f| f[0] == 0. && f[1] == 0.));
            }
        }
    }

    #[test]
    fn about_as_loud_as_dry_at_any_setting() {
        let lp = std::cell::Cell::new(0f32);
        let a = (-TAU * 2_000. / 48_000.).exp();
        let colored = |t: f32| {
            let v = (1. - a) * noise(t) + a * lp.get();
            lp.set(v);
            v
        };
        let probe: Vec<f32> = (0..48_000).map(|i| colored(i as f32 / 48_000.)).collect();
        let dry = 0.25 * (probe.iter().map(|v| v * v).sum::<f32>() / probe.len() as f32).sqrt();
        for g in [0., 0.6, 0.9] {
            for (stages, dual) in [(4, false), (8, false), (12, false), (4, true), (8, true)] {
                for motion in [Motion::Free, Motion::Sync, Motion::Hits] {
                    let c = Controls { feedback: g, stages, dual, motion, ..Default::default() };
                    lp.set(0.);
                    let y = run(&c, |t| 0.25 * colored(t), 3.);
                    let db = 20. * (rms(&y[48_000..]) / dry).log10();
                    assert!(db.abs() < 6., "fb {g} {stages} dual {dual} {motion:?}: {db:.1} dB");
                }
            }
        }
    }

    #[test]
    fn loud_input_at_full_feedback_stays_bounded() {
        let c = Controls { feedback: MAX_FEEDBACK, stages: 12, ..Default::default() };
        let y = run(&c, |t| (TAU * 110. * t).sin(), 2.);
        assert!(y.iter().all(|f| f[0].is_finite() && f[0].abs() < 8.));
    }

    #[test]
    fn notches_cut_deep_without_feedback() {
        // Depth 0 and no drift: the stages stand still. A sine at the response's deepest point
        // should nearly vanish next to one well away from it.
        let c = Controls { depth: 0., drift: 0., feedback: 0., stages: 4, ..Default::default() };
        let mut e = Engine::new(48_000.);
        e.settle(&c);
        let fc = e.now.fc[0];
        let r = |f: f32| response(f, &fc, 4, false, 0., 1., 1., 48_000.);
        let notch = (0..4000).map(|i| 50. * 400f32.powf(i as f32 / 4000.)).min_by(|&x, &y| r(x).partial_cmp(&r(y)).unwrap()).unwrap();
        let y = run(&c, |t| 0.1 * (TAU * notch * t).sin(), 1.);
        let y_off = run(&c, |t| 0.1 * (TAU * 60. * t).sin(), 1.);
        let db = 20. * (rms(&y[24_000..]) / rms(&y_off[24_000..])).log10();
        assert!(db < -25., "notch at {notch:.0} Hz only {db:.1} dB");
    }

    #[test]
    fn cross_full_moves_the_sides_opposite() {
        let mut e = Engine::new(48_000.);
        let c = Controls { motion: Motion::Free, rate: 1., cross: 1., ..Default::default() };
        let t = Transport::default();
        let mut diff = 0f32;
        for _ in 0..48_000 {
            e.process([0., 0.], 2, &c, &t);
            diff = diff.max((e.now.base[0].ln() - e.now.base[1].ln()).abs());
        }
        assert!(diff > 2., "{diff}");
    }

    #[test]
    fn sync_follows_the_host_bars() {
        let mut e = Engine::new(48_000.);
        let c = Controls { motion: Motion::Sync, beats: 8., cross: 0., ..Default::default() };
        // At the start of the 2 bars the sweep is lowest, a bar later highest.
        e.process([0., 0.], 2, &c, &Transport { tempo: 120., beat: Some(16.) });
        e.settle(&c);
        let start = e.now.base[0];
        e.process([0., 0.], 2, &c, &Transport { tempo: 120., beat: Some(20.) });
        e.settle(&c);
        let half = e.now.base[0];
        assert!(half > start * 10., "{start} {half}");
    }

    #[test]
    fn hits_push_the_sweep_up() {
        let c = Controls { motion: Motion::Hits, ..Default::default() };
        let mut e = Engine::new(48_000.);
        e.settle(&c);
        let t = Transport::default();
        for _ in 0..4800 {
            e.process([0., 0.], 2, &c, &t);
        }
        let quiet = e.now.base[0];
        for i in 0..2400 {
            let v = 0.8 * (TAU * 200. * i as f32 / 48_000.).sin();
            e.process([v, v], 2, &c, &t);
        }
        assert!(e.now.base[0] > quiet * 5., "{quiet} {}", e.now.base[0]);
    }
}
