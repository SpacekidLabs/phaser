//! PHASER (VST3 / CLAP / AU): SpaceKidLabs' own phaser. A clean allpass chain (4, 8 or 12
//! stages, or two chains with Dual) whose stages each drift on their own, swept freely, by the
//! host's bars or by the drums, the two sides crossed. The sound comes from the 2026-12-16 ear
//! test (NAPKIN "PHASER · signature"); the window from NAPKIN "PHASER · mockups" round 1,
//! layout 1 Notch map in Lime, in the ODD DIODE family look. 0.0.2 adds round 4's stars: Iron,
//! Round, Dark Top, Orbit and Space.

use nih_plug::prelude::*;
use nih_plug_egui::EguiState;
use std::sync::{
    atomic::{AtomicU32, AtomicU64, Ordering::Relaxed},
    Arc, RwLock,
};

pub mod dsp;
mod editor;
pub mod phaser;
mod folders;
pub mod presets;
mod update_check;

use phaser::{Controls, Engine, Motion, Transport, MAX_FEEDBACK, MAX_STAGES};

#[derive(Enum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum MotionParam {
    /// An LFO at Rate.
    #[name = "Free"]
    Free,
    /// A sweep locked to the host's bars.
    #[name = "Sync"]
    Sync,
    /// The input's hits push the notches up; they glide back down.
    #[name = "Hits"]
    Hits,
}

impl From<MotionParam> for Motion {
    fn from(m: MotionParam) -> Self {
        match m {
            MotionParam::Free => Motion::Free,
            MotionParam::Sync => Motion::Sync,
            MotionParam::Hits => Motion::Hits,
        }
    }
}

/// How many allpass stages per chain.
#[derive(Enum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum StagesParam {
    #[name = "4"]
    Four,
    #[name = "8"]
    Eight,
    #[name = "12"]
    Twelve,
}

impl StagesParam {
    pub const ALL: [StagesParam; 3] = [Self::Four, Self::Eight, Self::Twelve];
    pub fn count(self) -> usize {
        match self {
            Self::Four => 4,
            Self::Eight => 8,
            Self::Twelve => 12,
        }
    }
}

/// SYNC lengths, shortest first: one sweep up and back.
#[derive(Enum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncParam {
    #[name = "1/4T"]
    QuarterT,
    #[name = "1/4"]
    Quarter,
    #[name = "1/2T"]
    HalfT,
    #[name = "1/4."]
    QuarterD,
    #[name = "1/2"]
    Half,
    #[name = "1/2."]
    HalfD,
    #[name = "1 bar"]
    Bar,
    #[name = "2 bars"]
    Bars2,
    #[name = "4 bars"]
    Bars4,
}

impl SyncParam {
    pub const ALL: [SyncParam; 9] = [Self::QuarterT, Self::Quarter, Self::HalfT, Self::QuarterD, Self::Half, Self::HalfD, Self::Bar, Self::Bars2, Self::Bars4];
    pub fn beats(self) -> f32 {
        match self {
            Self::QuarterT => 2. / 3.,
            Self::Quarter => 1.,
            Self::HalfT => 4. / 3.,
            Self::QuarterD => 1.5,
            Self::Half => 2.,
            Self::HalfD => 3.,
            Self::Bar => 4.,
            Self::Bars2 => 8.,
            Self::Bars4 => 16.,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::QuarterT => "1/4T",
            Self::Quarter => "1/4",
            Self::HalfT => "1/2T",
            Self::QuarterD => "1/4.",
            Self::Half => "1/2",
            Self::HalfD => "1/2.",
            Self::Bar => "1 BAR",
            Self::Bars2 => "2 BARS",
            Self::Bars4 => "4 BARS",
        }
    }
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|&s| s == self).unwrap_or(6)
    }
}

