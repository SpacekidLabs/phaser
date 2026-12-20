//! PHASER's window, from NAPKIN "PHASER · mockups" (sketch-1797428604): round 1 layout 1 in
//! Lime, round 2 (0.0.3) the Waves visualiser, the logo beside the title and a BYPASS button, in the ODD DIODE family look (FLANGER's layout: ink bar, black knobs,
//! chamfered grid frames, Archivo Expanded + Inter 800).
//!
//! Left: MOTION (FREE / SYNC / HITS tabs, then that motion's controls), STAGES (4 / 8 / 12,
//! SINGLE / DUAL), ANALOG (IRON, ROUND, DARK TOP on/off) and SPACE (Space, Orbit) — the last two
//! sections are 0.0.2's, from ear test round 4. Right: Waves, the phaser's response as ridges in
//! depth (now in front, the last 2.4 seconds stacked behind), worked out from each moment's own
//! (drifting) stage frequencies; left side solid, right side dashed; host bars mark their ridge. Bottom band: Depth, Centre,
//! Feedback, Drift, Cross, Mix, Out. Header (laid out as ODD DIODE's): title + SpaceKidLabs logo,
//! BYPASS, the host tempo, ‹ preset → on an underline, Save, Random. Waves only moves while
//! sound comes in or rings out; in silence it holds still.
//!
//! Laid out at 1200 × 640 points and zoomed to the window.

use crate::dsp::Rng;
use crate::phaser::response;
use crate::presets::{self, Library, Preset, FACTORY};
use crate::update_check::{BannerStyle, UpdateCheck};
use crate::{MotionParam, PhaserParams, Shared, StagesParam, SyncParam, FC, MOTION, MOTION_STEP};
use nih_plug::prelude::*;
use nih_plug_egui::{create_egui_editor, egui::*, EguiState};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;
use std::time::Duration;

pub const WIDTH: f32 = 1020.;
pub const HEIGHT: f32 = 544.;
/// The layout's own size; the window zooms it.
const LAYOUT_W: f32 = 1200.;
const MIN_WIDTH: f32 = 760.;
const MAX_WIDTH: f32 = 1800.;

/// Charcoal (menus).
const BG: Color32 = Color32::from_rgb(0x16, 0x17, 0x19);
/// Cream type on charcoal.
const CREAM: Color32 = Color32::from_rgb(0xee, 0xe9, 0xdc);
const DIM: Color32 = Color32::from_rgb(0x8d, 0x8b, 0x93);
/// The sheet, and the knob band a shade deeper.
const LIME: Color32 = Color32::from_rgb(0xcf, 0xe2, 0x7a);
const LIME_DN: Color32 = Color32::from_rgb(0xbf, 0xd4, 0x5f);
/// Ink on the sheet, and its quiet text.
const INK: Color32 = Color32::from_rgb(0x16, 0x17, 0x19);
const INK_DIM: Color32 = Color32::from_rgb(0x4f, 0x5c, 0x14);
/// Box lines on charcoal.
const LINE: Color32 = Color32::from_rgb(0x2c, 0x2d, 0x31);
/// Quiet ink on the top bar and unpicked buttons, and the knobs' unlit ring.
const INK_SOFT: Color32 = Color32::from_rgb(0x4f, 0x5c, 0x14);
const RING: Color32 = Color32::from_rgb(0x9d, 0xaf, 0x48);

// ---------------------------------------------------------------- layout (points)
const HEAD: f32 = 64.;
const BAND_TOP: f32 = 532.;
const BOTTOM: f32 = 640.;
/// The visualiser's frame.
const MAP: [f32; 4] = [340., 78., 846., 440.];
/// Waves: how many ridges, points per ridge, and how far back the last ridge is (seconds).
const RIDGES: usize = 46;
const RIDGE_PTS: usize = 200;
const SPAN_S: f32 = 2.4;
/// Waves' depth: how far up and in the last ridge sits, and the front ridge's height.
const DEPTH: f32 = 250.;
const SKEW: f32 = 110.;
const AMP: f32 = 110.;
/// The top bar, as ODD DIODE's: BYPASS, the host tempo (where ODD DIODE has LOW / HIGH), the
/// preset, Save and Random, the last ending at the right margin.
const BYPASS_X: f32 = 572.;
const HOST_X: f32 = 685.;
const PRESET_X: f32 = 812.;
const F0: f32 = 40.;
const F1: f32 = 18_000.;

#[derive(Default)]
enum Popup {
    #[default]
    None,
    Menu,
    Save(String),
}

struct View {
    /// Stage frequencies, FC per history point.
    l: Vec<f32>,
    r: Vec<f32>,
    env: Box<[f32; MOTION]>,
    /// Each ridge's levels (0..1, L then R), kept by the history point it was drawn from, so a
    /// frame only works out the ridges that are new (the front one is always live).
    ridges: Vec<(u64, Box<[[f32; RIDGE_PTS]; 2]>)>,
    /// The Feedback, stages, Dual, sample rate and Dark Top the ridges were drawn with.
    drawn_with: (u32, usize, bool, u32, bool),
    library: Library,
    popup: Popup,
    loaded: Option<Preset>,
    rng: Rng,
}

pub fn create(p: Arc<PhaserParams>, shared: Arc<Shared>) -> Option<Box<dyn Editor>> {
    let window = p.editor_state.clone();
    let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(1);
    let view = View {
        l: vec![725.; MOTION * FC],
        r: vec![725.; MOTION * FC],
        env: Box::new([0.; MOTION]),
        ridges: (0..RIDGES + 4).map(|_| (u64::MAX, Box::new([[0.; RIDGE_PTS]; 2]))).collect(),
        drawn_with: (u32::MAX, 0, false, 0, false),
        library: Library::user(),
        popup: Popup::None,
        loaded: None,
        rng: Rng::new(seed),
    };
    create_egui_editor(
        p.editor_state.clone(),
        (view, UpdateCheck::new("phaser", "PHASER", env!("CARGO_PKG_VERSION"))),
        |ctx, _| style(ctx),
        move |ctx, setter, (view, update)| {
            ctx.request_repaint_after(Duration::from_millis(30));
            let zoom = zoom_for(window.size().0);
            if (ctx.zoom_factor() - zoom).abs() > f32::EPSILON {
                ctx.set_zoom_factor(zoom);
            }
            if view.loaded.is_none() {
                let name = p.preset.read().map(|n| n.trim_end_matches('*').to_string()).unwrap_or_default();
                view.loaded = find(&view.library, &name).or_else(|| Some(presets::capture(&p)));
            }
            CentralPanel::default().frame(Frame::NONE.fill(BG)).show(ctx, |ui| show(ui, setter, &p, &shared, view));
            resize_corner(ctx, &window);
            update.show(ctx, BannerStyle { fill: LIME, ink: INK, accent: INK, line: INK_SOFT });
        },
    )
}

fn find(library: &Library, name: &str) -> Option<Preset> {
    FACTORY.iter().find(|q| q.name == name).cloned().or_else(|| library.entries.iter().find(|e| e.name == name).map(|e| e.preset.clone()))
}

