//! What happens at the end of every frame, when Unity has drawn the real picture and before it is shown:
//!   1. Outside of a round (menu, lobby, end screen) the finished picture is taken over ("copy"), unless something not public stands on it.
//!      Otherwise, and in doubt, the public pass runs ("mask").
//!   2. In the pass the rules switch renderers off and copies on, an own disabled camera draws every screen camera of the game once more
//!      into the public texture, and `pass::restore()` puts everything back.
//!   3. Every error makes the picture invalid: the stream window shows its still picture.
//! All of it runs in one go on the main thread after the real picture, so neither the game nor the next picture sees a changed value.
use crate::phase;
use crate::raw::{key, NoGc, Part, Set};
use crate::{camera_screens, controller, log, nightfall, pass, patch_notes, registry, rules, self_check, twins, vision};
use common::now;
use game::*;
use il2::meta::{ClassRef, Field, Method};
use il2::prelude::*;
use std::collections::HashSet;
use std::time::Instant;

/// Why there is a public picture in this frame, or why not.
#[derive(Clone, PartialEq, Debug)]
pub enum Status { Start, Ok, Off, SceneChange, NoPicture, NoTexture, Error(String), Gap(String) }
impl Status {
    /// Short reason for the menu
    pub fn reason(&self) -> String {
        match self {
            Status::Start => "starting".into(), Status::Ok => "public view not ready".into(), Status::Off => "public view off".into(), Status::SceneChange => "scene change".into(),
            Status::NoPicture => "no game frame".into(), Status::NoTexture => "no texture".into(), Status::Error(e) => format!("error: {e}"), Status::Gap(t) => format!("rule target missing: {t}"),
        }
    }
}
/// The kind of an error: the exception of the game, or our own.
fn kind(e: &str) -> &str { let first = e.split([':', '\n', ' ']).next().unwrap_or(""); if first.ends_with("Exception") { first.rsplit('.').next().unwrap_or(first) } else { "InvalidOperationException" } }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode { None, Copy, Mask }

struct State {
    scene: i32, blocked: u32, off_since: Option<Instant>,
    texture: Gc<RenderTexture>, size: (i32, i32, i32), flip: Gc<RenderTexture>, flip_size: (i32, i32),
    proxy: Gc<Camera>, cameras: Gc<Arr<Camera>>, unknown: HashSet<String>, unknown_seen: Set,
}
static S: MainCell<RefCell<Option<State>>> = MainCell::new(RefCell::new(None));
fn state<R>(f: impl FnOnce(&mut State) -> R) -> R {
    f(S.borrow_mut().get_or_insert_with(|| State {
        scene: i32::MIN, blocked: 2, off_since: None, texture: Gc::default(), size: (0, 0, 0), flip: Gc::default(), flip_size: (0, 0), proxy: Gc::default(), cameras: Gc::default(), unknown: HashSet::new(), unknown_seen: Set::default(),
    }))
}
static FRAME: MainCell<Cell<i32>> = MainCell::new(Cell::new(0));
pub static ENABLED: MainCell<Cell<bool>> = MainCell::new(Cell::new(false));
pub static STATUS: MainCell<RefCell<Status>> = MainCell::new(RefCell::new(Status::Start));
pub static MODE: MainCell<Cell<Mode>> = MainCell::new(Cell::new(Mode::None));
pub static CPU_MS: MainCell<Cell<f64>> = MainCell::new(Cell::new(0.0));
/// In menu or lobby the public pass runs only because the settings menu of this mod is open.
pub static ONLY_FOR_MENU: MainCell<Cell<bool>> = MainCell::new(Cell::new(false));

pub fn frame() -> i32 { FRAME.get() }
pub fn valid() -> bool { *STATUS.borrow() == Status::Ok }
pub fn texture() -> RenderTexture { state(|s| *s.texture) }

il2::icall! { fn active_scene(handle: *mut i32) = "UnityEngine.SceneManagement.SceneManager::GetActiveScene_Injected" }
pub fn scene() -> i32 { let mut h = 0; active_scene(&mut h); h }