#[derive(Params)]
pub struct PhaserParams {
    #[id = "motion"]
    pub motion: EnumParam<MotionParam>,
    #[id = "rate"]
    pub rate: FloatParam,
    #[id = "sync"]
    pub sync: EnumParam<SyncParam>,
    #[id = "depth"]
    pub depth: FloatParam,
    #[id = "centre"]
    pub centre: FloatParam,
    #[id = "feedback"]
    pub feedback: FloatParam,
    #[id = "stages"]
    pub stages: EnumParam<StagesParam>,
    #[id = "dual"]
    pub dual: BoolParam,
    #[id = "drift"]
    pub drift: FloatParam,
    #[id = "cross"]
    pub cross: FloatParam,
    #[id = "sens"]
    pub sens: FloatParam,
    #[id = "glide"]
    pub glide: FloatParam,
    #[id = "mix"]
    pub mix: FloatParam,
    #[id = "output"]
    pub output: FloatParam,
    #[id = "space"]
    pub space: FloatParam,
    #[id = "orbit"]
    pub orbit: FloatParam,
    #[id = "iron"]
    pub iron: BoolParam,
    #[id = "round"]
    pub round: BoolParam,
    #[id = "dark"]
    pub dark: BoolParam,
    /// The host's bypass too: the dry sound (the phaser keeps running behind it, so it comes
    /// back mid-sweep).
    #[id = "bypass"]
    pub bypass: BoolParam,
    /// The last preset picked, shown in the editor.
    #[persist = "preset"]
    pub preset: Arc<RwLock<String>>,
    #[persist = "editor-state"]
    pub editor_state: Arc<EguiState>,
}

fn percent(name: &str, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0., max: 100. })
        .with_smoother(SmoothingStyle::Linear(30.))
        .with_step_size(0.1)
        .with_unit(" %")
}

impl Default for PhaserParams {
    fn default() -> Self {
        let m = MAX_FEEDBACK * 100.;
        Self {
            motion: EnumParam::new("Motion", MotionParam::Sync),
            rate: FloatParam::new("Rate", 0.2, FloatRange::Skewed { min: 0.02, max: 5., factor: FloatRange::skew_factor(-2.) })
                .with_smoother(SmoothingStyle::Logarithmic(50.))
                // No step: on this curved range a 0.01 Hz step was a fifth of the ruler at the bottom.
                .with_value_to_string(Arc::new(|v| if v < 0.1 { format!("{v:.3}") } else { format!("{v:.2}") }))
                .with_unit(" Hz"),
            sync: EnumParam::new("Sync", SyncParam::Bars2),
            depth: percent("Depth", 76.),
            centre: FloatParam::new("Centre", 725., FloatRange::Skewed { min: 100., max: 5_000., factor: FloatRange::skew_factor(-1.5) })
                .with_smoother(SmoothingStyle::Logarithmic(40.))
                .with_value_to_string(formatters::v2s_f32_rounded(0))
                .with_unit(" Hz"),
            feedback: FloatParam::new("Feedback", 60., FloatRange::Linear { min: 0., max: m })
                .with_smoother(SmoothingStyle::Linear(30.))
                .with_step_size(1.)
                .with_unit(" %"),
            stages: EnumParam::new("Stages", StagesParam::Eight),
            dual: BoolParam::new("Dual", false),
            drift: percent("Drift", 50.),
            cross: percent("Cross", 100.),
            sens: FloatParam::new("Sensitivity", -12., FloatRange::Linear { min: -48., max: 0. })
                .with_smoother(SmoothingStyle::Linear(30.))
                .with_step_size(0.5)
                .with_unit(" dB"),
            glide: FloatParam::new("Glide", 400., FloatRange::Skewed { min: 30., max: 2000., factor: FloatRange::skew_factor(-1.5) })
                .with_smoother(SmoothingStyle::Linear(30.))
                .with_value_to_string(formatters::v2s_f32_rounded(0))
                .with_unit(" ms"),
            mix: FloatParam::new("Mix", 50., FloatRange::Linear { min: 0., max: 100. })
                .with_smoother(SmoothingStyle::Linear(20.))
                .with_step_size(1.)
                .with_unit(" %"),
            output: FloatParam::new(
                "Output",
                1.,
                FloatRange::Skewed { min: util::db_to_gain(-24.), max: util::db_to_gain(12.), factor: FloatRange::gain_skew_factor(-24., 12.) },
            )
            .with_smoother(SmoothingStyle::Logarithmic(20.))
            .with_unit(" dB")
            .with_value_to_string(formatters::v2s_f32_gain_to_db(1))
            .with_string_to_value(formatters::s2v_f32_gain_to_db()),
            space: percent("Space", 50.),
            orbit: percent("Orbit", 50.),
            iron: BoolParam::new("Iron", true),
            round: BoolParam::new("Round", true),
            dark: BoolParam::new("Dark Top", true),
            bypass: BoolParam::new("Bypass", false).make_bypass(),
            preset: Arc::new(RwLock::new("Two Bar Drift".into())),
            editor_state: EguiState::from_size(editor::WIDTH as u32, editor::HEIGHT as u32),
        }
    }
}

