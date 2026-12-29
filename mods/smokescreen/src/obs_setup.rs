//! "Add to OBS": puts the stream window as a source into the current scene of OBS. Runs only on a click and on a thread of its own, the
//! main thread reads the report.
//!   1. Wait for OBS (not running, or its WebSocket server is off: say so, try again every 1.5 s).
//!   2. Make the source, or put an existing one right. The window is always matched by its title: game and stream window belong to the same
//!      program, with "same program" OBS would record the real game as soon as the stream window is closed.
//!   3. If the scene already shows the real game, the source takes its place, size and layer, and the old source is hidden (not deleted).
//!      Otherwise: the whole canvas.
//!   4. Tell what was changed and where else the real game can be seen.
//! The mod never changes the size of an existing source by itself, it may be meant that way: the menu offers a second button (`fill`).
use crate::obj;
use crate::obs_client::{Client, Error};
use crate::obs_files;
use kit::json::Json;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State { Waiting, Done, Failed }
/// What the menu shows. `can_fill`: the source is there but smaller than the scene.
#[derive(Clone, PartialEq, Debug)]
pub struct Report { pub state: State, pub head: String, pub lines: Vec<String>, pub can_fill: bool }
fn report(state: State, head: &str, lines: &[&str]) -> Report { Report { state, head: head.into(), lines: lines.iter().map(|l| l.to_string()).collect(), can_fill: false } }

/// The window to add and the game it stands for.
pub struct Target { pub title: String, pub class: String, pub exe: String, pub game: (i32, i32), pub screen: (i32, i32), pub window_open: fn() -> bool }
impl Target {
    /// As OBS writes it: title:class:program, # as #22 and : as #3A in them.
    fn window(&self) -> String { [&self.title, &self.class, &self.exe].map(|s| s.replace('#', "#22").replace(':', "#3A")).join(":") }
}

const NAME: &str = "Smokescreen Stream";
const WAIT: Duration = Duration::from_secs(180);
const RETRY: Duration = Duration::from_millis(1500);
const MATCH_TITLE: i32 = 1;
static REPORT: Mutex<Option<Arc<Report>>> = Mutex::new(None);
static RUNNING: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);
static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn take_log() -> Vec<String> { core::mem::take(&mut LOG.lock().unwrap()) }
pub fn current() -> Option<Arc<Report>> { REPORT.lock().unwrap().clone() }
pub fn busy() -> bool { RUNNING.lock().unwrap().is_some() }
pub fn cancel() { if let Some(r) = &*RUNNING.lock().unwrap() { *REPORT.lock().unwrap() = None; r.store(true, SeqCst); } }
pub fn start(target: Target, fill: bool) {
    let stop = Arc::new(AtomicBool::new(false));
    { let mut r = RUNNING.lock().unwrap(); if r.is_some() { return; } *r = Some(stop.clone()); }
    show(report(State::Waiting, "Looking for OBS ...", &[]));
    std::thread::spawn(move || {
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&target, fill, &stop))).unwrap_or_else(|_| Err(Error::Other("unexpected answer".into()))) {
            Ok(r) => show(r),
            Err(Error::Cancelled) => {}
            Err(e) => show(report(State::Failed, "OBS did not accept the change.", &[&e.to_string(), "You can still add the window by hand, see below."])),
        }
        *RUNNING.lock().unwrap() = None;
    });
}
fn show(r: Report) {
    let old = REPORT.lock().unwrap().replace(Arc::new(r.clone()));
    if old.is_none_or(|o| o.head != r.head) { LOG.lock().unwrap().push(format!("OBS: {}{}", r.head, if r.state == State::Waiting { String::new() } else { format!(" {}", r.lines.join(" ")) })); }
}

fn run(target: &Target, fill: bool, stop: &AtomicBool) -> Result<Report, Error> {
    let begun = Instant::now();
    while begun.elapsed() < WAIT {
        let programs = obs_files::running();
        if programs.is_empty() { show(report(State::Waiting, "Please start OBS.", &["The source is added as soon as OBS is open."])); } else {
            for c in obs_files::read(&programs).into_iter().filter(|c| c.enabled) {
                match Client::connect(c.port, &c.password, stop) {
                    Ok(mut obs) => { obs.never_stop(); return add(&mut obs, target, fill); }
                    Err(Error::Auth) => return Ok(report(State::Failed, "OBS did not accept its own password.", &["In OBS: Tools > WebSocket Server Settings, press OK once, then try again."])),
                    Err(Error::Cancelled) => return Err(Error::Cancelled),
                    Err(_) => {} // the server is still starting
                }
            }
            show(report(State::Waiting, "One step in OBS, only needed once:", &[
                "1. In OBS open Tools > WebSocket Server Settings.", "2. Tick \"Enable WebSocket server\" and press OK.", "The rest happens by itself. You can switch to OBS now."]));
        }
        let pause = Instant::now();
        while pause.elapsed() < RETRY { if stop.load(SeqCst) { return Err(Error::Cancelled); } std::thread::sleep(Duration::from_millis(50)); }
    }
    Ok(report(State::Failed, "OBS was not reachable for 3 minutes.", &["Click the button to try again, or add the window by hand, see below."]))
}