fn style(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert("inter".into(), Arc::new(FontData::from_static(include_bytes!("../assets/fonts/inter-latin-800-normal.ttf"))));
    fonts.font_data.insert("wide".into(), Arc::new(FontData::from_static(include_bytes!("../assets/fonts/archivo-expanded-bold.ttf"))));
    fonts.font_data.insert("mono".into(), Arc::new(FontData::from_static(include_bytes!("../assets/fonts/space-mono-latin-400-normal.ttf"))));
    fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "inter".into());
    fonts.families.insert(FontFamily::Name("wide".into()), vec!["wide".into(), "inter".into()]);
    fonts.families.insert(FontFamily::Name("mono".into()), vec!["mono".into()]);
    fonts.families.entry(FontFamily::Monospace).or_default().insert(0, "mono".into());
    ctx.set_fonts(fonts);
    let mut style = (*ctx.style()).clone();
    style.visuals = Visuals::dark();
    style.visuals.override_text_color = Some(CREAM);
    style.visuals.panel_fill = BG;
    style.visuals.window_fill = BG;
    style.visuals.window_stroke = Stroke::new(1., LIME);
    style.visuals.window_corner_radius = CornerRadius::ZERO;
    style.visuals.extreme_bg_color = LINE;
    style.visuals.selection.bg_fill = LIME;
    style.visuals.selection.stroke = Stroke::new(1., INK);
    style.visuals.widgets.inactive.weak_bg_fill = LINE;
    style.visuals.widgets.inactive.corner_radius = CornerRadius::ZERO;
    style.visuals.widgets.hovered.weak_bg_fill = LIME;
    style.visuals.widgets.hovered.fg_stroke = Stroke::new(1., INK);
    style.visuals.widgets.hovered.corner_radius = CornerRadius::ZERO;
    style.visuals.widgets.active.corner_radius = CornerRadius::ZERO;
    ctx.set_style(style);
}

/// Inter ExtraBold: labels and small numbers.
fn bold(size: f32) -> FontId {
    FontId::proportional(size)
}
/// Archivo Expanded Bold: the poster type.
fn wide(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("wide".into()))
}

/// Text with extra space between letters (the poster's tracked capitals). Returns its rect.
fn spaced(ui: &Ui, pos: Pos2, align: Align2, text: &str, font: FontId, color: Color32, track: f32) -> Rect {
    let painter = ui.painter();
    let glyphs: Vec<_> = text.chars().map(|c| painter.layout_no_wrap(c.to_string(), font.clone(), color)).collect();
    let w: f32 = glyphs.iter().map(|g| g.size().x).sum::<f32>() + track * (glyphs.len().max(1) - 1) as f32;
    let h = glyphs.iter().map(|g| g.size().y).fold(0., f32::max);
    let rect = align.anchor_size(pos, vec2(w, h));
    let mut x = rect.left();
    for g in glyphs {
        let gw = g.size().x;
        painter.galley(pos2(x, rect.top()), g, color);
        x += gw + track;
    }
    rect
}

/// A rectangle with its top-left and bottom-right corners cut off (the poster's frames).
fn cham(r: Rect, c: f32) -> Vec<Pos2> {
    vec![pos2(r.left() + c, r.top()), r.right_top(), pos2(r.right(), r.bottom() - c), pos2(r.right() - c, r.bottom()), r.left_bottom(), pos2(r.left(), r.top() + c)]
}

fn cham_fill(ui: &Ui, r: Rect, c: f32, fill: Color32) {
    ui.painter().add(Shape::convex_polygon(cham(r, c), fill, Stroke::NONE));
}

fn cham_stroke(ui: &Ui, r: Rect, c: f32, stroke: Stroke) {
    ui.painter().add(Shape::closed_line(cham(r.shrink(stroke.width / 2.), c), stroke));
}

/// Points → this frame's screen.
#[derive(Clone, Copy)]
struct At(Vec2);
impl At {
    fn r(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(pos2(x, y) + self.0, vec2(w, h))
    }
    fn p(&self, x: f32, y: f32) -> Pos2 {
        pos2(x, y) + self.0
    }
}

/// The SpaceKidLabs logo: the Lissajous mark and the wordmark, as in the sister plugins.
fn spacekidlabs(ui: &Ui, at: Pos2, s: f32, ink: Color32) -> f32 {
    let p = |x: f32, y: f32| pos2(at.x + (x - 16.) * s, at.y + (y - 40.) * s);
    let mark: Vec<Pos2> = (0..=240)
        .map(|i| {
            let t = std::f32::consts::TAU * i as f32 / 240.;
            p(40. + 24. * (3. * t).cos(), 40. + 24. * (2. * t).sin())
        })
        .collect();
    ui.painter().add(Shape::line(mark, Stroke::new(1.25, ink)));
    let mut right = at.x;
    for (word, size, track, base) in [("SPACEKID", 32., 0.1, 41.92), ("LABS", 16., 1.15, 61.12)] {
        let pitch = size * (0.612 + track);
        for (i, c) in word.chars().enumerate() {
            let g = ui.painter().layout_no_wrap(c.to_string(), FontId::new(size * s, FontFamily::Name("mono".into())), ink);
            let baseline = g.rows.first().and_then(|r| r.glyphs.first()).map_or(0., |gl| gl.pos.y);
            let pos = p(91.2 + pitch * i as f32, base) - vec2(0., baseline);
            right = right.max(pos.x + g.size().x);
            ui.painter().galley(pos, g, ink);
        }
    }
    right
}

/// Drags a parameter: sideways for sliders, up/down for bars and numbers. Double-click resets,
/// scroll nudges, Shift is fine.
fn drag<P: Param>(ui: &mut Ui, rect: Rect, id: &str, p: &P, setter: &ParamSetter, vertical: bool, hint: &str) -> Response {
    let response = ui.interact(rect, Id::new(("drag", id)), Sense::click_and_drag());
    let drag_id = response.id.with("v");
    if response.drag_started() {
        setter.begin_set_parameter(p);
        ui.data_mut(|d| d.insert_temp(drag_id, p.unmodulated_normalized_value()));
    }
    if response.dragged() {
        let fine = if ui.input(|i| i.modifiers.shift) { 0.15 } else { 1. };
        let d = response.drag_delta();
        let span = if vertical { rect.height().max(120.) } else { rect.width() };
        let step = if vertical { -d.y } else { d.x } / span * fine;
        let v = (ui.data(|d| d.get_temp::<f32>(drag_id)).unwrap_or(0.) + step).clamp(0., 1.);
        ui.data_mut(|d| d.insert_temp(drag_id, v));
        setter.set_parameter_normalized(p, v);
    }
    if response.drag_stopped() {
        setter.end_set_parameter(p);
    }
    // A click on a slider's track jumps there.
    if !vertical && response.clicked() {
        if let Some(pos) = response.interact_pointer_pos() {
            setter.begin_set_parameter(p);
            setter.set_parameter_normalized(p, ((pos.x - rect.left()) / rect.width()).clamp(0., 1.));
            setter.end_set_parameter(p);
        }
    }
    if response.hovered() {
        let scroll = ui.input(|i| i.raw_scroll_delta.y);
        if scroll != 0. {
            let s = if ui.input(|i| i.modifiers.shift) { 0.0002 } else { 0.002 };
            setter.begin_set_parameter(p);
            setter.set_parameter_normalized(p, (p.unmodulated_normalized_value() + scroll * s).clamp(0., 1.));
            setter.end_set_parameter(p);
        }
        ui.ctx().set_cursor_icon(if vertical { CursorIcon::ResizeVertical } else { CursorIcon::ResizeHorizontal });
    }
    if response.double_clicked() {
        setter.begin_set_parameter(p);
        setter.set_parameter(p, p.default_plain_value());
        setter.end_set_parameter(p);
    }
    response.on_hover_text(hint)
}


fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

fn hz(v: f32) -> String {
    if v >= 1000. { format!("{:.2} kHz", v / 1000.) } else { format!("{v:.0} Hz") }
}

fn pct(v: f32) -> String {
    format!("{v:.0}%")
}

/// A small heading over a ruler: the name in soft tracked capitals, the value on the right.
fn head(ui: &Ui, at: At, x: f32, w: f32, y: f32, name: &str, value: &str) {
    spaced(ui, at.p(x, y), Align2::LEFT_CENTER, name, wide(9.5), INK_DIM, 2.);
    ui.painter().text(at.p(x + w, y), Align2::RIGHT_CENTER, value, bold(15.), INK);
}