/// The controls the engine runs, from the values the controls show (also used by presets).
#[allow(clippy::too_many_arguments)]
pub fn controls(motion: MotionParam, rate: f32, sync: SyncParam, depth: f32, centre: f32, feedback: f32, stages: StagesParam, dual: bool, drift: f32, cross: f32, sens_db: f32, glide_ms: f32, mix: f32, output: f32, space: f32, orbit: f32, iron: bool, round: bool, dark: bool) -> Controls {
    Controls {
        motion: motion.into(),
        rate,
        beats: sync.beats(),
        depth: depth / 100.,
        centre,
        feedback: feedback / 100.,
        stages: stages.count(),
        dual,
        drift: drift / 100.,
        cross: cross / 100.,
        sens: util::db_to_gain(sens_db),
        glide: glide_ms / 1000.,
        mix: mix / 100.,
        output,
        space: space / 100.,
        orbit: orbit / 100.,
        iron,
        round,
        dark,
    }
}

/// Points kept for the window's notch map: one every `MOTION_STEP` samples.
pub const MOTION: usize = 2048;
pub const MOTION_STEP: u64 = 128;

/// Below this (about −100 dBFS) the input and output count as silence.
const SILENT: f32 = 1e-5;
/// How long the window keeps moving after the sound stops (seconds).
const QUIET_HOLD: f32 = 0.4;

/// Stage frequencies kept per side per point (two chains of the most stages).
pub const FC: usize = 2 * MAX_STAGES;

/// What the window shows, written by the audio thread.
pub struct Shared {
    /// Each side's stage frequencies (Hz, FC per point) and the hits envelope (0..1), per point.
    pub l: Vec<AtomicU32>,
    pub r: Vec<AtomicU32>,
    pub env: Vec<AtomicU32>,
    pub written: AtomicU64,
    pub sample_rate: AtomicU32,
    pub tempo: AtomicU32,
    /// The host's beat at the newest point (f64 bits), or NaN when it is not playing.
    pub beat: AtomicU64,
}

impl Default for Shared {
    fn default() -> Self {
        let v = |x: f32, n: usize| (0..MOTION * n).map(|_| AtomicU32::new(x.to_bits())).collect();
        Self {
            l: v(725., FC),
            r: v(725., FC),
            env: v(0., 1),
            written: AtomicU64::new(0),
            sample_rate: AtomicU32::new(48_000f32.to_bits()),
            tempo: AtomicU32::new(120f32.to_bits()),
            beat: AtomicU64::new(f64::NAN.to_bits()),
        }
    }
}

impl Shared {
    /// All three, oldest first (`l` and `r` hold FC values per point). Returns how many points
    /// had been written (the newest is that − 1).
    pub fn read(&self, l: &mut [f32], r: &mut [f32], env: &mut [f32; MOTION]) -> u64 {
        let written = self.written.load(Relaxed);
        let w = written as usize;
        for i in 0..MOTION {
            let k = (w + i) % MOTION;
            for j in 0..FC {
                l[i * FC + j] = f32::from_bits(self.l[k * FC + j].load(Relaxed));
                r[i * FC + j] = f32::from_bits(self.r[k * FC + j].load(Relaxed));
            }
            env[i] = f32::from_bits(self.env[k].load(Relaxed));
        }
        written
    }
}

pub struct Phaser {
    params: Arc<PhaserParams>,
    shared: Arc<Shared>,
    engine: Engine,
    channels: usize,
    sample_rate: f32,
    count: u64,
    /// How far bypass has faded in (0..1), and the step per sample (20 ms).
    bypassed: f32,
    fade: f32,
    /// Samples since the input or output was last above SILENT: the window's history only
    /// moves while there is sound (and for QUIET_HOLD after it, so the tail rings out).
    quiet: u64,
    #[cfg(feature = "demo")]
    demo_t: u64,
}

