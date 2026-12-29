//! Joins the two halves: at the end of every frame the mask has a public picture, and exactly that one goes into the stream window. In
//! every other case (not valid, paused, menu in the taken picture, error, anything unknown) the window shows its still picture.
//! Not active (switched off, or Streamer Mode off): no stream window, no mask.
use crate::raw::ms;
use crate::runner::{self, Mode, Status};
use crate::settings::{self, settings, Activation};
use crate::stream_output::StreamOutput;
use crate::stream_window::STALE_MS;
use crate::{menu, obs_setup, options_button, preview};
use common::now;
use game::*;
use il2::prelude::*;
use il2::net_fn;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

/// Stream window and public view are running.
pub static ACTIVE: MainCell<Cell<bool>> = MainCell::new(Cell::new(false));
pub static PAUSED: MainCell<Cell<bool>> = MainCell::new(Cell::new(false));
/// The setting of the game, asked a few times per second
pub static STREAMER_MODE: MainCell<Cell<bool>> = MainCell::new(Cell::new(false));
pub static OUTPUT: MainCell<RefCell<Option<StreamOutput>>> = MainCell::new(RefCell::new(None));
/// Why the last frame did not reach the stream window, None if it did
pub static STILL: MainCell<RefCell<Option<String>>> = MainCell::new(RefCell::new(None));
/// Smoothed time of the public view per frame
pub static MASK_MS: MainCell<Cell<f64>> = MainCell::new(Cell::new(0.0));
/// How the last frame was made
pub static LAST_MODE: MainCell<Cell<Mode>> = MainCell::new(Cell::new(Mode::None));

struct State { next_poll: Cell<f32>, retry_at: Cell<f32>, seen: Cell<(i32, i32)>, scene_change: Cell<i64>, presented: Cell<i64>, warnings: Cell<u32> }
static S: MainCell<State> = MainCell::new(State { next_poll: Cell::new(0.0), retry_at: Cell::new(0.0), seen: Cell::new((-1, 0)), scene_change: Cell::new(i64::MIN / 2), presented: Cell::new(i64::MIN / 2), warnings: Cell::new(0) });
fn still(why: Option<&str>) { let mut s = STILL.borrow_mut(); if s.as_deref() != why { *s = why.map(String::from); } }
fn warn(s: &str) { let n = S.warnings.get(); S.warnings.set(n + 1); if n < 50 { warning!("{s}"); } }

pub fn start() {
    still(Some("starting"));
    il2::host::set_data("UnknownsSmokescreen.HideTree", &net_fn!("System.Action{UnityEngine.GameObject}", |o: GameObject| { crate::registry::add_tree(o) }));
    il2::host::set_data("UnknownsSmokescreen.HideRenderer", &net_fn!("System.Action{UnityEngine.Renderer}", |r: Renderer| { crate::registry::add_renderer(r) }));
    il2::host::set_data("UnknownsSmokescreen.MutePrivateSounds", &net_fn!("System.Func{bool}", | | -> bool { crate::role_sounds::muted() }));
}

every_frame! { UPDATE; {
    let now = engine::unscaled_time();
    if now >= S.next_poll.get() {
        S.next_poll.set(now + 0.25);
        STREAMER_MODE.set(guard(|| { let d = DataManager::Settings(); !d.is_null() && d.Gameplay().StreamerMode() }).unwrap_or(false));
    }
    let want = match settings::activation() { Activation::Always => true, Activation::StreamerMode => STREAMER_MODE.get(), Activation::Off => false };
    if want != ACTIVE.get() { set_active(want); } else if want && now >= S.retry_at.get() && OUTPUT.borrow().is_none() { create_output(); }

    let all = settings();
    let (menu, pause, close) = (Input::GetKeyDown(all.menu_key.get()), Input::GetKeyDown(all.pause_key.get()), menu::is_open() && Input::GetKeyDown(KeyCode::Escape));
    if (menu || pause || close) && !typing() {
        if menu { menu::toggle(); } else if close { menu::close(); }
        if pause { toggle_pause(); }
    }

    // If the public view stops reporting frames, the stream window gets the still picture now, not only after its own second.
    if want {
        let (last, stalled) = S.seen.get();
        let frame = runner::frame();
        S.seen.set(if frame == last { (last, stalled + 1) } else { (frame, 0) });
        if frame == last && stalled + 1 == 10 { if let Some(o) = &mut *OUTPUT.borrow_mut() { o.invalid("public view stalled"); } }
    }
    for line in obs_setup::take_log() { info!("{line}"); }
    options_button::layout();
    menu::update();
} }
/// While the player types into the chat the keys of the mod are ignored.
fn typing() -> bool { guard(|| now::hud().and_then(|h| h.Chat().live()).is_some_and(|c| c.IsOpenOrOpening())).unwrap_or(false) }