// ---- the source ----------------------------------------------------------------------------------------------------------------

#[derive(Clone, Default)]
struct Item { scene: String, source: String, kind: String, id: i64, index: i64, enabled: bool, transform: Json }

fn add(obs: &mut Client, target: &Target, fill: bool) -> Result<Report, Error> {
    let kinds = obs.ask("GetInputKindList", obj! { "unversioned" => true })?;
    if !kinds["inputKinds"].list().iter().any(|k| k.str() == "window_capture") { return Ok(report(State::Failed, "This OBS has no window capture for Windows programs.", &["Please add the window by hand, see below."])); }
    let scene = obs.ask("GetCurrentProgramScene", obj! {})?["currentProgramSceneName"].str().to_string();

    // Every source: our own, the real game, whole screens
    let (mut own, mut names, mut game, mut screens) = (Vec::new(), HashSet::new(), HashMap::new(), HashSet::new());
    for input in obs.ask("GetInputList", obj! {})?["inputs"].list() {
        let (name, kind) = (input["inputName"].str().to_string(), input["unversionedInputKind"].str());
        names.insert(name.clone());
        if kind == "monitor_capture" { screens.insert(name); continue; }
        if kind != "window_capture" && kind != "game_capture" { continue; }
        let s = &obs.ask("GetInputSettings", obj! { "inputName" => &*name })?["inputSettings"];
        let window: Vec<&str> = s["window"].str().split(':').collect();
        if let [_, class, _] = window[..] { if class == target.class && kind == "window_capture" { own.push(name); continue; } }
        // A game capture without a fixed window (full screen or key) takes this game too
        let any = kind == "game_capture" && s["capture_mode"].str() != "window";
        if any || matches!(window[..], [_, _, exe] if exe.to_lowercase() == target.exe.to_lowercase()) { game.insert(name, s["capture_audio"].bool()); }
    }

    let here = items(obs, &scene)?;
    let real: Vec<&Item> = here.iter().filter(|i| game.contains_key(&i.source)).collect();
    // The place of the visible source of the game, else of the hidden one; only directly in the scene, not in groups
    let model = real.iter().copied().filter(|i| i.scene == scene).min_by_key(|i| (!i.enabled, -i.index));
    let audio = real.iter().any(|i| i.enabled && game[&i.source]);
    let mut settings = obj! { "window" => target.window(), "priority" => MATCH_TITLE };
    if audio { settings.set("capture_audio", true); } // the sound of the game hung on the source that is hidden now
    for name in &own { obs.ask("SetInputSettings", obj! { "inputName" => &**name, "inputSettings" => settings.clone(), "overlay" => true })?; }
    let video = obs.ask("GetVideoSettings", obj! {})?;
    let canvas = (video["baseWidth"].num(), video["baseHeight"].num());
    if canvas.0 < 1.0 || canvas.1 < 1.0 { return Err(Error::Other("OBS did not tell the size of its canvas.".into())); }

    let mut mine;
    if let Some(found) = here.iter().find(|i| own.contains(&i.source)) {
        mine = found.clone();
        if !mine.enabled { enable(obs, &mine, true)?; }
        if fill && mine.scene == scene { mine.transform = place(None, target, canvas); transform(obs, &mine)?; }
    } else {
        mine = Item { scene: scene.clone(), ..Item::default() };
        for name in &own {
            match obs.ask("CreateSceneItem", obj! { "sceneName" => &*scene, "sourceName" => &**name, "sceneItemEnabled" => true }) {
                Ok(r) => { mine.id = r["sceneItemId"].int(); mine.source = name.clone(); break; }
                Err(Error::Refused(_)) => {} // a deleted source OBS still holds: of no use any more
                Err(e) => return Err(e),
            }
        }
        if mine.source.is_empty() {
            mine.source = NAME.into();
            let mut n = 2;
            while names.contains(&mine.source) { mine.source = format!("{NAME} {n}"); n += 1; }
            settings.set("method", 0); // automatic
            settings.set("client_area", true); // without the frame of the window
            settings.set("cursor", false); // OBS puts it where the stream window lies, in full screen it would be off
            mine.id = obs.ask("CreateInput", obj! { "sceneName" => &*scene, "inputName" => &*mine.source, "inputKind" => "window_capture", "inputSettings" => settings, "sceneItemEnabled" => true })?["sceneItemId"].int();
        }
        mine.transform = place(model.map(|m| &m.transform).filter(|_| !fill), target, canvas);
        transform(obs, &mine)?;
        let index = model.map_or_else(|| above_background(here.iter().filter(|i| i.scene == scene), canvas), |m| m.index + 1);
        obs.ask("SetSceneItemIndex", obj! { "sceneName" => &*scene, "sceneItemId" => mine.id, "sceneItemIndex" => index })?;
    }

    // Only now, with the new source in place, the real one goes
    let mut hidden = Vec::new();
    for i in &real { if i.enabled { enable(obs, i, false)?; hidden.push(&*i.source); } }

    let mut elsewhere = Vec::new();
    let scenes = obs.ask("GetSceneList", obj! {})?;
    for other in scenes["scenes"].list().iter().map(|s| s["sceneName"].str()) {
        if other != scene && items(obs, other)?.iter().any(|i| i.enabled && game.contains_key(&i.source)) { elsewhere.push(other); }
    }

    let mut lines = Vec::new();
    let small = mine.scene == scene && !fills(&mine.transform, canvas); // in a group its size counts, not the canvas
    if small { lines.push("It does not fill the scene. The button below changes that.".into()); }
    if !hidden.is_empty() { lines.push(format!("Hidden there, because it shows the real game: {}.", quote(&hidden))); }
    let screen: Vec<&str> = here.iter().filter(|i| i.enabled && screens.contains(&i.source)).map(|i| &*i.source).collect();
    if !screen.is_empty() { lines.push(format!("CAREFUL: {} shows your whole screen. Hide it while you play.", quote(&screen))); }
    if !elsewhere.is_empty() { lines.push(format!("CAREFUL: other scenes still show the real game: {}. Open each one in OBS and click here again.", quote(&elsewhere))); }
    lines.push(if !(target.window_open)() { "The picture appears once the stream window is on (Activation below)." } else if !has_picture(obs, &mine)? { "OBS shows no picture yet. Check the source in OBS." }
        else { "Outside of rounds the stream stays grey until you close this menu." }.into());
    Ok(Report { state: State::Done, head: format!("Done: \"{}\" is in the OBS scene \"{scene}\".", mine.source), lines, can_fill: small })
}
fn quote(names: &[&str]) -> String {
    let mut seen: Vec<&str> = Vec::new();
    for n in names { if !seen.contains(n) { seen.push(n); } }
    seen.iter().map(|n| format!("\"{n}\"")).collect::<Vec<_>>().join(", ")
}
fn enable(obs: &mut Client, i: &Item, on: bool) -> Result<Json, Error> { obs.ask("SetSceneItemEnabled", obj! { "sceneName" => &*i.scene, "sceneItemId" => i.id, "sceneItemEnabled" => on }) }
fn transform(obs: &mut Client, i: &Item) -> Result<Json, Error> { obs.ask("SetSceneItemTransform", obj! { "sceneName" => &*i.scene, "sceneItemId" => i.id, "sceneItemTransform" => i.transform.clone() }) }
/// The items of a scene, those inside its visible groups included.
fn items(obs: &mut Client, scene: &str) -> Result<Vec<Item>, Error> {
    fn read(obs: &mut Client, kind: &str, container: &str, list: &mut Vec<Item>) -> Result<(), Error> {
        let mut groups = Vec::new();
        for i in obs.ask(kind, obj! { "sceneName" => container })?["sceneItems"].list() {
            let item = Item { scene: container.into(), source: i["sourceName"].str().into(), kind: i["inputKind"].str().into(), id: i["sceneItemId"].int(), index: i["sceneItemIndex"].int(), enabled: i["sceneItemEnabled"].bool(), transform: i["sceneItemTransform"].clone() };
            if i["isGroup"].bool() && item.enabled { groups.push(item.source.clone()); }
            list.push(item);
        }
        for g in groups { read(obs, "GetGroupSceneItemList", &g, list)?; }
        Ok(())
    }
    let mut list = Vec::new();
    read(obs, "GetSceneItemList", scene, &mut list)?;
    Ok(list)
}
fn has_picture(obs: &mut Client, i: &Item) -> Result<bool, Error> {
    for _ in 0..10 {
        if obs.ask("GetSceneItemTransform", obj! { "sceneName" => &*i.scene, "sceneItemId" => i.id })?["sceneItemTransform"]["sourceWidth"].num() > 0.0 { return Ok(true); }
        std::thread::sleep(Duration::from_millis(500));
    }
    Ok(false)
}

