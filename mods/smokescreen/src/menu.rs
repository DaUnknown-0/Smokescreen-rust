//! The settings menu (F3) and the status line in the game window. Both are canvases over everything: the public pass only redraws the
//! cameras of the game, so they never appear in it. The finished picture ("copy", outside of rounds) does contain them, hence:
//!   - while the menu is open the public picture is made by the pass everywhere (`runner::ONLY_FOR_MENU`),
//!   - the status line is only there while that is the case anyway,
//!   - a taken picture of a frame in which one of them stood is not used (`drawn`).
//! `content` says what stands where, `View` keeps the objects for it and changes only what is different.
use crate::controller::{self, ACTIVE, OUTPUT, PAUSED, STILL, STREAMER_MODE};
use crate::obs_setup::{self, Report, Target};
use crate::runner::{Mode, ONLY_FOR_MENU};
use crate::settings::{self, key_name, settings, Activation};
use crate::stream_output::StreamOutput;
use crate::stream_window::{self, Path};
use crate::{patch_notes, preview};
use common::{modal, ui};
use game::*;
use il2::prelude::*;
use std::sync::Arc;

const TITLE: &str = concat!("Unknown's Smokescreen v", include_str!("../version.txt")).trim_ascii_end();
const TEXT: Color = Color::rgb(0.9, 0.92, 0.95);
const SMALL: Color = Color::rgb(0.62, 0.66, 0.72);
const GREEN: Color = Color::rgb(0.45, 0.86, 0.5);
const YELLOW: Color = Color::rgb(1.0, 0.82, 0.4);
const RED: Color = Color::rgb(1.0, 0.5, 0.45);
const ORANGE: Color = Color::rgb(1.0, 0.6, 0.4);
const GREY: Color = Color::rgb(0.75, 0.78, 0.82);
const BODY: Color = Color::new(0.08, 0.09, 0.11, 0.94);
const STILL_FIELD: Color = Color::rgb(0x20 as f32 / 255.0, 0x24 as f32 / 255.0, 0x28 as f32 / 255.0);
const STILL_TEXT: Color = Color::rgb(0x9A as f32 / 255.0, 0xA3 as f32 / 255.0, 0xAD as f32 / 255.0);
const STATUS: Color = Color::rgb(0.8, 0.83, 0.88);

// ---- what stands in the menu -------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Does { Obs, Fill, Activation, Pause, StatusLine, Sounds, ShowWindow }
#[derive(Clone, PartialEq, Debug)]
enum Kind { Field(Color), Label { size: f32, bold: bool, middle: bool }, Button(Does, bool), Picture }
#[derive(Clone, PartialEq, Debug)]
struct Widget { at: [f32; 4], kind: Kind, text: String, color: Color }

/// The state of the mod as the menu tells it
struct Facts {
    state: String, state_color: Color, word: Option<&'static str>, ratio: f32, report: Option<Arc<Report>>, busy: bool, activation: Activation, streamer: bool,
    pause_key: String, menu_key: String, paused: bool, status_line: bool, muted: bool, output: bool, path: String, cost: Option<f64>,
}
const WIDTH: f32 = 640.0;
const PAD: f32 = 22.0;
const ROW: f32 = 48.0;
/// Estimated, as the C# mod did: letters per line at 596 units
fn height(text: &str, per_line: usize, line: f32) -> f32 { (text.encode_utf16().count().div_ceil(per_line)).max(1) as f32 * line }
fn on(b: bool) -> &'static str { if b { "on" } else { "off" } }