/// For the thread that talks to OBS
static WINDOW: AtomicBool = AtomicBool::new(false);
pub fn has_output() -> bool { WINDOW.load(SeqCst) }
fn set_active(on: bool) {
    ACTIVE.set(on);
    if on {
        runner::ENABLED.set(!PAUSED.get());
        S.seen.set((-1, 0));
        create_output();
    } else {
        runner::ENABLED.set(false);
        WINDOW.store(false, SeqCst);
        let o = OUTPUT.borrow_mut().take();
        if let Some(mut o) = o { if let Err(e) = guard(|| o.shutdown()) { warn(&format!("Shutdown: {e}")); } }
        still(Some("off"));
    }
    info!("Stream window {} (Activation {:?}, Streamer Mode {}).", if on { "on" } else { "off" }, settings::activation(), if STREAMER_MODE.get() { "on" } else { "off" });
}
fn create_output() {
    match guard(|| { let mut o = StreamOutput::new(PAUSED.get()); o.invalid("starting"); o }) {
        Ok(o) => { *OUTPUT.borrow_mut() = Some(o); WINDOW.store(true, SeqCst); }
        Err(e) => { S.retry_at.set(engine::unscaled_time() + 5.0); warn(&format!("Stream output could not start: {e}")); }
    }
}
pub fn toggle_pause() {
    let on = !PAUSED.get();
    PAUSED.set(on);
    if ACTIVE.get() { runner::ENABLED.set(!on); }
    if let Some(o) = &mut *OUTPUT.borrow_mut() { o.set_paused(on); if on { o.invalid("paused"); } }
    info!("{}", if on { "Stream paused." } else { "Stream resumed." });
}
pub fn menu_open() -> bool { menu::is_open() }

/// From the end of the frame, after the public view was made or not.
pub fn on_frame() {
    let mode = if runner::valid() { runner::MODE.get() } else { Mode::None };
    LAST_MODE.set(mode);
    if !ACTIVE.get() { return; }
    let mut output = OUTPUT.borrow_mut();
    let Some(o) = &mut *output else { return };
    let done = guard(|| {
        let why = check(mode);
        match &why {
            None => {
                let rt = runner::texture();
                o.present(rt);
                S.presented.set(ms());
                preview::take(rt);
                if mode == Mode::Mask { MASK_MS.set(MASK_MS.get() * 0.95 + runner::CPU_MS.get() * 0.05); }
            }
            Some(_) if hold_last() => return,
            Some(why) => o.invalid(why),
        }
        still(why.as_deref());
    });
    if let Err(e) = done { still(Some("error")); let _ = guard(|| o.invalid("error")); warn(&format!("Frame: {e}")); }
}
/// A change of the scene leaves a gap of a few frames. Until then the last public picture stays instead of the still one, at most as long
/// as it counts as fresh. Never while paused.
fn hold_last() -> bool {
    let now = ms();
    if *runner::STATUS.borrow() == Status::SceneChange { S.scene_change.set(now); }
    !PAUSED.get() && !runner::valid() && now - S.scene_change.get() < STALE_MS && now - S.presented.get() < STALE_MS
}
/// None when there is a valid public view of this frame, otherwise the reason.
fn check(mode: Mode) -> Option<String> {
    if PAUSED.get() { return Some("paused".into()); }
    if !runner::valid() { return Some(runner::STATUS.borrow().reason()); }
    if !runner::texture().alive() { return Some("no public frame".into()); }
    match mode {
        // The finished picture contains what this mod drew in the same frame.
        Mode::Copy if menu::drawn() => Some("settings menu open".into()),
        Mode::Copy | Mode::Mask => None,
        Mode::None => Some("unknown frame".into()),
    }
}