/// A thin rule between the sections of the left column.
fn hair(ui: &Ui, at: At, y: f32) {
    ui.painter().rect_filled(at.r(24., y, 300., 1.5), 0, INK.gamma_multiply(0.25));
}

/// What a ruler's ticks say: steps (one tick each, some named) or a free range (named ends).
enum Ticks<'a> {
    Steps(&'a [Option<&'a str>]),
    Free(&'a str, &'a str),
}

/// A ruler: a thin track with ticks, ink up to the value, a pointer above it. Drag sideways or
/// click a tick; double-click resets, scroll nudges.
#[allow(clippy::too_many_arguments)]
fn ruler<P: Param>(ui: &mut Ui, at: At, x: f32, w: f32, y: f32, id: &str, p: &P, setter: &ParamSetter, hint: &str, ticks: &Ticks) {
    let x0 = x + 8.;
    let track = at.r(x0, y - 1., w - 16., 2.);
    let r = drag(ui, track.expand2(vec2(8., 16.)).translate(vec2(0., 6.)), id, p, setter, false, hint);
    let hot = r.hovered() || r.dragged();
    let v = p.unmodulated_normalized_value();
    let painter = ui.painter();
    let xv = track.left() + track.width() * v;
    painter.rect_filled(track, 0, INK.gamma_multiply(0.3));
    painter.rect_filled(Rect::from_min_max(pos2(track.left(), y - 1.5 + at.0.y), pos2(xv, y + 1.5 + at.0.y)), 0, INK);
    let tick = |tx: f32, top: f32, width: f32, lit: bool| {
        painter.line_segment([pos2(tx, at.0.y + y - top), pos2(tx, at.0.y + y + 4.)], Stroke::new(width, if lit { INK } else { INK.gamma_multiply(0.4) }));
    };
    match ticks {
        Ticks::Steps(names) => {
            let n = names.len().max(2) - 1;
            let picked = (v * n as f32).round() as usize;
            for (i, name) in names.iter().enumerate() {
                let tx = track.left() + track.width() * i as f32 / n as f32;
                let on = i == picked;
                tick(tx, if on { 8. } else if name.is_some() { 4. } else { 2. }, if on { 3. } else { 1.5 }, i <= picked);
                if let Some(name) = name {
                    let (font, col) = if on { (wide(10.5), INK) } else { (bold(11.5), INK_DIM) };
                    painter.text(pos2(tx, at.0.y + y + 18.), Align2::CENTER_CENTER, *name, font, col);
                }
            }
        }
        Ticks::Free(lo, hi) => {
            for i in 0..=20 {
                let f = i as f32 / 20.;
                tick(track.left() + track.width() * f, if i % 5 == 0 { 6. } else { 3. }, 1.2, f <= v);
            }
            painter.text(pos2(track.left(), at.0.y + y + 18.), Align2::LEFT_CENTER, *lo, bold(11.), INK_DIM);
            painter.text(pos2(track.right(), at.0.y + y + 18.), Align2::RIGHT_CENTER, *hi, bold(11.), INK_DIM);
        }
    }
    let s = if hot { 7.5 } else { 6. };
    let ty = at.0.y + y - 8.;
    painter.add(Shape::convex_polygon(vec![pos2(xv - s, ty - s), pos2(xv + s, ty - s), pos2(xv, ty)], INK, Stroke::NONE));
}

/// A row of joined boxes (one outline, lines between); the picked one is filled with ink.
#[allow(clippy::too_many_arguments)]
fn row(ui: &mut Ui, at: At, x: f32, y: f32, w: f32, h: f32, names: &[&str], picked: Option<usize>, id: &str, hints: &[&str]) -> Option<usize> {
    let cw = w / names.len() as f32;
    let mut clicked = None;
    for (i, name) in names.iter().enumerate() {
        let r = at.r(x + i as f32 * cw, y, cw, h);
        let resp = ui.interact(r, Id::new((id, i)), Sense::click());
        let on = picked == Some(i);
        if on {
            ui.painter().rect_filled(r, 0, INK);
        } else if resp.hovered() {
            ui.painter().rect_filled(r, 0, mix(LIME, INK, 0.12));
        }
        if i > 0 {
            ui.painter().rect_filled(Rect::from_min_size(r.left_top(), vec2(1.5, h)), 0, INK);
        }
        ui.painter().text(r.center(), Align2::CENTER_CENTER, *name, wide(12.), if on { LIME } else { INK_SOFT });
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let resp = match hints.get(i) {
            Some(t) => resp.on_hover_text(*t),
            None => resp,
        };
        if resp.clicked() {
            clicked = Some(i);
        }
    }
    ui.painter().rect_stroke(at.r(x, y, w, h).shrink(0.75), 0, Stroke::new(1.5, INK), StrokeKind::Inside);
    clicked
}

