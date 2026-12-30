//! Presets. Factory ones are built in; Save writes the user's own as small JSON files
//! (same scheme as FLANGER, CHORUS, ODD DIODE, BAD MIC and FAX).

use crate::{MotionParam, PhaserParams, StagesParam, SyncParam};
use crate::folders::{self, env_path};
use nih_plug::prelude::*;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    #[serde(skip)]
    pub name: &'static str,
    /// 0 Free, 1 Sync, 2 Hits.
    pub motion: u8,
    /// As the controls show them: Hz, SYNC index (SyncParam::ALL), %, Hz, %, stages (4/8/12),
    /// dual, %, %, dB, ms, %, dB.
    pub rate: f32,
    pub sync: u8,
    pub depth: f32,
    pub centre: f32,
    pub feedback: f32,
    pub stages: u8,
    pub dual: bool,
    pub drift: f32,
    pub cross: f32,
    pub sens: f32,
    pub glide: f32,
    pub mix: f32,
    pub output_db: f32,
    /// 0.0.2: %, %, and the three analog switches. Files saved by 0.0.1 have none: all off.
    #[serde(default)]
    pub space: f32,
    #[serde(default)]
    pub orbit: f32,
    #[serde(default)]
    pub iron: bool,
    #[serde(default)]
    pub round: bool,
    #[serde(default)]
    pub dark: bool,
}

const FREE: u8 = 0;
const SYNC: u8 = 1;
const HITS: u8 = 2;
/// SyncParam::ALL indices.
const QUARTER: u8 = 1;
const HALF: u8 = 4;
const BAR: u8 = 6;
const BARS2: u8 = 7;
const BARS4: u8 = 8;

/// motion, rate Hz (Free), sync (Sync), depth, centre Hz, feedback, stages, dual, drift, cross.
#[allow(clippy::too_many_arguments)]
const fn q(name: &'static str, motion: u8, rate: f32, sync: u8, depth: f32, centre: f32, feedback: f32, stages: u8, dual: bool, drift: f32, cross: f32) -> Preset {
    Preset { name, motion, rate, sync, depth, centre, feedback, stages, dual, drift, cross, sens: -12., glide: 400., mix: 50., output_db: 0., space: 50., orbit: 50., iron: true, round: true, dark: true }
}

/// Space %, Orbit %, Iron, Round, Dark Top (a plain `q` has all five on, as round 4's stars).
const fn fx(mut p: Preset, space: f32, orbit: f32, iron: bool, round: bool, dark: bool) -> Preset {
    p.space = space;
    p.orbit = orbit;
    p.iron = iron;
    p.round = round;
    p.dark = dark;
    p
}

/// 0.0.1's sound: none of round 4's five.
const fn clean(p: Preset) -> Preset {
    fx(p, 0., 0., false, false, false)
}

const fn hits(mut p: Preset, sens: f32, glide: f32) -> Preset {
    p.sens = sens;
    p.glide = glide;
    p
}

const fn mix(mut p: Preset, mix: f32) -> Preset {
    p.mix = mix;
    p
}

pub const FACTORY: &[Preset] = &[
    // 0.0.2: round 4's five stars (Space, Orbit, Iron, Round, Dark Top) are on unless a preset
    // says otherwise; "Clean Drift" is 0.0.1's Two Bar Drift.
    // The ear test's stars first: round 3's CLEAN on round 2's SYNC 2 BARS, ENV SMOOTH, round 3's
    // DUAL, then round 1's SYNCED and CROSS. Depth 76 % around 725 Hz = the renders' 150..3500 Hz;
    // Hits: 78 % around 775 Hz = ENV SMOOTH's 150..4000 Hz, full push at −11.5 dB as in its render.
    q("Two Bar Drift", SYNC, 0.2, BARS2, 76., 725., 60., 8, false, 50., 100.),
    clean(q("Clean Drift", SYNC, 0.2, BARS2, 76., 725., 60., 8, false, 50., 100.)),
    hits(q("Glide On Hits", HITS, 0.2, BARS2, 78., 775., 60., 8, false, 50., 0.), -11.5, 400.),
    clean(q("Dual Bars", SYNC, 0.2, BARS2, 76., 725., 50., 4, true, 0., 100.)),
    fx(q("Bar Sync", SYNC, 0.2, BAR, 76., 725., 60., 8, false, 50., 100.), 0., 0., true, true, false),
    fx(q("Cross", FREE, 0.2, BAR, 76., 725., 55., 8, false, 50., 100.), 50., 0., false, true, true),
    hits(q("Dual Hits", HITS, 0.2, BARS2, 78., 775., 50., 4, true, 50., 0.), -11.5, 400.),
    // Then some more.
    fx(q("Slow Drift", FREE, 0.06, BAR, 70., 600., 40., 12, false, 85., 60.), 80., 30., true, false, true),
    fx(q("Orbit Room", SYNC, 0.2, BARS4, 65., 650., 45., 8, false, 50., 100.), 100., 100., false, false, true),
    clean(q("Quarter Swirl", SYNC, 0.2, QUARTER, 50., 900., 30., 4, false, 30., 50.)),
    q("Deep Twelve", SYNC, 0.2, BARS4, 85., 700., 70., 12, false, 50., 100.),
    hits(q("Ringing Hits", HITS, 0.2, BARS2, 80., 800., 80., 8, false, 40., 30.), -15., 250.),
    q("Wide Dual", FREE, 0.12, BAR, 80., 650., 55., 8, true, 60., 100.),
    mix(q("Gentle", FREE, 0.1, HALF, 55., 800., 20., 4, false, 40., 60.), 35.),
];