// ---- the end of the frame ----------------------------------------------------------------------------------------------------

// Only a coroutine of the game runs at that moment. An own object of a class it already has does: its steps are ours, the coroutines
// of the game with the same class run on.
static C_STEPS: ClassRef = ClassRef::nested(&C_TutorialManager, "<RunTutorial>d__3\0");
static M_NEXT: Method = Method::named(&C_STEPS, "MoveNext\0", 0);
static F_CURRENT: Field = Field::new(&C_STEPS, "<>2__current\0");
static STEPS: MainCell<Held<Obj>> = MainCell::new(Held::new(Obj::NULL));
static HOST: MainCell<Held<GameObject>> = MainCell::new(Held::new(GameObject::NULL));
static BEGUN: MainCell<Cell<bool>> = MainCell::new(Cell::new(false));
static SEEN: MainCell<Cell<(i32, u32)>> = MainCell::new(Cell::new((0, 0)));

patch! { END_OF_FRAME = &M_NEXT, (this: Obj) -> (more: bool); prefix @FIRST {
    if !this.same(STEPS.get()) { return Run; }
    if BEGUN.replace(true) { step(); }
    more = true;
    Skip
} }
fn begin() {
    if HOST.get().alive() { UObject::Destroy(HOST.get()); }
    let host = GameObject::named("SmokescreenRunner");
    host.set_hideFlags(HideFlags::HideAndDontSave);
    UObject::DontDestroyOnLoad(host);
    HOST.set(host);
    let steps = Obj(unsafe { il2::api::object_new(C_STEPS.get()) });
    il2::obj::write_ref(steps.0, F_CURRENT.offset(), WaitForEndOfFrame::new().0, "steps.current");
    STEPS.set(steps);
    BEGUN.set(false);
    host.add::<EventTrigger>().StartCoroutine_IEnumerator(steps); // a script of the game without a life of its own
}
every_frame! { WATCH; {
    // The coroutine is started once, and again if it ever stays away.
    let (last, still) = SEEN.get();
    SEEN.set(if last == frame() { (last, still + 1) } else { (frame(), 0) });
    if !HOST.get().alive() || still >= 120 { SEEN.set((frame(), 0)); begin(); }
} }

fn step() {
    let t = Instant::now();
    FRAME.set(frame() + 1);
    if frame() == 1 { self_check::run(); }
    let status = match guard(look) {
        Ok(s) => s,
        Err(e) if self_check::was_gap() => { log::warn(&format!("Bild ungültig, Regel ohne Ziel: {e}")); Status::Gap(e) }
        Err(e) => { log::warn(&format!("Bildende: {e}")); Status::Error(kind(&e).to_string()) }
    };
    *STATUS.borrow_mut() = status;
    CPU_MS.set(t.elapsed().as_secs_f64() * 1000.0);
    controller::on_frame();
}

fn look() -> Status {
    pass::trees::next_frame(frame());
    if !ENABLED.get() {
        // Off for longer (not only paused for a moment): the textures of the size of the screen go
        if state(|s| { let any = !s.texture.is_null() || !s.flip.is_null(); let since = *s.off_since.get_or_insert_with(Instant::now); any && since.elapsed().as_secs() >= 30 }) { release_targets(); }
        return Status::Off;
    }
    state(|s| s.off_since = None);
    let scene = scene();
    if state(|s| core::mem::replace(&mut s.scene, scene)) != scene {
        state(|s| s.blocked = 2);
        twins::clear();
        pass::trees::clear();
        camera_screens::clear();
        phase::scene_changed();
        rules::scene_changed();
    }
    if state(|s| { let b = s.blocked > 0; s.blocked -= b as u32; b }) { return Status::SceneChange; }

    let (w, h) = (Screen::width(), Screen::height());
    if w <= 0 || h <= 0 { return Status::NoPicture; }
    let Some(rt) = target(w, h) else { return Status::NoTexture };

    let safe = phase::safe_to_copy();
    phase::IN_ROUND.set(!safe);
    let notes = patch_notes::scan(safe);
    let copy_ok = safe && !notes && !registry::any_drawn();
    // The open menu of this mod is part of the finished picture; the pass does not draw it, so the stream runs on and the preview in the
    // menu shows something.
    ONLY_FOR_MENU.set(copy_ok && controller::menu_open());
    if copy_ok && !ONLY_FOR_MENU.get() { copy(rt); MODE.set(Mode::Copy); return Status::Ok; }

    if !safe { release_flip(); }
    let still = NoGc::new(); // the rules keep bare pointers in lists until everything is put back
    let drawn = guard(|| { rules::collect(); stack(rt) });
    pass::restore();
    drop(still);
    if let Err(e) = drawn { panic!("{e}"); }
    MODE.set(Mode::Mask);
    if frame() & 255 == 0 { twins::sweep(frame()); }
    Status::Ok
}

