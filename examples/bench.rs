//! Engine speed and a fingerprint of its output, for speed-up passes that must keep the sound:
//!   cargo run --release --example bench
//! Runs every factory preset plus a worst case (12 stages, Dual, everything on, Hits) on 10 s of
//! drums-like noise at 48 kHz, playing at 120 BPM. Prints ns per stereo sample, % of one core
//! at 48 kHz, and a hash of the output bits: the hash must not change when only speed changes.
use phaser::phaser::{Controls, Engine, Motion, Transport};
use phaser::presets::{controls, FACTORY};
use std::time::Instant;

fn input(i: usize) -> [f32; 2] {
    let h = |x: u32| ((x.wrapping_mul(2_654_435_761).rotate_left(13).wrapping_mul(2_246_822_519)) >> 8) as f32 / (1u32 << 24) as f32 * 2. - 1.;
    let t = i as f32 / 48_000.;
    let beat = (t / 0.5).fract() * 0.5;
    let hit = (-beat * 18.).exp();
    let tone = 0.15 * (std::f32::consts::TAU * 110. * t).sin();
    [0.4 * hit * h(i as u32) + tone, 0.4 * hit * h(i as u32 ^ 0x5555) + tone]
}

fn run(c: &Controls, n: usize) -> (f64, u64) {
    let sr = 48_000.;
    let mut e = Engine::new(sr);
    e.settle(c);
    let x: Vec<[f32; 2]> = (0..n).map(input).collect();
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    let start = Instant::now();
    for (i, &v) in x.iter().enumerate() {
        let t = Transport { tempo: 120., beat: Some(i as f64 * 2. / sr as f64) };
        let y = e.process(v, 2, c, &t);
        hash = (hash ^ y[0].to_bits() as u64).wrapping_mul(0x100_0000_01b3);
        hash = (hash ^ y[1].to_bits() as u64).wrapping_mul(0x100_0000_01b3);
    }
    (start.elapsed().as_nanos() as f64 / n as f64, hash)
}

fn main() {
    let n = 480_000;
    let mut list: Vec<(String, Controls)> = FACTORY.iter().map(|q| (q.name.to_string(), controls(q))).collect();
    let worst = Controls { motion: Motion::Hits, stages: 12, dual: true, feedback: 0.9, drift: 1., space: 1., orbit: 1., iron: true, round: false, dark: true, ..Default::default() };
    list.push(("WORST 12 dual Hits".into(), worst));
    list.push(("WORST 12 dual Round".into(), Controls { round: true, motion: Motion::Sync, ..worst }));
    let mut total = 0.;
    for (name, c) in &list {
        // Fastest of 7 runs: the Mac's other work only ever adds time.
        let (mut ns, hash) = run(c, n);
        for _ in 0..6 {
            ns = ns.min(run(c, n).0);
        }
        total += ns;
        println!("{name:<22} {ns:7.1} ns  {:5.2} %  {hash:016x}", ns * 48_000. / 1e7);
    }
    println!("{:<22} {:7.1} ns", "mean", total / list.len() as f64);
    ridge_cost();
}

/// The window's cost: one Waves ridge (200 points, both sides) at 12 stages Dual, the old way
/// (every stage's warp per point) and the way the window does it now.
#[allow(dead_code)]
pub fn ridge_cost() {
    use phaser::phaser::{freq_warp, response_warped, stage_warp};
    use std::f32::consts::PI;
    let sr = 48_000.;
    let fc: Vec<f32> = (0..24).map(|k| 200. * 1.13f32.powi(k)).collect();
    let freqs: Vec<f32> = (0..200).map(|i| 40. * 450f32.powf(i as f32 / 199.)).collect();
    let reps = 2_000;
    let old = |f: f32| {
        let tf = (PI * f.min(sr * 0.49) / sr).tan();
        let ph: f32 = fc.iter().map(|&c| -2. * (tf / (PI * c.min(sr * 0.45) / sr).tan()).atan()).sum();
        ph.cos() + ph.sin()
    };
    let t = Instant::now();
    let mut acc = 0f32;
    for _ in 0..reps {
        for side in 0..2 {
            for &f in &freqs {
                acc += old(f + side as f32);
            }
        }
    }
    let t_old = t.elapsed().as_secs_f64() / reps as f64;
    let tfs: Vec<(f32, f32)> = freqs.iter().map(|&f| (f, freq_warp(f, sr))).collect();
    let t = Instant::now();
    for _ in 0..reps {
        for _side in 0..2 {
            let inv: Vec<f32> = fc.iter().map(|&c| stage_warp(c, sr)).collect();
            for &(f, tf) in &tfs {
                acc += response_warped(f, tf, &inv, 12, true, 0.6, 1., 1., true);
            }
        }
    }
    let t_new = t.elapsed().as_secs_f64() / reps as f64;
    println!("ridge (12 dual): old {:.1} µs, now {:.1} µs   ({acc:.0})", t_old * 1e6, t_new * 1e6);
}