/// Height of the panel and everything in it, from its upper left corner.
fn content(f: &Facts) -> (f32, Vec<Widget>) {
    let mut all = Vec::new();
    let (w, preview_w) = (WIDTH - PAD * 2.0, 320.0);
    let preview_h = preview_w * f.ratio;
    let mut y = PAD;
    let label = |x: f32, y: f32, w: f32, h: f32, size: f32, bold: bool, color: Color, text: &str| Widget { at: [x, y, w, h], kind: Kind::Label { size, bold, middle: false }, text: text.into(), color };
    let button = |y: f32, does: Does, on: bool, text: &str| Widget { at: [PAD, y, w, ROW - 8.0], kind: Kind::Button(does, on), text: text.into(), color: TEXT };
    all.push(label(PAD, y, w, 40.0, 26.0, true, TEXT, TITLE));
    y += 44.0;

    // What the stream window shows right now, and why
    all.push(Widget { at: [PAD, y, preview_w, preview_h], kind: Kind::Field(STILL_FIELD), text: String::new(), color: STILL_FIELD });
    all.push(match f.word {
        Some(word) => Widget { at: [PAD, y, preview_w, preview_h], kind: Kind::Label { size: 18.0, bold: false, middle: true }, text: word.into(), color: STILL_TEXT },
        None => Widget { at: [PAD, y, preview_w, preview_h], kind: Kind::Picture, text: String::new(), color: Color::WHITE },
    });
    let (side, side_w) = (PAD + preview_w + 16.0, w - preview_w - 16.0);
    all.push(label(side, y, side_w, 26.0, 16.0, false, SMALL, "Stream window"));
    all.push(label(side, y + 26.0, side_w, preview_h - 26.0, 20.0, false, f.state_color, &f.state));
    y += preview_h + 12.0;

    all.push(button(y, Does::Obs, true, if f.busy { "Stop waiting for OBS" } else { "Add to OBS" }));
    y += ROW;
    if let Some(r) = &f.report {
        let h = height(&r.head, 58, 25.0);
        let color = match r.state { obs_setup::State::Done => GREEN, obs_setup::State::Failed => RED, obs_setup::State::Waiting => YELLOW };
        all.push(label(PAD, y, w, h + 8.0, 18.0, true, color, &r.head)); // a little higher than the line, for the letters that hang down
        y += h;
        for l in &r.lines {
            let h = height(l, 68, 22.0);
            all.push(label(PAD, y, w, h + 8.0, 16.0, false, if l.starts_with("CAREFUL") { ORANGE } else { Color::rgb(0.86, 0.88, 0.92) }, l));
            y += h;
        }
        y += 12.0;
        if r.can_fill && !f.busy { all.push(button(y, Does::Fill, true, "Make it fill the whole scene")); y += ROW; }
    }
    let activation = match f.activation { Activation::StreamerMode => format!("Activation: with Streamer Mode (Streamer Mode is {})", on(f.streamer)), Activation::Always => "Activation: always".into(), Activation::Off => "Activation: off".into() };
    for (does, can, text) in [
        (Does::Activation, true, activation),
        (Does::Pause, true, format!("Pause stream ({}): {}", f.pause_key, if f.paused { "paused" } else { "no" })),
        (Does::StatusLine, true, format!("Status line in game window: {}", on(f.status_line))),
        (Does::Sounds, true, format!("Mute private sounds while streaming: {}", on(f.muted))),
        (Does::ShowWindow, f.output, "Show stream window (5 s, to pick it in OBS)".into()),
    ] { all.push(button(y, does, can, &text)); y += ROW; }
    all.push(label(PAD, y, w, ROW, 20.0, false, TEXT, &format!("Output: {}", f.path)));
    y += ROW;
    all.push(label(PAD, y, w, ROW, 20.0, false, TEXT, &format!("Public view cost: {}", f.cost.map_or("none".into(), |ms| format!("{ms:.2} ms per frame")))));
    y += ROW;
    for (down, text) in [(0.0, "By hand: OBS > Window Capture > \"Smokescreen Stream\","), (22.0, "Window Match Priority: \"Window title must match\"."), (48.0, &format!("{} or Esc closes this menu.", f.menu_key))] {
        all.push(label(PAD, y + down, w, 24.0, 16.0, false, SMALL, text));
    }
    (y + 78.0 + PAD, all)
}