/// The place of the item that showed the real game, otherwise the whole canvas. Always with a box, so the picture keeps its size in the
/// scene when the resolution of the game changes.
fn place(old: Option<&Json>, target: &Target, canvas: (f64, f64)) -> Json {
    const NO_BOX: &str = "OBS_BOUNDS_NONE";
    let mut t = obj! {
        "positionX" => 0, "positionY" => 0, "alignment" => 5, "rotation" => 0, "scaleX" => 1, "scaleY" => 1, "cropLeft" => 0, "cropRight" => 0, "cropTop" => 0, "cropBottom" => 0,
        "boundsType" => "OBS_BOUNDS_SCALE_INNER", "boundsAlignment" => 0, "boundsWidth" => canvas.0, "boundsHeight" => canvas.1,
    };
    let Some(old) = old else { return t };
    let get = |key: &str| old[key].num();
    let bounds = old["boundsType"].str();
    let (w, h);
    if bounds != NO_BOX { (w, h) = (get("boundsWidth"), get("boundsHeight")); } else {
        // Without a running capture OBS does not know the size of the old source (0). If it lies in the corner, where OBS puts new sources,
        // the whole canvas counts.
        let source = (get("sourceWidth"), get("sourceHeight"));
        if (source.0 < 1.0 || source.1 < 1.0) && get("positionX") == 0.0 && get("positionY") == 0.0 { return t; }
        // OBS only knows the size of just now. The game starts in a small window and takes its resolution afterwards: who clicks in between
        // would get a source far too small. So the size with which the old source fills the canvas wins: the one of now, of the game or of
        // the screen. If none does, the place was meant smaller, then the larger one of source and game counts.
        let size = |(pw, ph): (f64, f64)| if pw < 1.0 || ph < 1.0 { (0.0, 0.0) } else { ((pw - get("cropLeft") - get("cropRight")) * get("scaleX").abs(), (ph - get("cropTop") - get("cropBottom")) * get("scaleY").abs()) };
        let (seen, game, screen) = (size(source), size((target.game.0 as f64, target.game.1 as f64)), size((target.screen.0 as f64, target.screen.1 as f64)));
        let full = [seen, game, screen].into_iter().find(|r| r.0 <= canvas.0 * 1.01 && r.1 <= canvas.1 * 1.01 && (r.0 >= canvas.0 * 0.99 || r.1 >= canvas.1 * 0.99));
        (w, h) = full.filter(|f| f.0 > 0.0).unwrap_or(if seen.0 * seen.1 >= game.0 * game.1 { seen } else { game });
    }
    if w < 16.0 || h < 16.0 { return t; }
    for key in ["positionX", "positionY", "rotation"] { t.set(key, get(key)); }
    for key in ["alignment", "cropLeft", "cropRight", "cropTop", "cropBottom"] { t.set(key, get(key).trunc()); }
    if bounds != NO_BOX { t.set("boundsType", old["boundsType"].clone()); t.set("boundsAlignment", get("boundsAlignment").trunc()); }
    t.set("boundsWidth", w);
    t.set("boundsHeight", h);
    t
}
/// Does the item cover the whole canvas (a pixel of rounding is allowed)?
fn fills(t: &Json, canvas: (f64, f64)) -> bool {
    if t.is_null() { return true; }
    let (w, h) = if t["boundsType"].str() != "OBS_BOUNDS_NONE" { (t["boundsWidth"].num(), t["boundsHeight"].num()) } else { (t["width"].num(), t["height"].num()) };
    w < 1.0 || h < 1.0 || w >= canvas.0 * 0.99 && h >= canvas.1 * 0.99
}
/// Without a source of the game in the scene: directly above the topmost visible picture that fills the canvas (the background), below
/// webcam, chat and alerts. Browser sources are alerts and overlays, never background.
fn above_background<'a>(items: impl Iterator<Item = &'a Item>, canvas: (f64, f64)) -> i64 {
    items.filter(|i| i.enabled && i.kind != "browser_source" && i.transform["width"].num() >= canvas.0 * 0.95 && i.transform["height"].num() >= canvas.1 * 0.95).map(|i| i.index + 1).max().unwrap_or(0).max(0)
}

#[cfg(test)]
#[path = "obs_tests.rs"]
mod tests;