/// What the controls say now, as a preset.
pub fn capture(p: &PhaserParams) -> Preset {
    Preset {
        name: "",
        motion: match p.motion.value() {
            MotionParam::Free => FREE,
            MotionParam::Sync => SYNC,
            MotionParam::Hits => HITS,
        },
        rate: p.rate.value(),
        sync: p.sync.value().index() as u8,
        depth: p.depth.value(),
        centre: p.centre.value(),
        feedback: p.feedback.value(),
        stages: p.stages.value().count() as u8,
        dual: p.dual.value(),
        drift: p.drift.value(),
        cross: p.cross.value(),
        sens: p.sens.value(),
        glide: p.glide.value(),
        mix: p.mix.value(),
        output_db: util::gain_to_db(p.output.value()),
        space: p.space.value(),
        orbit: p.orbit.value(),
        iron: p.iron.value(),
        round: p.round.value(),
        dark: p.dark.value(),
    }
}

fn motion(q: &Preset) -> MotionParam {
    match q.motion {
        FREE => MotionParam::Free,
        HITS => MotionParam::Hits,
        _ => MotionParam::Sync,
    }
}

fn sync(q: &Preset) -> SyncParam {
    SyncParam::ALL[(q.sync as usize).min(SyncParam::ALL.len() - 1)]
}

fn stages(q: &Preset) -> StagesParam {
    match q.stages {
        0..=5 => StagesParam::Four,
        6..=9 => StagesParam::Eight,
        _ => StagesParam::Twelve,
    }
}

pub fn apply(setter: &ParamSetter, p: &PhaserParams, q: &Preset) {
    fn set<P: Param>(setter: &ParamSetter, param: &P, v: P::Plain) {
        setter.begin_set_parameter(param);
        setter.set_parameter(param, v);
        setter.end_set_parameter(param);
    }
    set(setter, &p.motion, motion(q));
    set(setter, &p.rate, q.rate);
    set(setter, &p.sync, sync(q));
    set(setter, &p.depth, q.depth);
    set(setter, &p.centre, q.centre);
    set(setter, &p.feedback, q.feedback);
    set(setter, &p.stages, stages(q));
    set(setter, &p.dual, q.dual);
    set(setter, &p.drift, q.drift);
    set(setter, &p.cross, q.cross);
    set(setter, &p.sens, q.sens);
    set(setter, &p.glide, q.glide);
    set(setter, &p.mix, q.mix);
    set(setter, &p.output, util::db_to_gain(q.output_db));
    set(setter, &p.space, q.space);
    set(setter, &p.orbit, q.orbit);
    set(setter, &p.iron, q.iron);
    set(setter, &p.round, q.round);
    set(setter, &p.dark, q.dark);
}

/// The settings the engine runs for a preset.
pub fn controls(q: &Preset) -> crate::phaser::Controls {
    crate::controls(motion(q), q.rate, sync(q), q.depth, q.centre, q.feedback, stages(q), q.dual, q.drift, q.cross, q.sens, q.glide, q.mix, util::db_to_gain(q.output_db), q.space, q.orbit, q.iron, q.round, q.dark)
}

const EXTENSION: &str = "phaserpreset";
const MAX_FILE: u64 = 64 * 1024;

#[derive(Serialize, Deserialize)]
struct File {
    format: String,
    version: u32,
    name: String,
    preset: Preset,
}

pub fn to_json(name: &str, p: &Preset) -> String {
    serde_json::to_string_pretty(&File { format: "phaser-preset".into(), version: 1, name: name.into(), preset: p.clone() }).unwrap_or_default()
}