// ---- target ------------------------------------------------------------------------------------------------------------------

fn free(t: RenderTexture) { if t.alive() { t.Release(); UObject::Destroy(t); } }
fn release_flip() { free(state(|s| core::mem::take(&mut s.flip)).get()); }
fn release_targets() { free(state(|s| core::mem::take(&mut s.texture)).get()); release_flip(); }
fn new_texture(name: &str, w: i32, h: i32, depth: i32) -> RenderTexture {
    let t = RenderTexture::new_Int32_Int32_Int32_RenderTextureFormat(w, h, depth, RenderTextureFormat::ARGB32);
    t.set_name(name);
    t.set_hideFlags(HideFlags::HideAndDontSave);
    t
}
fn target(w: i32, h: i32) -> Option<RenderTexture> {
    // Edges as smooth as in the game, so the redrawn picture is as sharp as the real one
    let aa = match QualitySettings::antiAliasing() { n @ (2 | 4 | 8) => n, _ => 1 };
    let (old, size) = state(|s| (*s.texture, s.size));
    if old.alive() && size == (w, h, aa) && old.IsCreated() { return Some(old); }
    free(old);
    state(|s| s.texture = Gc::default());
    let t = new_texture("SmokescreenPublicFrame", w, h, 24);
    t.set_antiAliasing(aa);
    if !t.Create() { log::warn(&format!("RenderTexture {w}x{h} ließ sich nicht anlegen")); return None; }
    state(|s| { s.texture = t.into(); s.size = (w, h, aa); });
    log::info(&format!("Zieltextur {w}x{h}, MSAA {aa}"));
    Some(t)
}

// ---- copy --------------------------------------------------------------------------------------------------------------------

fn copy(rt: RenderTexture) {
    static FLIP: MainCell<Cell<Option<bool>>> = MainCell::new(Cell::new(None));
    // On Direct3D the captured picture is upside down.
    let flip = FLIP.get().unwrap_or_else(|| { let f = SystemInfo::graphicsUVStartsAtTop(); FLIP.set(Some(f)); f });
    let (w, h, aa) = state(|s| s.size);
    if !flip && aa <= 1 { return ScreenCapture::CaptureScreenshotIntoRenderTexture(rt); }
    if !state(|s| s.flip.alive() && s.flip_size == (w, h)) {
        release_flip();
        let t = new_texture("SmokescreenCopyTemp", w, h, 0);
        t.Create();
        state(|s| { s.flip = t.into(); s.flip_size = (w, h); });
    }
    let temp = state(|s| *s.flip);
    ScreenCapture::CaptureScreenshotIntoRenderTexture(temp);
    if flip { Graphics::Blit_Texture_RenderTexture_Vector2_Vector2(temp, rt, Vector2 { x: 1.0, y: -1.0 }, Vector2 { x: 0.0, y: 1.0 }) } else { Graphics::Blit(temp, rt) }
}

// ---- mask --------------------------------------------------------------------------------------------------------------------

