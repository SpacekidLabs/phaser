//! Output peaks on a loud loop, for the Random +4.8 dBFS report (phaser#3):
//!   cargo run --release --example peak -- loop.wav
use phaser::phaser::{Controls, Engine, Motion, Transport};
use phaser::presets::{controls, FACTORY};

fn read(path: &str) -> Vec<[f32; 2]> {
    let b = std::fs::read(path).expect("read");
    let ch = u16::from_le_bytes(b[22..24].try_into().unwrap()) as usize;
    let bits = u16::from_le_bytes(b[34..36].try_into().unwrap());
    let fmt = u16::from_le_bytes(b[20..22].try_into().unwrap());
    let mut i = 12;
    while &b[i..i + 4] != b"data" {
        i += 8 + u32::from_le_bytes(b[i + 4..i + 8].try_into().unwrap()) as usize;
    }
    let n = u32::from_le_bytes(b[i + 4..i + 8].try_into().unwrap()) as usize;
    let d = &b[i + 8..(i + 8 + n).min(b.len())];
    let s: Vec<f32> = match (fmt, bits) {
        (3, 32) => d.chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect(),
        (_, 24) => d.chunks_exact(3).map(|c| (((c[2] as i8 as i32) << 16) | ((c[1] as i32) << 8) | c[0] as i32) as f32 / 8_388_608.).collect(),
        (_, 16) => d.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.).collect(),
        _ => panic!("{fmt} {bits}"),
    };
    s.chunks_exact(ch).map(|f| [f[0], f[ch - 1]]).collect()
}

fn peak(x: &[[f32; 2]], first: Option<&Controls>, c: &Controls) -> f32 {
    let mut e = Engine::new(48_000.);
    e.settle(first.unwrap_or(c));
    let mut p = 0f32;
    for (i, &v) in x.iter().enumerate() {
        let cc = match first { Some(f) if i < 96_000 => f, _ => c };
        let t = Transport { tempo: 91., beat: Some(i as f64 * 91. / 60. / 48_000.) };
        let y = e.process(v, 2, cc, &t);
        if i >= 96_000 || first.is_none() {
            p = p.max(y[0].abs()).max(y[1].abs());
        }
    }
    20. * p.log10()
}

fn main() {
    let x = read(&std::env::args().nth(1).expect("wav"));
    let inp = x.iter().fold(0f32, |m, f| m.max(f[0].abs()).max(f[1].abs()));
    println!("input peak {:.1} dBFS", 20. * inp.log10());
    for q in FACTORY {
        println!("{:<16} {:+.1}", q.name, peak(&x, None, &controls(q)));
    }
    let ringing = controls(FACTORY.iter().find(|q| q.name == "Ringing Hits").unwrap());
    let rnd = Controls { motion: Motion::Free, rate: 0.05, stages: 4, dual: true, iron: true, round: false, feedback: 0.44, centre: 1150., space: 0.3, orbit: 0.3, ..Default::default() };
    for dark in [false, true] {
        for depth in [0.45, 0.7, 0.95] {
            let c = Controls { dark, depth, ..rnd };
            println!("random dark {dark} depth {depth}: fresh {:+.1}  after Ringing Hits {:+.1}", peak(&x, None, &c), peak(&x, Some(&ringing), &c));
        }
    }
    for (name, c) in [("no iron", Controls { iron: false, ..rnd }), ("fb 0", Controls { feedback: 0., ..rnd }), ("fb 0.8 round off", Controls { feedback: 0.8, ..rnd }), ("fb 0.8 round on", Controls { feedback: 0.8, round: true, ..rnd })] {
        println!("{name:<18} {:+.1}", peak(&x, None, &c));
    }
    round_click(&x);
    let pad = read(&(std::env::args().nth(1).unwrap().replace("trap", "pad")));
    round_click(&pad);
}

/// Round switched off and on mid-sound: the biggest sample-to-sample jump around the switch
/// next to the biggest anywhere else.
#[allow(dead_code)]
pub fn round_click(x: &[[f32; 2]]) {
    let base = controls(FACTORY.iter().find(|q| q.name == "Two Bar Drift").unwrap());
    for fb in [0.6, 0.85] {
        let on = Controls { feedback: fb, ..base };
        let off = Controls { round: false, ..on };
        let mut e = Engine::new(48_000.);
        e.settle(&on);
        let (mut prev, mut jump_sw, mut jump_else) = (0f32, 0f32, 0f32);
        for (i, &v) in x.iter().enumerate().take(240_000) {
            let c = if (i / 24_000) % 2 == 1 { &off } else { &on };
            let t = Transport { tempo: 91., beat: Some(i as f64 * 91. / 60. / 48_000.) };
            let y = e.process(v, 2, c, &t)[0];
            let j = (y - prev).abs();
            if i % 24_000 < 64 && i > 24_000 { jump_sw = jump_sw.max(j) } else { jump_else = jump_else.max(j) }
            prev = y;
        }
        println!("round switch fb {fb}: jump at switch {jump_sw:.3}, elsewhere {jump_else:.3}");
    }
}