pub fn from_json(text: &str) -> Option<(String, Preset)> {
    let f: File = serde_json::from_str(text).ok()?;
    let p = f.preset;
    let ok = f.format == "phaser-preset"
        && [p.rate, p.depth, p.centre, p.feedback, p.drift, p.cross, p.sens, p.glide, p.mix, p.output_db, p.space, p.orbit].iter().all(|v| v.is_finite())
        && p.motion <= 2
        && (p.sync as usize) < SyncParam::ALL.len();
    ok.then_some((f.name, p))
}

pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub preset: Preset,
}

/// `~/Library/Audio/Presets/SpaceKidLabs/PHASER` on macOS,
/// `%APPDATA%\Audio\Presets\SpaceKidLabs\PHASER` on Windows,
/// `~/.local/share/SpaceKidLabs/PHASER/Presets` elsewhere. Saved in the first, read from all (see `folders`).
fn user_folders() -> Vec<PathBuf> {
    if cfg!(target_os = "macos") {
        env_path("HOME").map_or(Vec::new(), |h| folders::mac(&h, "Library/Audio/Presets/SpaceKidLabs/PHASER"))
    } else if cfg!(target_os = "windows") {
        env_path("APPDATA")
            .or_else(|| env_path("USERPROFILE").map(|u| u.join("AppData").join("Roaming")))
            .map(|a| a.join("Audio").join("Presets").join("SpaceKidLabs").join("PHASER"))
            .into_iter()
            .collect()
    } else {
        folders::linux("SpaceKidLabs/PHASER/Presets")
    }
}

/// The user's own presets.
pub struct Library {
    /// Saves go in the first; the others are only read.
    dirs: Vec<PathBuf>,
    pub entries: Vec<Entry>,
}

impl Library {
    pub fn user() -> Self {
        Self::at_dirs(user_folders())
    }

    pub fn at(dir: impl Into<PathBuf>) -> Self {
        Self::at_dirs(vec![dir.into()])
    }

    fn at_dirs(dirs: Vec<PathBuf>) -> Self {
        let mut l = Self { dirs, entries: Vec::new() };
        l.refresh();
        l
    }

    pub fn refresh(&mut self) {
        self.entries.clear();
        for dir in &self.dirs {
            let Ok(files) = fs::read_dir(dir) else { continue };
            let newer = self.entries.len();
            for path in files.flatten().map(|f| f.path()) {
                let ok = path.extension().is_some_and(|e| e == EXTENSION) && fs::metadata(&path).is_ok_and(|m| m.is_file() && m.len() <= MAX_FILE);
                if let Some((name, preset)) = ok.then(|| fs::read_to_string(&path).ok().and_then(|t| from_json(&t))).flatten() {
                    if !self.entries[..newer].iter().any(|e| e.name == name) {
                        self.entries.push(Entry { name, path, preset });
                    }
                }
            }
        }
        self.entries.sort_by_key(|e| e.name.to_lowercase());
    }

    /// The file for this name: the one it has, or the first free one. Different names can ask for the
    /// same file ("a?b" and "a_b"); the second one gets a number, so neither is lost.
    fn path_for(&self, dir: &Path, name: &str, file: &str) -> PathBuf {
        if let Some(e) = self.entries.iter().find(|e| e.name == name && e.path.parent() == Some(dir)) {
            return e.path.clone();
        }
        let lower = |p: &Path| p.to_string_lossy().to_lowercase();
        let mut n = 1;
        loop {
            let path = dir.join(if n == 1 { format!("{file}.{EXTENSION}") } else { format!("{file} {n}.{EXTENSION}") });
            if !path.exists() {
                return path;
            }
            // Only the case differs: on most Macs and on Windows that is the same file.
            let same = |e: &&Entry| lower(&e.path) == lower(&path) && e.name.to_lowercase() == name.to_lowercase();
            if let Some(e) = self.entries.iter().find(same) {
                return e.path.clone();
            }
            n += 1;
        }
    }