/// A camera that only draws when told to.
pub fn hidden_camera(name: &str) -> Camera {
    let o = GameObject::named(name);
    UObject::DontDestroyOnLoad(o);
    o.set_hideFlags(HideFlags::HideAndDontSave);
    let c = o.add::<Camera>();
    c.set_enabled(false);
    c
}
fn proxy() -> Camera {
    let known = state(|s| *s.proxy);
    if known.alive() { return known; }
    let c = hidden_camera("SmokescreenPublicCamera");
    state(|s| s.proxy = c.into());
    c
}
/// Cameras of other mods that show the same to everybody (films before the round). Every other additional camera is missing in public:
/// it could show the finished real picture (so Colorblind lays its grey picture over the game).
const PUBLIC: [&str; 2] = ["Atlas_CinematicCamera", "UTS_IntroFilmCamera"];

/// The cameras that make the picture of the game, by depth: game camera, HUD camera and the known public ones with the same target. A mod
/// that leads both into an own texture (Colorblind) makes that texture the screen.
fn screen_cameras(main: Camera, own: Camera) -> Vec<Camera> {
    let screen = key(main.targetTexture());
    let mut hud = Camera::NULL;
    if let Some(h) = now::hud().filter(|h| h.shown()) {
        let ui = h.UICamera();
        if !ui.alive() { panic!("keine HUD-Kamera"); }
        if crate::raw::live(ui) { hud = ui; } // switched off: the real picture shows no HUD either
    }
    let n = Camera::allCamerasCount();
    let list = state(|s| { if (s.cameras.len() as i32) < n { s.cameras = Arr::refs(&vec![Camera::NULL; n as usize + 8]).into(); } *s.cameras });
    let n = if n > 0 { Camera::GetAllCameras(list) } else { 0 };
    let mut found: Vec<(f32, Camera)> = Vec::with_capacity(4);
    let (mut have_main, mut have_hud) = (false, hud.is_null());
    for c in list.iter().take(n as usize) {
        if !c.alive() || c.same(own) || c.targetDisplay() != 0 { continue; }
        let target = key(c.targetTexture());
        let (is_main, is_hud) = (c.same(main), c.same(hud));
        if !is_main && !is_hud {
            if target != screen && target != 0 { continue; }
            let name = c.name();
            if !PUBLIC.iter().any(|p| name.is(p)) {
                if state(|s| s.unknown_seen.insert(key(c)) && s.unknown.insert(name.to_string())) { log::info(&format!("zusätzliche Bildschirmkamera '{name}' fehlt öffentlich.")); }
                continue;
            }
        } else if target != screen { continue; }
        have_main |= is_main;
        have_hud |= is_hud;
        found.push((c.depth(), c));
    }
    if !have_main { panic!("Spielkamera nicht im Stapel"); }
    if !have_hud { panic!("HUD-Kamera nicht im Stapel"); }
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().map(|c| c.1).collect()
}
il2::icall! { fn clear(depth: bool, color: bool, to: *mut Color, z: f32) = "UnityEngine.GL::GLClear_Injected" }
fn stack(rt: RenderTexture) {
    let Some(main) = Camera::main().live() else { panic!("keine Spielkamera") };
    let own = proxy();
    let list = screen_cameras(main, own);
    let before = RenderTexture::active();
    RenderTexture::set_active(rt);
    let mut black = Color::BLACK;
    clear(true, true, &mut black, 1.0);
    RenderTexture::set_active(before);
    camera_screens::render();
    vision::render();
    for c in list {
        own.CopyFrom(c);
        if let Some(mask) = nightfall::WORLD_MASK.get().filter(|_| c.same(main)) { own.set_cullingMask(mask); }
        own.set_targetTexture(rt);
        own.set_enabled(false);
        own.Render();
    }
    own.set_targetTexture(RenderTexture::NULL);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reasons() {
        for (s, want) in [(Status::Start, "starting"), (Status::Off, "public view off"), (Status::SceneChange, "scene change"), (Status::NoPicture, "no game frame"), (Status::NoTexture, "no texture"),
                          (Status::Error("NullReferenceException".into()), "error: NullReferenceException"), (Status::Gap("UC Stalker.meterText".into()), "rule target missing: UC Stalker.meterText")] { assert_eq!(s.reason(), want); }
        assert_eq!(kind("System.NullReferenceException: Object reference"), "NullReferenceException");
        assert_eq!(kind("keine Spielkamera"), "InvalidOperationException");
    }
}