/// An on/off switch with its name before it, right edge at `right`. Returns true when clicked.
#[allow(clippy::too_many_arguments)]
fn switch(ui: &mut Ui, at: At, right: f32, cy: f32, name: &str, on: bool, id: &str, hint: &str) -> bool {
    let sw = at.r(right - 38., cy - 10., 38., 20.);
    let label = spaced(ui, pos2(sw.left() - 10., sw.center().y), Align2::RIGHT_CENTER, name, wide(10.5), INK, 1.2);
    let resp = ui.interact(sw.union(label).expand(4.), Id::new(("switch", id)), Sense::click()).on_hover_text(hint);
    let painter = ui.painter();
    if on {
        painter.rect_filled(sw, 0, INK);
        painter.rect_filled(Rect::from_min_size(pos2(sw.right() - 16., sw.top() + 3.), vec2(13., 14.)), 0, LIME);
    } else {
        if resp.hovered() {
            painter.rect_filled(sw, 0, mix(LIME, INK, 0.12));
        }
        painter.rect_stroke(sw, 0, Stroke::new(1.5, INK), StrokeKind::Inside);
        painter.rect_filled(Rect::from_min_size(pos2(sw.left() + 3., sw.top() + 3.), vec2(13., 14.)), 0, INK);
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp.clicked()
}

/// A tick box, the switch's name and a few words on what it does. The whole row clicks.
fn tick_row(ui: &mut Ui, at: At, cy: f32, name: &str, what: &str, on: bool, hint: &str) -> bool {
    let rect = at.r(20., cy - 11., 308., 22.);
    let resp = ui.interact(rect, Id::new(("tick", name)), Sense::click()).on_hover_text(hint);
    let painter = ui.painter();
    if resp.hovered() {
        painter.rect_filled(rect, 0, mix(LIME, INK, 0.07));
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let b = at.r(24., cy - 8., 16., 16.);
    if on {
        painter.rect_filled(b, 0, INK);
        painter.add(Shape::line(vec![b.min + vec2(3.5, 8.), b.min + vec2(6.5, 11.5), b.min + vec2(12.5, 4.)], Stroke::new(2., LIME)));
    } else {
        painter.rect_stroke(b, 0, Stroke::new(1.5, INK), StrokeKind::Inside);
    }
    spaced(ui, at.p(52., cy), Align2::LEFT_CENTER, name, wide(10.5), if on { INK } else { INK_SOFT }, 0.8);
    painter.text(at.p(152., cy), Align2::LEFT_CENTER, what, bold(12.), INK_DIM);
    resp.clicked()
}

/// A row of boxed choices; the picked one is filled with ink. `chamfer` cuts the bottom-right
/// corner (the tabs). Returns the index clicked.
fn choices(ui: &mut Ui, at: At, y: f32, h: f32, names: &[&str], picked: Option<usize>, font: FontId, chamfer: f32, id: &str, hints: &[&str]) -> Option<usize> {
    let gap = 6.;
    // A lone box is one of a row of three switches.
    let w = if names.len() == 1 { 96. } else { (300. - gap * (names.len() - 1) as f32) / names.len() as f32 };
    let mut clicked = None;
    for (i, name) in names.iter().enumerate() {
        let r = at.r(24. + i as f32 * (w + gap), y, w, h);
        let resp = ui.interact(r, Id::new((id, i)), Sense::click());
        let on = picked == Some(i);
        let shape = |rr: Rect| vec![rr.left_top(), rr.right_top(), pos2(rr.right(), rr.bottom() - chamfer), pos2(rr.right() - chamfer, rr.bottom()), rr.left_bottom()];
        if on {
            ui.painter().add(Shape::convex_polygon(shape(r), INK, Stroke::NONE));
        } else {
            if resp.hovered() {
                ui.painter().add(Shape::convex_polygon(shape(r), mix(LIME, INK, 0.12), Stroke::NONE));
            }
            ui.painter().add(Shape::closed_line(shape(r.shrink(0.75)), Stroke::new(1.5, INK)));
        }
        ui.painter().text(r.center(), Align2::CENTER_CENTER, *name, font.clone(), if on { LIME } else { INK_SOFT });
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let resp = match hints.get(i) {
            Some(h) => resp.on_hover_text(*h),
            None => resp,
        };
        if resp.clicked() {
            clicked = Some(i);
        }
    }
    clicked
}

fn set<P: Param>(setter: &ParamSetter, p: &P, v: P::Plain) {
    setter.begin_set_parameter(p);
    setter.set_parameter(p, v);
    setter.end_set_parameter(p);
}

fn show(ui: &mut Ui, setter: &ParamSetter, p: &PhaserParams, shared: &Shared, view: &mut View) {
    let at = At(ui.max_rect().min.to_vec2());
    let painter = ui.painter().clone();
    painter.rect_filled(at.r(0., HEAD, LAYOUT_W, BAND_TOP - HEAD), 0, LIME);

    waves(ui, at, p, shared, view);

    // ---- / MOTION (left section: layout A "Ruler", NAPKIN round 3)
    spaced(ui, at.p(24., 90.), Align2::LEFT_CENTER, "/ MOTION", wide(11.), INK, 2.2);
    let motion = p.motion.value();
    let m_idx = match motion {
        MotionParam::Free => 0,
        MotionParam::Sync => 1,
        MotionParam::Hits => 2,
    };
    if let Some(i) = choices(ui, at, 104., 34., &["FREE", "SYNC", "HITS"], Some(m_idx), wide(12.5), 8., "motion", &[
        "Free: the sweep follows an LFO at Rate",
        "Sync: the sweep goes up and back once per 2 bars (or the length you pick), locked to the host",
        "Hits: loud hits push the notches up, then they glide back down",
    ]) {
        set(setter, &p.motion, [MotionParam::Free, MotionParam::Sync, MotionParam::Hits][i]);
    }
    match motion {
        MotionParam::Free => {
            head(ui, at, 24., 300., 162., "RATE", &format!("{:.2} Hz", p.rate.value()));
            ruler(ui, at, 24., 300., 188., "rate", &p.rate, setter, "How fast the sweep goes up and back", &Ticks::Free("0.02 Hz", "5 Hz"));
        }
        MotionParam::Sync => {
            let s = p.sync.value();
            head(ui, at, 24., 300., 162., "RATE", s.label());
            // Every length gets a tick; the plain ones are named, triplets and dotted ones are short.
            let names: Vec<Option<&str>> = SyncParam::ALL.iter().map(|s| match s {
                SyncParam::Quarter => Some("1/4"),
                SyncParam::Half => Some("1/2"),
                SyncParam::Bar => Some("1"),
                SyncParam::Bars2 => Some("2"),
                SyncParam::Bars4 => Some("4"),
                _ => None,
            }).collect();
            ruler(ui, at, 24., 300., 188., "sync", &p.sync, setter, "One sweep up and back per this length, in bars (short ticks: triplet and dotted)", &Ticks::Steps(&names));
        }
        MotionParam::Hits => {
            let sens = p.sens.value();
            head(ui, at, 24., 141., 162., "SENS", &format!("{}{:.0} dB", if sens < -0.5 { "−" } else { "" }, sens.abs()));
            ruler(ui, at, 24., 141., 188., "sens", &p.sens, setter, "The level that pushes the sweep all the way: lower is more sensitive", &Ticks::Free("−48", "0"));
            head(ui, at, 183., 141., 162., "GLIDE", &format!("{:.0} ms", p.glide.value()));
            ruler(ui, at, 183., 141., 188., "glide", &p.glide, setter, "How slowly the notches glide back down after a hit", &Ticks::Free("30 ms", "2 s"));
        }
    }
    hair(ui, at, 224.);

    // ---- // STAGES: 4 | 8 | 12 and the Dual switch on one row
    spaced(ui, at.p(24., 242.), Align2::LEFT_CENTER, "// STAGES", wide(11.), INK, 2.2);
    let st = StagesParam::ALL.iter().position(|&x| x == p.stages.value());
    if let Some(i) = row(ui, at, 24., 256., 204., 30., &["4", "8", "12"], st, "stages", &[
        "4 stages: two notches, a gentle swirl",
        "8 stages: four notches (the ear test's)",
        "12 stages: six notches, deep",
    ]) {
        set(setter, &p.stages, StagesParam::ALL[i]);
    }
    let dual = p.dual.value();
    if switch(ui, at, 324., 271., "DUAL", dual, "dual", "Dual: a second chain, 2.3 times higher, mixed in: more notches, spread wider") {
        set(setter, &p.dual, !dual);
    }
    hair(ui, at, 302.);

    // ---- /// ANALOG: a tick box per switch, with what it does
    spaced(ui, at.p(24., 320.), Align2::LEFT_CENTER, "/// ANALOG", wide(11.), INK, 2.2);
    let switches: [(&str, &str, &BoolParam, &str); 3] = [
        ("IRON", "soft low saturation", &p.iron, "Iron: an input transformer. The lows saturate softly and thicken"),
        ("ROUND", "rounder, darker peaks", &p.round, "Round: a softer, darker feedback loop, so the peaks are rounder"),
        ("DARK TOP", "air above 6 kHz stays dry", &p.dark, "Dark top: the notches stop at 6 kHz and the air above stays dry"),
    ];
    for (i, (name, what, param, hint)) in switches.into_iter().enumerate() {
        let on = param.value();
        if tick_row(ui, at, 343. + i as f32 * 25., name, what, on, hint) {
            set(setter, param, !on);
        }
    }
    hair(ui, at, 412.);

    // ---- //// SPACE: two knobs, as on the band
    spaced(ui, at.p(24., 430.), Align2::LEFT_CENTER, "//// SPACE", wide(11.), INK, 2.2);
    knob(ui, at, 24., 478., "SPACE", "space", &p.space, pct(p.space.value()), setter, false, "Close reflections on the phased sound only, so it sits behind the dry. 0%: none");
    knob(ui, at, 184., 478., "ORBIT", "orbit", &p.orbit, pct(p.orbit.value()), setter, false, "The phased sound leans slowly left, then right. 0%: none");

    // ---- knob band
    painter.rect_filled(at.r(0., BAND_TOP, LAYOUT_W, BOTTOM - BAND_TOP), 0, LIME_DN);
    painter.rect_filled(at.r(0., BAND_TOP, LAYOUT_W, 3.), 0, INK);
    let mid = (BAND_TOP + BOTTOM) / 2. + 1.;
    painter.text(at.p(24., mid), Align2::LEFT_CENTER, "PHASE", wide(15.), INK);
    let out_db = nih_plug::util::gain_to_db(p.output.value());
    let xs = [150., 302., 454., 606., 758., 910., 1062.];
    knob(ui, at, xs[0], mid, "DEPTH", "depth", &p.depth, pct(p.depth.value()), setter, false, "How far the sweep goes");
    knob(ui, at, xs[1], mid, "CENTRE", "centre", &p.centre, hz(p.centre.value()), setter, false, "The middle of the sweep");
    knob(ui, at, xs[2], mid, "FEEDBACK", "feedback", &p.feedback, pct(p.feedback.value()), setter, false, "Peaks between the notches: more is sharper and more vocal");
    knob(ui, at, xs[3], mid, "DRIFT", "drift", &p.drift, pct(p.drift.value()), setter, false, "Each stage wanders a little on its own, so the notches never move quite in step. 0%: none");
    knob(ui, at, xs[4], mid, "CROSS", "cross", &p.cross, pct(p.cross.value()), setter, false, "0%: both sides sweep together. 100%: the right sweeps the opposite way");
    knob(ui, at, xs[5], mid, "MIX", "mix", &p.mix, pct(p.mix.value()), setter, false, "50%: the dry sound and the phased sound equally (the classic phaser). 100%: only the phased sound");
    knob(ui, at, xs[6], mid, "OUT", "out", &p.output, format!("{}{:.1} dB", if out_db < -0.05 { "−" } else if out_db > 0.05 { "+" } else { "" }, out_db.abs()), setter, false, "Output level");

    if p.bypass.value() {
        // Bypassed: everything below the header steps back.
        painter.rect_filled(at.r(0., HEAD, LAYOUT_W, BOTTOM - HEAD), 0, BG.gamma_multiply(0.55));
    }

    // ---- header (last, so its menu sits on top)
    painter.rect_filled(at.r(0., 0., LAYOUT_W, HEAD), 0, LIME);
    painter.rect_filled(at.r(0., HEAD - 3., LAYOUT_W, 3.), 0, INK);
    header(ui, at, setter, p, shared, view);
}

/// A black knob on the band: a 270° ring (lit part in ink, from the top when it goes both ways)
/// with a pointer, then the label and value beside it. Drag up or down anywhere on it.
#[allow(clippy::too_many_arguments)]
fn knob<P: Param>(ui: &mut Ui, at: At, x: f32, mid: f32, label: &str, id: &str, p: &P, value: String, setter: &ParamSetter, both_ways: bool, hint: &str) {
    let rect = at.r(x - 4., mid - 28., 150., 56.);
    let r = drag(ui, rect, id, p, setter, true, &format!("{hint} (drag up or down, double-click resets)"));
    let hot = r.hovered() || r.dragged();
    let v = p.unmodulated_normalized_value();
    let c = at.p(x + 23., mid);
    let rad = 20.;
    let pi = std::f32::consts::PI;
    let a0 = -225f32.to_radians();
    let arc = |from: f32, to: f32| -> Vec<Pos2> {
        let (from, to) = if to < from { (to, from) } else { (from, to) };
        let n = ((to - from) / 0.06).ceil().max(2.) as usize;
        (0..=n).map(|i| {
            let a = from + (to - from) * i as f32 / n as f32;
            c + vec2(a.cos(), a.sin()) * rad
        }).collect()
    };
    let painter = ui.painter();
    painter.add(Shape::line(arc(a0, a0 + 1.5 * pi), Stroke::new(3.5, RING)));
    let a1 = a0 + v * 1.5 * pi;
    let from = if both_ways { -pi / 2. } else { a0 };
    if (a1 - from).abs() > 0.01 {
        painter.add(Shape::line(arc(from, a1), Stroke::new(3.5, INK)));
    }
    if both_ways {
        painter.line_segment([c + vec2(0., -rad - 5.), c + vec2(0., -rad - 1.)], Stroke::new(2., INK));
    }
    painter.line_segment([c, c + vec2(a1.cos(), a1.sin()) * rad], Stroke::new(if hot { 3.4 } else { 3. }, INK));
    spaced(ui, at.p(x + 56., mid - 10.), Align2::LEFT_CENTER, label, wide(9.), INK, 1.6);
    ui.painter().text(at.p(x + 56., mid + 9.), Align2::LEFT_CENTER, value, bold(17.), INK);
}

/// Waves: the phaser's response (as the engine mixes it at Mix 50 %) as ridges in depth. The
/// front ridge is now; each one behind is a moment further back, up to SPAN_S. Across is
/// frequency (log), up is level: the valleys are the notches. Left side solid, right side dashed
/// (on every third ridge, so it stays readable). The ridge a host bar starts on is drawn heavier.
fn waves(ui: &mut Ui, at: At, p: &PhaserParams, shared: &Shared, view: &mut View) {
    let written = shared.read(&mut view.l, &mut view.r, &mut view.env);
    let frame = at.r(MAP[0], MAP[1], MAP[2], MAP[3]);
    let c = 22.;
    // grid
    let grid = Stroke::new(1., mix(LIME, INK, 0.13));
    let mut gx = frame.left();
    while gx <= frame.right() {
        let top = frame.top() + (c - (gx - frame.left())).max(0.);
        let bot = frame.bottom() - (gx - (frame.right() - c)).max(0.);
        ui.painter().line_segment([pos2(gx, top), pos2(gx, bot)], grid);
        gx += 32.;
    }
    let mut gy = frame.top() + 16.;
    while gy < frame.bottom() {
        let l = frame.left() + (c - (gy - frame.top())).max(0.);
        let r = frame.right() - (gy - (frame.bottom() - c)).max(0.);
        ui.painter().line_segment([pos2(l, gy), pos2(r, gy)], grid);
        gy += 32.;
    }

    let sr = f32::from_bits(shared.sample_rate.load(Relaxed)).max(8_000.);
    let g = p.feedback.value() / 100.;
    let n = p.stages.value().count();
    let dual = p.dual.value();
    let dark = p.dark.value();
    let with = (g.to_bits(), n, dual, sr.to_bits(), dark);
    if view.drawn_with != with {
        view.drawn_with = with;
        for r in view.ridges.iter_mut() {
            r.0 = u64::MAX;
        }
    }
    let freqs: [f32; RIDGE_PTS] = std::array::from_fn(|i| F0 * (F1 / F0).powf(i as f32 / (RIDGE_PTS - 1) as f32));
    let level = |fc: &[f32], out: &mut [f32; RIDGE_PTS]| {
        for (o, &f) in out.iter_mut().zip(freqs.iter()) {
            let db = 20. * (response(f, fc, n, dual, g, 1., 1., sr, dark) + 1e-6).log10();
            *o = ((db + 36.) / 42.).clamp(0., 1.);
        }
    };

    // Which history point each ridge shows: the front one the newest; the others on a grid of
    // `stride` points that stays put as points arrive, so they can be kept.
    let newest = written.saturating_sub(1);
    let stride = ((SPAN_S * sr / MOTION_STEP as f32) / (RIDGES - 1) as f32).round().max(1.) as u64;
    let snap = newest / stride * stride;
    let index = |abs: u64| -> Option<usize> {
        let back = newest.checked_sub(abs)?;
        (abs < written && back < MOTION as u64).then(|| MOTION - 1 - back as usize)
    };
    let mut front = [[0f32; RIDGE_PTS]; 2];
    if let Some(i) = index(newest) {
        level(&view.l[i * FC..(i + 1) * FC], &mut front[0]);
        level(&view.r[i * FC..(i + 1) * FC], &mut front[1]);
    }
    let slots = view.ridges.len() as u64;
    let mut shown: Vec<Option<(u64, usize)>> = vec![None; RIDGES];
    for (j, s) in shown.iter_mut().enumerate().skip(1) {
        let Some(abs) = snap.checked_sub((j as u64 - 1) * stride).filter(|&a| a != newest || j > 1) else { continue };
        let Some(i) = index(abs) else { continue };
        let slot = ((abs / stride) % slots) as usize;
        if view.ridges[slot].0 != abs {
            let mut lv = [[0f32; RIDGE_PTS]; 2];
            level(&view.l[i * FC..(i + 1) * FC], &mut lv[0]);
            level(&view.r[i * FC..(i + 1) * FC], &mut lv[1]);
            view.ridges[slot] = (abs, Box::new(lv));
        }
        *s = Some((abs, slot));
    }

    // The host's bars: the ridge each bar starts on.
    let beat_now = f64::from_bits(shared.beat.load(Relaxed));
    let tempo = f32::from_bits(shared.tempo.load(Relaxed));
    let beat_of = |abs: u64| beat_now - ((newest - abs.min(newest)) as f64 * MOTION_STEP as f64 / sr as f64) * tempo as f64 / 60.;

    let x0 = frame.left() + 40.;
    let x1 = frame.right() - 40.;
    let base = frame.bottom() - 46.;
    let painter = ui.painter().clone();
    for j in (0..RIDGES).rev() {
        let (lv, abs): (&[[f32; RIDGE_PTS]; 2], u64) = if j == 0 {
            (&front, newest)
        } else {
            match shown[j] {
                Some((abs, slot)) => (&view.ridges[slot].1, abs),
                None => continue,
            }
        };
        let q = j as f32 / (RIDGES - 1) as f32;
        let yb = base - q * DEPTH;
        let (xa, xb) = (x0 + q * SKEW * 0.5, x1 - q * SKEW * 0.5);
        let amp = AMP * (1. - q * 0.45);
        let pts = |side: usize| -> Vec<Pos2> { (0..RIDGE_PTS).map(|i| pos2(xa + i as f32 / (RIDGE_PTS - 1) as f32 * (xb - xa), yb - lv[side][i] * amp)).collect() };
        let l = pts(0);
        // The sheet under the ridge, so it hides the ones behind.
        let mut mesh = Mesh::default();
        for (i, pt) in l.iter().enumerate() {
            mesh.colored_vertex(*pt, LIME);
            mesh.colored_vertex(pos2(pt.x, yb + 4.), LIME);
            if i > 0 {
                let k = (2 * i) as u32;
                mesh.add_triangle(k - 2, k - 1, k);
                mesh.add_triangle(k - 1, k + 1, k);
            }
        }
        painter.add(Shape::mesh(mesh));
        let bar = j > 0 && beat_now.is_finite() && {
            let older = abs.saturating_sub(stride);
            (beat_of(abs) / 4.).floor() != (beat_of(older) / 4.).floor()
        };
        let op = 0.25 + 0.75 * (1. - q);
        let lw = if j == 0 { 3. } else if bar { 2.2 } else { 1.3 * (1. - q * 0.4) };
        painter.add(Shape::line(l.clone(), Stroke::new(lw, INK.gamma_multiply(if bar { 1. } else { op }))));
        if j % 3 == 0 {
            painter.extend(Shape::dashed_line(&pts(1), Stroke::new(if j == 0 { 1.6 } else { 0.8 }, INK.gamma_multiply(op * 0.55)), 3., 3.));
        }
    }

    // HITS: the input's envelope over the last SPAN_S, under the tag, newest at the right.
    if p.motion.value() == MotionParam::Hits {
        let fl = frame.top() + 46.;
        let back = (SPAN_S * sr / MOTION_STEP as f32) as usize;
        let w = 160.;
        let pts: Vec<Pos2> = (0..=back).map(|k| {
            let i = MOTION - 1 - back + k;
            pos2(frame.right() - 26. - w + k as f32 / back as f32 * w, fl - view.env[i] * 12.)
        }).collect();
        for s in pts.windows(2) {
            painter.add(Shape::convex_polygon(vec![s[0], s[1], pos2(s[1].x, fl), pos2(s[0].x, fl)], INK_DIM, Stroke::NONE));
        }
        painter.line_segment([pos2(frame.right() - 26. - w, fl), pos2(frame.right() - 26., fl)], Stroke::new(1., INK));
        spaced(ui, pos2(frame.right() - 32. - w, fl - 5.), Align2::RIGHT_CENTER, "HITS", bold(9.), INK_DIM, 1.);
    }

    // frequency under the front ridge, and its stages' ticks
    for f in [100f32, 1_000., 10_000.] {
        let x = x0 + (f / F0).ln() / (F1 / F0).ln() * (x1 - x0);
        ui.painter().text(pos2(x, base + 24.), Align2::CENTER_CENTER, ["100", "1k", "10k"][(f > 150.) as usize + (f > 1500.) as usize], bold(11.), INK);
    }
    if let Some(i) = index(newest) {
        let fc = &view.l[i * FC..(i + 1) * FC];
        for &f in &fc[..if dual { 2 * n } else { n }] {
            let x = x0 + (f.clamp(F0, F1) / F0).ln() / (F1 / F0).ln() * (x1 - x0);
            ui.painter().line_segment([pos2(x, base + 5.), pos2(x, base + 12.)], Stroke::new(2., INK));
        }
    }

    let tag = match p.motion.value() {
        MotionParam::Free => format!("FREE · {:.2} HZ", p.rate.value()),
        MotionParam::Sync => format!("SYNC · {} · {:.0} BPM", p.sync.value().label(), tempo),
        MotionParam::Hits => format!("HITS · GLIDE {:.0} MS", p.glide.value()),
    };
    let tag = if p.dual.value() { format!("{tag} · DUAL") } else { tag };
    spaced(ui, pos2(frame.right() - 26., frame.top() + 15.), Align2::RIGHT_CENTER, &tag, wide(10.), INK, 2.);
    // The sweep now: the first chain's stages' middle (log mean), each side.
    let mid_of = |h: &[f32]| {
        let fc = &h[(MOTION - 1) * FC..(MOTION - 1) * FC + n];
        (fc.iter().map(|f| f.max(1.).ln()).sum::<f32>() / n as f32).exp()
    };
    let now = format!("L {}  ·  R {}", hz(mid_of(&view.l)).to_uppercase(), hz(mid_of(&view.r)).to_uppercase());
    spaced(ui, pos2(frame.left() + 34., frame.top() + 15.), Align2::LEFT_CENTER, &now, bold(10.5), INK_DIM, 1.2);
    spaced(ui, pos2(frame.left() + 34., frame.top() + 33.), Align2::LEFT_CENTER, "NOW IN FRONT  ·  R DASHED  ·  BARS HEAVIER", bold(9.), INK_DIM, 1.);

    cham_stroke(ui, frame, c, Stroke::new(1.5, INK));
}

// ---------------------------------------------------------------- header

/// A chamfered square icon button, ink outline; filled ink when hovered.
fn icon_button(ui: &Ui, rect: Rect, id: &str) -> (Response, Color32) {
    let r = ui.interact(rect, Id::new(id), Sense::click());
    let hot = r.hovered() || r.is_pointer_button_down_on();
    if hot {
        cham_fill(ui, rect, 8., INK);
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    } else {
        cham_stroke(ui, rect, 8., Stroke::new(1.5, INK));
    }
    (r, if hot { LIME } else { INK })
}

/// BYPASS: a chamfered box; filled ink while bypassed (as ODD DIODE).
fn bypass(ui: &Ui, at: At, setter: &ParamSetter, p: &PhaserParams) {
    let on = p.bypass.value();
    let b = at.r(BYPASS_X, 12., 96., 36.);
    let r = ui.interact(b, Id::new("bypass"), Sense::click());
    let hot = r.hovered();
    if hot {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if on {
        cham_fill(ui, b, 8., INK);
    } else if hot {
        cham_fill(ui, b, 8., mix(LIME, INK, 0.15));
        cham_stroke(ui, b, 8., Stroke::new(1.5, INK));
    } else {
        cham_stroke(ui, b, 8., Stroke::new(1.5, INK));
    }
    spaced(ui, b.center(), Align2::CENTER_CENTER, "BYPASS", bold(12.), if on { LIME } else { INK }, 1.4);
    if r.on_hover_text(if on { "Bypassed: click to hear PHASER again" } else { "Bypass: hear the dry sound" }).clicked() {
        set(setter, &p.bypass, !on);
    }
}

fn floppy(ui: &Ui, c: Pos2, ink: Color32) {
    let s = Stroke::new(1.6, ink);
    let p = |x: f32, y: f32| c + vec2(x, y);
    ui.painter().add(Shape::line(vec![p(-7., -7.), p(4., -7.), p(7., -4.), p(7., 7.), p(-7., 7.), p(-7., -7.)], s));
    ui.painter().add(Shape::line(vec![p(-4., -7.), p(-4., -2.), p(3., -2.), p(3., -7.)], s));
}

fn die(ui: &Ui, c: Pos2, ink: Color32) {
    for (x, y) in [(-4., -4.), (4., -4.), (0., 0.), (-4., 4.), (4., 4.)] {
        ui.painter().circle_filled(c + vec2(x, y), 1.8, ink);
    }
}

fn header(ui: &mut Ui, at: At, setter: &ParamSetter, p: &PhaserParams, shared: &Shared, view: &mut View) {
    let title = ui.painter().text(at.p(24., HEAD / 2.), Align2::LEFT_CENTER, "PHASER.", wide(30.), INK);
    // A hairline, then the SpaceKidLabs logo in ink, as in ODD DIODE, GENDY, FAX, ALIAS and BIRD (logo pick A).
    let (cy, rule) = (HEAD / 2., title.max.x + 12.);
    ui.painter().line_segment([pos2(rule, at.p(0., cy - 14.).y), pos2(rule, at.p(0., cy + 14.).y)], Stroke::new(1., INK.gamma_multiply(0.45)));
    spacekidlabs(ui, pos2(rule + 11., at.p(0., cy).y), 0.38, INK);

    // The host tempo: what SYNC follows.
    let tempo = f32::from_bits(shared.tempo.load(Relaxed));
    let r = spaced(ui, at.p(HOST_X, HEAD / 2. - 3.), Align2::LEFT_CENTER, "HOST", bold(12.), INK_SOFT, 1.4);
    let r2 = spaced(ui, pos2(r.right() + 14., r.center().y), Align2::LEFT_CENTER, &format!("{tempo:.0} BPM"), bold(12.), INK, 1.4);
    ui.painter().rect_filled(Rect::from_min_size(pos2(r2.left(), r2.bottom() + 3.), vec2(r2.width(), 3.)), 0, INK);

    let name = p.preset.read().map(|n| n.clone()).unwrap_or_default();
    let clean = name.trim_end_matches('*').to_string();
    let dirty = view.loaded.as_ref().is_some_and(|q| differs(q, &presets::capture(p)));
    let shown = if clean.is_empty() { "(NO PRESET)".to_string() } else if dirty { format!("{} *", clean.to_uppercase()) } else { clean.to_uppercase() };

    // ‹ PRESET → on a thick underline.
    let box_r = at.r(PRESET_X, 12., 260., 34.);
    ui.painter().rect_filled(Rect::from_min_size(box_r.left_bottom(), vec2(box_r.width(), 3.)), 0, INK);
    let prev = ui.interact(Rect::from_min_size(box_r.min, vec2(34., box_r.height())), Id::new("prev"), Sense::click());
    let next = ui.interact(Rect::from_min_size(box_r.right_top() - vec2(34., 0.), vec2(34., box_r.height())), Id::new("next"), Sense::click());
    let mid = ui.interact(box_r.shrink2(vec2(34., 0.)), Id::new("preset"), Sense::click());
    for (i, r) in [&prev, &next].into_iter().enumerate() {
        if r.hovered() {
            ui.painter().rect_filled(r.rect.shrink2(vec2(4., 6.)), 0, mix(LIME, INK, 0.15));
        }
        // ‹ back, → next (drawn: the arrow is not in the font's latin subset).
        let c = r.rect.center();
        let s = Stroke::new(2., INK);
        if i == 0 {
            ui.painter().add(Shape::line(vec![c + vec2(2., -5.), c + vec2(-3., 0.), c + vec2(2., 5.)], s));
        } else {
            ui.painter().line_segment([c + vec2(-6., 0.), c + vec2(6., 0.)], s);
            ui.painter().add(Shape::line(vec![c + vec2(1., -5.), c + vec2(6., 0.), c + vec2(1., 5.)], s));
        }
    }
    ui.painter().text(box_r.center(), Align2::CENTER_CENTER, &shown, wide(15.), if mid.hovered() { INK_SOFT } else { INK });
    if mid.hovered() || prev.hovered() || next.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let names: Vec<String> = FACTORY.iter().map(|q| q.name.to_string()).chain(view.library.entries.iter().map(|e| e.name.clone())).collect();
    let idx = names.iter().position(|n| *n == clean);
    let step = |d: isize| (idx.map_or(if d > 0 { -1 } else { 0 }, |i| i as isize) + d).rem_euclid(names.len() as isize) as usize;
    if prev.clicked() {
        load(setter, p, view, step(-1));
    }
    if next.clicked() {
        load(setter, p, view, step(1));
    }
    if mid.clicked() {
        view.library.refresh();
        view.popup = if matches!(view.popup, Popup::Menu) { Popup::None } else { Popup::Menu };
    }
    let save = at.r(1088., 12., 36., 36.);
    let (r, ink) = icon_button(ui, save, "save");
    if r.on_hover_text("Save preset").clicked() {
        view.popup = Popup::Save(if FACTORY.iter().any(|q| q.name == clean) { String::new() } else { clean.clone() });
    }
    floppy(ui, save.center(), ink);
    let dice = at.r(1140., 12., 36., 36.);
    let (r, ink) = icon_button(ui, dice, "random");
    if r.on_hover_text("Random: new motion, sweep, feedback, stages, drift, cross, analog and space (Mix and Out stay)").clicked() {
        random(setter, p, view);
    }
    die(ui, dice.center(), ink);
    bypass(ui, at, setter, p);

    let ctx = ui.ctx().clone();
    match &mut view.popup {
        Popup::None => {}
        Popup::Menu => {
            let mut pick = None;
            let area = Area::new(Id::new("preset_menu")).order(Order::Foreground).fixed_pos(box_r.left_bottom() + vec2(0., 4.)).show(&ctx, |ui| {
                Frame::NONE.fill(BG).stroke(Stroke::new(1.5, LIME)).inner_margin(12.).show(ui, |ui| {
                    ui.set_width(box_r.width() - 24.);
                    ScrollArea::vertical().max_height(420.).show(ui, |ui| {
                        ui.label(RichText::new("FACTORY").size(10.).color(DIM));
                        for (i, n) in names.iter().enumerate() {
                            if i == FACTORY.len() {
                                ui.separator();
                                ui.label(RichText::new("YOURS").size(10.).color(DIM));
                            }
                            let r = ui.add(Label::new(RichText::new(n.to_uppercase()).size(13.).color(if Some(i) == idx { LIME } else { CREAM })).sense(Sense::click()));
                            if r.hovered() {
                                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                            }
                            if r.clicked() {
                                pick = Some(i);
                            }
                        }
                    });
                });
            });
            if let Some(i) = pick {
                load(setter, p, view, i);
                view.popup = Popup::None;
            } else if area.response.clicked_elsewhere() && !mid.clicked() {
                view.popup = Popup::None;
            }
        }
        Popup::Save(text) => {
            let mut done = None;
            Area::new(Id::new("preset-save")).order(Order::Foreground).fixed_pos(at.p(700., 56.)).show(&ctx, |ui| {
                Frame::NONE.fill(BG).stroke(Stroke::new(1.5, LIME)).inner_margin(12.).show(ui, |ui| {
                    ui.set_width(300.);
                    ui.label(RichText::new("SAVE PRESET").size(13.).color(LIME));
                    let edit = ui.add(TextEdit::singleline(text).hint_text("Name").desired_width(276.));
                    edit.request_focus();
                    ui.horizontal(|ui| {
                        if ui.button("Save").clicked() || ui.input(|i| i.key_pressed(Key::Enter)) {
                            done = Some(true);
                        }
                        if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                            done = Some(false);
                        }
                    });
                });
            });
            if let Some(save) = done {
                let name = text.trim().to_string();
                if save && !name.is_empty() {
                    let q = presets::capture(p);
                    if let Some(i) = view.library.save(&name, &q) {
                        let saved = view.library.entries[i].name.clone();
                        if let Ok(mut n) = p.preset.write() {
                            *n = saved;
                        }
                        view.loaded = Some(q);
                    }
                }
                view.popup = Popup::None;
            }
        }
    }
}

fn differs(a: &Preset, b: &Preset) -> bool {
    let close = |x: f32, y: f32, e: f32| (x - y).abs() <= e;
    a.motion != b.motion
        || a.sync != b.sync
        || a.stages != b.stages
        || a.dual != b.dual
        || a.iron != b.iron
        || a.round != b.round
        || a.dark != b.dark
        || !close(a.rate, b.rate, 0.005)
        || !close(a.centre, b.centre, 0.5)
        || [(a.depth, b.depth), (a.feedback, b.feedback), (a.drift, b.drift), (a.cross, b.cross), (a.sens, b.sens), (a.glide, b.glide), (a.mix, b.mix), (a.output_db, b.output_db), (a.space, b.space), (a.orbit, b.orbit)].iter().any(|&(x, y)| !close(x, y, 0.05))
}

/// Loads entry `i` of the menu (factory first, then the user's).
fn load(setter: &ParamSetter, p: &PhaserParams, view: &mut View, i: usize) {
    let (name, q) = if i < FACTORY.len() {
        (FACTORY[i].name.to_string(), FACTORY[i].clone())
    } else if let Some(e) = view.library.entries.get(i - FACTORY.len()) {
        (e.name.clone(), e.preset.clone())
    } else {
        return;
    };
    presets::apply(setter, p, &q);
    if let Ok(mut n) = p.preset.write() {
        *n = name;
    }
    view.loaded = Some(q);
}

/// New motion, sweep, feedback, stages, drift, cross, analog and space; Mix and Out stay.
fn random(setter: &ParamSetter, p: &PhaserParams, view: &mut View) {
    let r = &mut view.rng;
    let motion = (r.uniform() * 3.) as u8 % 3;
    let q = Preset {
        name: "",
        motion,
        rate: 0.04 * 10f32.powf(r.uniform()),
        sync: [1u8, 4, 6, 7, 7, 7, 8][(r.uniform() * 7.) as usize % 7],
        depth: r.range(45., 95.),
        centre: 350. * 6f32.powf(r.uniform()),
        feedback: r.range(10., 80.),
        stages: [4u8, 8, 8, 12][(r.uniform() * 4.) as usize % 4],
        dual: r.chance(0.3),
        drift: r.range(0., 90.),
        cross: [0., 30., 50., 100., 100.][(r.uniform() * 5.) as usize % 5],
        sens: r.range(-18., -3.),
        glide: r.range(150., 900.),
        space: [0., 0., 30., 50., 80.][(r.uniform() * 5.) as usize % 5],
        orbit: [0., 0., 30., 50., 100.][(r.uniform() * 5.) as usize % 5],
        iron: r.chance(0.5),
        round: r.chance(0.5),
        dark: r.chance(0.5),
        mix: p.mix.value(),
        output_db: nih_plug::util::gain_to_db(p.output.value()),
    };
    presets::apply(setter, p, &q);
    if let Ok(mut n) = p.preset.write() {
        *n = "Random".into();
    }
    view.loaded = Some(q);
}

// ---------------------------------------------------------------- window size


pub fn zoom_for(window_width: u32) -> f32 {
    (window_width as f32).clamp(MIN_WIDTH, MAX_WIDTH) / LAYOUT_W
}

pub fn window_size_for(width: f32) -> (u32, u32) {
    let width = width.clamp(MIN_WIDTH, MAX_WIDTH);
    (width.round() as u32, (width * 640. / LAYOUT_W).round() as u32)
}
/// A grip in the bottom-right corner. Dragging shows the new size; letting go asks the host.
fn resize_corner(ctx: &Context, state: &EguiState) {
    let size = 18.;
    let screen = ctx.screen_rect();
    let corner = Rect::from_min_size(screen.max - vec2(size, size), vec2(size, size));
    let zoom = ctx.pixels_per_point() / ctx.native_pixels_per_point().unwrap_or(1.);
    Area::new(Id::new("resize_corner")).order(Order::Foreground).fixed_pos(screen.min).show(ctx, |ui| {
        let response = ui.interact(corner, Id::new("resize_grip"), Sense::drag());
        let grab = Id::new("resize_grab");
        let mut wanted = None;
        if let Some(pointer) = response.interact_pointer_pos() {
            let pixels = pointer.x * zoom;
            if response.drag_started() {
                let offset = state.size().0 as f32 - pixels;
                ctx.data_mut(|d| d.insert_temp(grab, offset));
            }
            let offset = ctx.data(|d| d.get_temp::<f32>(grab)).unwrap_or_default();
            wanted = Some(window_size_for(pixels + offset));
        }
        let painter = ui.painter();
        if let Some((w, h)) = wanted.filter(|_| response.dragged()) {
            let outline = Rect::from_min_size(screen.min, vec2(w as f32, h as f32) / zoom);
            painter.rect_stroke(outline.shrink(1.), 4, Stroke::new(1.5, LIME), StrokeKind::Inside);
            let label = format!("{w} × {h}  ·  {:.0}%", zoom_for(w) * 100.);
            let at = outline.max.min(screen.max) - vec2(28., 28.);
            let text = painter.layout_no_wrap(label, FontId::monospace(12.), CREAM);
            let back = Rect::from_min_size(at - text.size(), text.size()).expand(6.);
            painter.rect_filled(back, 0, BG);
            painter.rect_stroke(back, 0, Stroke::new(1., LIME), StrokeKind::Inside);
            painter.galley(back.min + vec2(6., 6.), text, CREAM);
        }
        if response.drag_stopped() {
            if let Some(wanted) = wanted.filter(|&w| w != state.size()) {
                state.set_requested_size(wanted);
            }
        }
        if response.hovered() || response.dragged() {
            ctx.set_cursor_icon(CursorIcon::ResizeNwSe);
        }
        let color = if response.hovered() || response.dragged() { LIME } else { INK_DIM };
        for i in 1..=3 {
            let d = i as f32 * 4.;
            painter.line_segment([corner.max - vec2(d + 3., 3.), corner.max - vec2(3., d + 3.)], Stroke::new(1.2, color));
        }
    });
}