    /// Saves (replacing one of the same name); returns its index.
    pub fn save(&mut self, name: &str, p: &Preset) -> Option<usize> {
        let name: String = name.trim().trim_end_matches('*').trim().chars().filter(|c| !c.is_control()).take(40).collect();
        if name.is_empty() {
            return None;
        }
        let file: String = name.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { '_' }).collect();
        let mut file = file.trim().to_owned();
        if cfg!(windows) && folders::windows_reserved(&file) {
            file.insert(0, '_');
        }
        self.refresh();
        let path = self.path_for(self.dirs.first()?, &name, &file);
        folders::write_whole(&path, &to_json(&name, p)).ok()?;
        self.refresh();
        self.entries.iter().position(|e| e.path == path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::phaser::Engine;

    /// A preset's sound on a chord with a hit every beat, sampled (both sides).
    fn sound(p: &Preset) -> Vec<f32> {
        use crate::phaser::Transport;
        let mut e = Engine::new(48_000.);
        let c = controls(p);
        e.settle(&c);
        let mut out = Vec::new();
        for t in 0..144_000u32 {
            let tt = t as f32 / 48_000.;
            let tr = Transport { tempo: 120., beat: Some(tt as f64 * 2.) };
            let beat = (tt * 2.).fract() / 2.;
            let x: f32 = [220., 277.2, 329.6].iter().map(|f| 0.2 * (std::f32::consts::TAU * f * tt).sin()).sum::<f32>() * (0.4 + 0.6 * (-beat * 12.).exp());
            let y = e.process([x, x], 2, &c, &tr);
            assert!(y[0].is_finite() && y[1].is_finite());
            if t > 24_000 && t % 16 == 0 {
                out.extend(y);
            }
        }
        out
    }

    #[test]
    fn factory_presets_all_sound_and_differ() {
        let sounds: Vec<Vec<f32>> = FACTORY.iter().map(sound).collect();
        for (i, a) in sounds.iter().enumerate() {
            let rms = (a.iter().map(|v| v * v).sum::<f32>() / a.len() as f32).sqrt();
            assert!(rms > 0.05 && rms < 0.9, "{} level {rms}", FACTORY[i].name);
            for (j, b) in sounds.iter().enumerate().skip(i + 1) {
                let diff: f32 = a.iter().zip(b).map(|(x, y)| (x - y).abs()).sum();
                assert!(diff > 1., "{} and {} sound the same", FACTORY[i].name, FACTORY[j].name);
            }
        }
        let mut names: Vec<_> = FACTORY.iter().map(|q| q.name).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), FACTORY.len());
    }

    #[test]
    fn a_preset_survives_json_and_saving() {
        let dir = std::env::temp_dir().join(format!("phaser-presets-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut lib = Library::at(&dir);
        let p = Preset { name: "", ..FACTORY[7].clone() };
        let i = lib.save("My double*", &p).unwrap();
        assert_eq!(lib.entries[i].name, "My double");
        assert_eq!(lib.entries[i].preset, p);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_0_0_1_file_loads_with_the_new_controls_off() {
        let old = r#"{"format":"phaser-preset","version":1,"name":"Old","preset":{"motion":1,"rate":0.2,"sync":7,"depth":76.0,"centre":725.0,"feedback":60.0,"stages":8,"dual":false,"drift":50.0,"cross":100.0,"sens":-12.0,"glide":400.0,"mix":50.0,"output_db":0.0}}"#;
        let (_, p) = from_json(old).unwrap();
        assert!(p.space == 0. && p.orbit == 0. && !p.iron && !p.round && !p.dark);
    }

    #[test]
    fn junk_files_are_ignored() {
        assert!(from_json("{}").is_none());
        assert!(from_json(r#"{"format":"bad-mic-preset","version":1,"name":"x"}"#).is_none());
    }

    /// fax#17: "a?b" and "a_b" are the same file name.
    #[test]
    fn names_that_share_a_file_name_are_both_kept() {
        let dir = std::env::temp_dir().join(format!("skl-clash-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut l = Library::at(&dir);
        let names = |l: &Library| l.entries.iter().map(|e| e.name.clone()).collect::<Vec<_>>();
        for name in ["a_b", "a?b", "a*b"] {
            let i = l.save(name, &FACTORY[0]).unwrap();
            assert_eq!(l.entries[i].name, name);
        }
        assert_eq!(l.entries.len(), 3, "{:?}", names(&l));
        // The same name again replaces its own, and nothing else.
        for name in ["a?b", "a_b", "a*b"] {
            let i = l.save(name, &FACTORY[1]).unwrap();
            let (e, wanted) = (&l.entries[i], FACTORY[1].clone());
            assert_eq!((e.name.as_str(), &e.preset), (name, &Preset { name: e.preset.name.clone(), ..wanted }));
        }
        assert_eq!(l.entries.len(), 3, "{:?}", names(&l));
        fs::remove_dir_all(&dir).unwrap();
    }

    /// Saved from inside a sandbox by an older version.
    #[test]
    fn presets_in_an_old_folder_still_show() {
        let dir = std::env::temp_dir().join(format!("skl-old-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let (new, old) = (dir.join("new"), dir.join("old"));
        Library::at(&old).save("Before", &FACTORY[0]).unwrap();
        Library::at(&old).save("Both", &FACTORY[0]).unwrap();
        let mut l = Library::at_dirs(vec![new.clone(), old.clone()]);
        l.save("Both", &FACTORY[1]).unwrap();
        let found: Vec<_> = l.entries.iter().map(|e| (e.name.as_str(), e.path.parent().unwrap())).collect();
        assert_eq!(found, [("Before", old.as_path()), ("Both", new.as_path())]);
        fs::remove_dir_all(&dir).unwrap();
    }
}