/// Short state for the status line: live, paused, fallback, still image (reason), off.
fn state_text(active: bool, paused: bool, still: Option<&str>, output: Option<(Path, bool, &str)>) -> String {
    match (active, output) {
        (false, _) => "off".into(),
        _ if paused => "paused".into(),
        (_, None) => "still image (no stream window)".into(),
        (_, Some((path, waits, reason))) => match (still, path) {
            (Some(why), _) => format!("still image ({why})"),
            (None, Path::Still) => format!("still image ({reason})"),
            _ if waits => "still image (waiting for frame)".into(),
            (None, Path::Gpu) => "live".into(),
            (None, Path::Memory) => "fallback".into(),
        },
    }
}
fn told(o: &StreamOutput) -> (Path, bool, &str) { (o.path(), o.showing_still(), o.reason()) }
fn state_now() -> String { let o = OUTPUT.borrow(); state_text(ACTIVE.get(), PAUSED.get(), STILL.borrow().as_deref(), o.as_ref().map(told)) }
fn facts() -> Facts {
    let state = state_now();
    let o = OUTPUT.borrow();
    let (active, paused, all) = (ACTIVE.get(), PAUSED.get(), settings());
    let still = o.as_ref().is_none_or(|o| o.showing_still()) || STILL.borrow().is_some();
    let running = active && o.is_some();
    Facts {
        state, state_color: if !active || paused { GREY } else if still { YELLOW } else { GREEN },
        word: if !running { Some("Stream window off") } else if paused { Some(stream_window::PAUSED_TEXT) } else if still || preview::picture().is_none() { Some(stream_window::WAIT_TEXT) } else { None },
        ratio: preview::ratio(), report: obs_setup::current(), busy: obs_setup::busy(), activation: settings::activation(), streamer: STREAMER_MODE.get(), pause_key: key_name(all.pause_key.get()), menu_key: key_name(all.menu_key.get()), paused,
        status_line: all.status_line.get(), muted: all.mute_private_sounds.get(), output: o.is_some(),
        path: match o.as_ref().filter(|_| active).map(told) { None => "none (stream window off)".into(), Some((Path::Gpu, ..)) => "GPU".into(), Some((Path::Memory, ..)) => "memory (fallback)".into(), Some((Path::Still, _, why)) => format!("still image ({why})") },
        cost: (active && !paused).then(|| controller::MASK_MS.get()),
    }
}

fn act(d: Does) {
    let all = settings();
    match d {
        Does::Obs | Does::Fill => click_obs(d == Does::Fill),
        Does::Activation => { let next = settings::activation().next(); settings::set_activation(next); info!("Menu: Activation {next:?}"); }
        Does::Pause => controller::toggle_pause(),
        Does::StatusLine => all.status_line.set(!all.status_line.get()),
        Does::Sounds => all.mute_private_sounds.set(!all.mute_private_sounds.get()),
        Does::ShowWindow => if let Some(o) = &*OUTPUT.borrow() { o.show_briefly(); },
    }
}
fn click_obs(fill: bool) {
    if obs_setup::busy() { return obs_setup::cancel(); }
    let exe = std::env::current_exe().ok().and_then(|p| Some(p.file_name()?.to_string_lossy().into_owned())).unwrap_or("Among Us.exe".into());
    obs_setup::start(Target { title: stream_window::TITLE.into(), class: stream_window::CLASS.into(), exe, game: (Screen::width(), Screen::height()), screen: stream_window::game_screen(), window_open: controller::has_output }, fill);
}

// ---- the objects for it ------------------------------------------------------------------------------------------------------

struct Shown { widget: Widget, object: Gc<GameObject>, label: Gc<TextMeshProUGUI> }
#[derive(Default)]
struct View { root: Gc<GameObject>, panel: Gc<GameObject>, size: f32, shown: Vec<Shown>, status: Gc<TextMeshProUGUI>, /* takes the clicks of the game under the panel */ shield: Gc<GameObject>, pressed: Option<Does> }
static VIEW: MainCell<RefCell<Option<View>>> = MainCell::new(RefCell::new(None));
static OPEN: MainCell<Cell<bool>> = MainCell::new(Cell::new(false));
static DRAWN: MainCell<Cell<bool>> = MainCell::new(Cell::new(false));
static NEXT: MainCell<Cell<f32>> = MainCell::new(Cell::new(0.0));