impl Default for Phaser {
    fn default() -> Self {
        Self {
            params: Arc::new(PhaserParams::default()),
            shared: Arc::new(Shared::default()),
            engine: Engine::new(48_000.),
            channels: 2,
            sample_rate: 48_000.,
            count: 0,
            bypassed: 0.,
            fade: 1. / (0.02 * 48_000.),
            quiet: u64::MAX / 2,
            #[cfg(feature = "demo")]
            demo_t: 0,
        }
    }
}

impl Phaser {
    fn controls(&self) -> Controls {
        let p = &self.params;
        controls(
            p.motion.value(),
            p.rate.smoothed.next(),
            p.sync.value(),
            p.depth.smoothed.next(),
            p.centre.smoothed.next(),
            p.feedback.smoothed.next(),
            p.stages.value(),
            p.dual.value(),
            p.drift.smoothed.next(),
            p.cross.smoothed.next(),
            p.sens.smoothed.next(),
            p.glide.smoothed.next(),
            p.mix.smoothed.next(),
            p.output.smoothed.next(),
            p.space.smoothed.next(),
            p.orbit.smoothed.next(),
            p.iron.value(),
            p.round.value(),
            p.dark.value(),
        )
    }
}

impl Plugin for Phaser {
    const NAME: &'static str = "PHASER";
    const VENDOR: &'static str = "SpaceKidLabs";
    const URL: &'static str = "https://spacekidlabs.com";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[
        AudioIOLayout { main_input_channels: NonZeroU32::new(2), main_output_channels: NonZeroU32::new(2), ..AudioIOLayout::const_default() },
        AudioIOLayout { main_input_channels: NonZeroU32::new(1), main_output_channels: NonZeroU32::new(2), ..AudioIOLayout::const_default() },
        AudioIOLayout { main_input_channels: NonZeroU32::new(1), main_output_channels: NonZeroU32::new(1), ..AudioIOLayout::const_default() },
    ];

    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Box<dyn Editor>> {
        editor::create(self.params.clone(), self.shared.clone())
    }

    fn initialize(&mut self, layout: &AudioIOLayout, buffer_config: &BufferConfig, _context: &mut impl InitContext<Self>) -> bool {
        self.channels = layout.main_output_channels.map(|c| c.get() as usize).unwrap_or(2).min(2);
        self.sample_rate = buffer_config.sample_rate;
        self.engine = Engine::new(buffer_config.sample_rate);
        self.engine.settle(&self.controls());
        self.shared.sample_rate.store(buffer_config.sample_rate.to_bits(), Relaxed);
        self.fade = 1. / (0.02 * buffer_config.sample_rate);
        self.bypassed = if self.params.bypass.value() { 1. } else { 0. };
        true
    }

    fn reset(&mut self) {
        self.engine.reset();
    }

    fn process(&mut self, buffer: &mut Buffer, _aux: &mut AuxiliaryBuffers, context: &mut impl ProcessContext<Self>) -> ProcessStatus {
        let n = self.channels;
        let tr = context.transport();
        let tempo = tr.tempo.unwrap_or(120.) as f32;
        let start = if tr.playing { tr.pos_beats() } else { None };
        let per_sample = tempo as f64 / 60. / self.sample_rate as f64;
        self.shared.tempo.store(tempo.to_bits(), Relaxed);
        let bypass = if self.params.bypass.value() { 1. } else { 0. };
        for (k, mut frame) in buffer.iter_samples().enumerate() {
            let c = self.controls();
            let t = Transport { tempo, beat: start.map(|b| b + k as f64 * per_sample) };
            let mut x = [0f32; 2];
            let len = frame.len();
            for (i, s) in frame.iter_mut().enumerate().take(2) {
                x[i] = *s;
            }
            if len == 1 {
                x[1] = x[0];
            }
            // `demo` only: a chord with a hit on every beat in place of the input, for screenshots.
            #[cfg(feature = "demo")]
            {
                self.demo_t += 1;
                let tt = self.demo_t as f32 / 48_000.;
                let mut v: f32 = [110., 164.8, 220., 277.2].iter().map(|f| 0.08 * (std::f32::consts::TAU * f * tt).sin()).sum();
                let beat = (tt / 0.375).fract() * 0.375;
                let h = (self.demo_t.wrapping_mul(2_654_435_761) >> 40) as f32 / (1u64 << 24) as f32 * 2. - 1.;
                v += 0.5 * h * (-beat * 30.).exp();
                x = [v, v];
            }
            let wet = self.engine.process(x, n, &c, &t);
            // Bypass fades over 20 ms to the dry sound (no latency, so the input is in time).
            self.bypassed += (bypass - self.bypassed).clamp(-self.fade, self.fade);
            let b = self.bypassed;
            let dry = if n == 1 { [x[0], x[0]] } else { x };
            let y = [wet[0] * (1. - b) + dry[0] * b, wet[1] * (1. - b) + dry[1] * b];
            for (i, s) in frame.iter_mut().enumerate().take(2) {
                *s = y[i];
            }
            let loud = x[0].abs().max(x[1].abs()).max(wet[0].abs()).max(wet[1].abs());
            self.quiet = if loud > SILENT { 0 } else { self.quiet.saturating_add(1) };
            self.count += 1;
            let sounding = self.quiet < (QUIET_HOLD * self.sample_rate) as u64;
            if sounding && self.count % MOTION_STEP == 0 {
                let w = self.shared.written.load(Relaxed) as usize % MOTION;
                let now = self.engine.now;
                for j in 0..FC {
                    self.shared.l[w * FC + j].store(now.fc[0][j].to_bits(), Relaxed);
                    self.shared.r[w * FC + j].store(now.fc[if n == 1 { 0 } else { 1 }][j].to_bits(), Relaxed);
                }
                self.shared.env[w].store(now.env.to_bits(), Relaxed);
                self.shared.beat.store(t.beat.unwrap_or(f64::NAN).to_bits(), Relaxed);
                self.shared.written.fetch_add(1, Relaxed);
            }
        }
        ProcessStatus::Normal
    }
}