pub fn is_open() -> bool { OPEN.get() }
/// Did something of this mod stand in the game window in this frame?
pub fn drawn() -> bool { DRAWN.get() }
pub fn show() { OPEN.set(true); NEXT.set(0.0); }
pub fn close() { OPEN.set(false); NEXT.set(0.0); preview::release(); }
pub fn toggle() { if is_open() { close() } else { show() } }

/// Once per frame. Without menu and status line it costs nothing.
pub fn update() {
    let open = is_open();
    let status = !open && ACTIVE.get() && controller::LAST_MODE.get() == Mode::Mask && settings().status_line.get() && !patch_notes::any() && !ONLY_FOR_MENU.get();
    if !open && !status && !DRAWN.get() { return; }
    if let Err(e) = guard(|| refresh(open, status)) {
        warning!("Menu: {e}");
        OPEN.set(false);
        DRAWN.set(true); // perhaps a part of the menu stands in the picture already
        if let Some(v) = VIEW.borrow_mut().take() { if v.root.alive() { UObject::Destroy(*v.root); } }
    }
}
fn refresh(open: bool, status: bool) {
    let mut view = VIEW.borrow_mut();
    let v = view.get_or_insert_default();
    if !v.root.alive() { *v = View::new(); }
    let was = DRAWN.replace(open || status);
    v.root.SetActive(open || status);
    v.panel.SetActive(open);
    v.status.gameObject().SetActive(status);
    if !open { v.shield.SetActive(false); v.pressed = None; }
    if !open && !status { return; }
    let s = (Screen::height() as f32 / 1080.0).clamp(0.6, 3.0);
    let now = engine::unscaled_time();
    if !was || now >= NEXT.get() {
        NEXT.set(now + 0.1);
        let scaler = (*v.root).get::<CanvasScaler>();
        if scaler.scaleFactor() != s { scaler.set_scaleFactor(s); }
        if status { ui::set_text(*v.status, &format!("Smokescreen: {}", state_now())); }
        if open { let (h, all) = content(&facts()); v.fill(h, all); }
    }
    if open {
        if let Some(p) = preview::picture() {
            for w in v.shown.iter().filter(|w| w.widget.kind == Kind::Picture) { let i = (*w.object).get::<RawImage>(); if !i.texture().same(p) { i.set_texture(p); } }
        }
        let does = v.mouse(s);
        drop(view);
        if let Some(d) = does { act(d); NEXT.set(0.0); }
    }
}
impl View {
    fn new() -> View {
        let root = ui::canvas("SmokescreenMenu", 32000, false);
        root.get::<CanvasScaler>().set_uiScaleMode(CanvasScaler_ScaleMode::ConstantPixelSize);
        let panel = ui::image(root, "Panel", ui::solid(), BODY).gameObject();
        let status = ui::label(root, "", 15.0, STATUS, [Vector2::ZERO; 3], v2(12.0, 5.0), v2(520.0, 26.0), TextAlignmentOptions::TopLeft);
        status.set_enableWordWrapping(false);
        let shield = GameObject::named("SmokescreenShield");
        UObject::DontDestroyOnLoad(shield);
        shield.SetActive(false);
        modal::add_click_only(shield);
        View { root: root.into(), panel: panel.into(), status: status.into(), shield: shield.into(), ..View::default() }
    }
    fn fill(&mut self, h: f32, all: Vec<Widget>) {
        if self.size != h { self.size = h; ui::place(*self.panel, ui::CENTER, Vector2::ZERO, v2(WIDTH, h)); }
        let same = self.shown.len() == all.len() && self.shown.iter().zip(&all).all(|(a, b)| a.widget.at == b.at && a.widget.kind == b.kind);
        if !same {
            for s in self.shown.drain(..) { if s.object.alive() { UObject::Destroy(*s.object); } }
            self.shown = all.into_iter().map(|w| make(*self.panel, w)).collect();
            return;
        }
        for (s, w) in self.shown.iter_mut().zip(all) {
            if s.widget.text != w.text { ui::set_text(*s.label, &w.text); }
            if s.widget.color != w.color { s.label.set_color(w.color); }
            s.widget = w;
        }
    }
    /// Which button was clicked: pressed and let go over the same one.
    fn mouse(&mut self, s: f32) -> Option<Does> {
        let (m, w, h) = (Input::mousePosition(), Screen::width() as f32, Screen::height() as f32);
        let (x, y) = ((m.x - (w - WIDTH * s) / 2.0) / s, (h - m.y - (h - self.size * s) / 2.0) / s);
        self.shield.SetActive(inside([0.0, 0.0, WIDTH, self.size], x, y));
        let mut over = None;
        for b in &self.shown {
            let Kind::Button(does, true) = b.widget.kind else { continue };
            let hit = inside(b.widget.at, x, y);
            if hit { over = Some(does); }
            let glow = b.object.transform().Find("Glow").gameObject();
            if glow.activeSelf() != hit { glow.SetActive(hit); }
        }
        if Input::GetMouseButtonDown(0) { self.pressed = over; }
        if !Input::GetMouseButtonUp(0) { return None; }
        self.pressed.take().filter(|p| over == Some(*p))
    }
}
fn inside(r: [f32; 4], x: f32, y: f32) -> bool { x >= r[0] && y >= r[1] && x < r[0] + r[2] && y < r[1] + r[3] }
fn make(panel: GameObject, w: Widget) -> Shown {
    let [x, y, width, h] = w.at;
    let (at, size) = (v2(x, -y), v2(width, h));
    let text = |parent, size, bold, a, pos, area, align, color| {
        let t = ui::label(parent, "", size, color, a, pos, area, align);
        t.set_richText(false); // names of scenes and sources stand in it
        if bold { t.set_fontStyle(FontStyles::Bold); }
        ui::set_text(t, &w.text);
        t
    };
    let (object, label) = match w.kind {
        Kind::Field(c) => { let o = ui::image(panel, "Field", ui::solid(), c).gameObject(); ui::place(o, ui::TOP_LEFT, at, size); (o, TextMeshProUGUI::NULL) }
        Kind::Picture => { let o = ui::child(panel, "Preview"); ui::place(o, ui::TOP_LEFT, at, size); o.add::<RawImage>().set_raycastTarget(false); (o, TextMeshProUGUI::NULL) }
        Kind::Label { size: s, bold, middle } => {
            let t = if middle { text(panel, s, bold, ui::TOP_LEFT, at, size, TextAlignmentOptions::Center, w.color) } else { text(panel, s, bold, ui::TOP_LEFT, v2(x, -y - 3.0), size, TextAlignmentOptions::TopLeft, w.color) };
            (t.gameObject(), t)
        }
        Kind::Button(_, on) => {
            let o = ui::child(panel, "Button");
            ui::place(o, ui::TOP_LEFT, at, size);
            ui::stretch(ui::rounded(o, Color::rgb(0.02, 0.02, 0.03), 4));
            ui::inset(ui::rounded(o, Color::rgb(0.075, 0.08, 0.095), 4), 1.0);
            ui::inset(ui::image(o, "Shade", shade(), Color::WHITE).gameObject(), 2.0);
            ui::place(ui::image(o, "Edge", ui::solid(), Color::rgb(0.27, 0.28, 0.29)).gameObject(), ui::TOP, v2(0.0, -1.0), v2(-6.0, 2.0));
            let glow = ui::image(o, "Glow", ui::solid(), Color::new(1.0, 1.0, 1.0, 0.08)).gameObject();
            ui::inset(glow, 1.0);
            glow.SetActive(false);
            let t = text(o, 20.0, false, ui::FILL, v2(7.0, 0.0), v2(-14.0, 0.0), TextAlignmentOptions::Left, Color { a: if on { 1.0 } else { 0.5 }, ..w.color });
            t.set_enableWordWrapping(false);
            (o, t)
        }
    };
    Shown { widget: w, object: object.into(), label: label.into() }
}
/// Lighter towards the lower edge, like the buttons of the C# menu
fn shade() -> Sprite {
    static SHADE: MainCell<Held<Sprite>> = MainCell::new(Held::new(Sprite::NULL));
    if !SHADE.get().alive() { let s = ui::draw(1, 32, |_, y| y / 32.0 * 0.09); s.set_hideFlags(HideFlags(s.hideFlags().0 | HideFlags::DontUnloadUnusedAsset.0)); SHADE.set(s); }
    SHADE.get()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn all() -> Facts {
        Facts { state: "live".into(), state_color: GREEN, word: None, ratio: 0.5625, report: None, busy: false, activation: Activation::StreamerMode, streamer: true, pause_key: "F5".into(), menu_key: "F3".into(), paused: false, status_line: true, muted: false, output: false, path: "GPU".into(), cost: Some(0.123) }
    }
    #[test]
    fn what_the_menu_says() {
        let (h, w) = content(&all());
        assert_eq!(h, 44.0 + 44.0 + 180.0 + 12.0 + 48.0 * 8.0 + 78.0);
        let texts: Vec<&str> = w.iter().map(|w| &*w.text).filter(|t| !t.is_empty()).collect();
        assert_eq!(texts, [TITLE, "Stream window", "live", "Add to OBS", "Activation: with Streamer Mode (Streamer Mode is on)", "Pause stream (F5): no", "Status line in game window: on",
            "Mute private sounds while streaming: off", "Show stream window (5 s, to pick it in OBS)", "Output: GPU", "Public view cost: 0.12 ms per frame", "By hand: OBS > Window Capture > \"Smokescreen Stream\",",
            "Window Match Priority: \"Window title must match\".", "F3 or Esc closes this menu."]);
        assert!(w.iter().any(|w| w.kind == Kind::Button(Does::ShowWindow, false)) && w.iter().any(|w| w.kind == Kind::Picture));
        // With a report: two lines of 22, one of them long, head 25, 12 below, one more button
        let report = Report { state: obs_setup::State::Done, head: "Done".into(), lines: vec!["a".repeat(69), "CAREFUL: b".into()], can_fill: true };
        let f = Facts { report: Some(Arc::new(report)), word: Some("One moment"), cost: None, paused: true, activation: Activation::Off, ..all() };
        let (more, w) = content(&f);
        assert_eq!(more - h, 25.0 + 44.0 + 22.0 + 12.0 + 48.0);
        assert!(w.iter().any(|w| w.text == "Public view cost: none") && w.iter().any(|w| w.text == "Pause stream (F5): paused") && w.iter().any(|w| w.color == ORANGE) && !w.iter().any(|w| w.kind == Kind::Picture));
        // Nothing overlaps: the button to fill stands between the report and the next button
        let y = |d: Does| w.iter().find(|w| matches!(w.kind, Kind::Button(x, _) if x == d)).unwrap().at[1];
        assert_eq!((y(Does::Fill) - y(Does::Obs), y(Does::Activation) - y(Does::Fill)), (48.0 + 25.0 + 66.0 + 12.0, 48.0));
        assert!(!content(&Facts { busy: true, ..f }).1.iter().any(|w| matches!(w.kind, Kind::Button(Does::Fill, _))));
    }
    #[test]
    fn states() {
        let gpu = Some((Path::Gpu, false, "x"));
        for (got, want) in [
            (state_text(false, true, None, gpu), "off"), (state_text(true, true, None, gpu), "paused"), (state_text(true, false, None, None), "still image (no stream window)"),
            (state_text(true, false, Some("scene change"), gpu), "still image (scene change)"), (state_text(true, false, None, gpu), "live"), (state_text(true, false, None, Some((Path::Memory, false, ""))), "fallback"),
            (state_text(true, false, None, Some((Path::Memory, true, ""))), "still image (waiting for frame)"), (state_text(true, false, None, Some((Path::Still, true, "no window"))), "still image (no window)"),
        ] { assert_eq!(got, want); }
    }
}