impl ClapPlugin for Phaser {
    const CLAP_ID: &'static str = "com.spacekidlabs.phaser";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("Phaser: clean drifting stages, single or dual, moved freely, by the bar or by the drums");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::AudioEffect, ClapFeature::Phaser, ClapFeature::Stereo, ClapFeature::Mono];
}

impl Vst3Plugin for Phaser {
    const VST3_CLASS_ID: [u8; 16] = *b"SpKLPhaserDrift1";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Modulation];
}

nih_export_clap!(Phaser);
nih_export_vst3!(Phaser);

// AU through clap-wrapper; scripts/bundle-au.py makes the .component.
#[cfg(target_os = "macos")]
clap_wrapper::export_auv2!();

#[cfg(test)]
mod tests {
    use super::*;

    /// Dragging any control moves it smoothly: no value it can snap to sits more than 1% of the
    /// control's travel away from where the pointer is (the old Rate jumped from 0.03 Hz to the
    /// bottom of its ruler, a fifth of the way, because of its 0.01 Hz steps).
    #[test]
    fn no_control_jumps_when_dragged() {
        let p = PhaserParams::default();
        let floats: [(&str, &FloatParam); 13] = [
            ("rate", &p.rate), ("depth", &p.depth), ("centre", &p.centre), ("feedback", &p.feedback),
            ("drift", &p.drift), ("cross", &p.cross), ("sens", &p.sens), ("glide", &p.glide),
            ("mix", &p.mix), ("output", &p.output), ("space", &p.space), ("orbit", &p.orbit),
            ("rate", &p.rate),
        ];
        for (name, f) in floats {
            let mut worst = (0f32, 0f32);
            for i in 0..=4000 {
                let n = i as f32 / 4000.;
                let back = f.preview_normalized(f.preview_plain(n));
                if (back - n).abs() > worst.0 {
                    worst = ((back - n).abs(), f.preview_plain(n));
                }
            }
            assert!(worst.0 < 0.01, "{name} jumps {:.1}% of its travel near {}", worst.0 * 100., worst.1);
        }
    }
}
