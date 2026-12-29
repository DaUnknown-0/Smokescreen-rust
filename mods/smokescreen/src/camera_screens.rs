//! Camera monitors: the screens in the minigame show textures that cameras of the game have drawn before, with the real name colours and
//! target outlines. For the public pass these cameras draw once more with the same mask into own textures, and the monitors show those.
use crate::pass;
use crate::raw::{self, key, Map, MAIN_TEX};
use crate::runner;
use game::*;
use il2::prelude::*;

struct Feed { source: Gc<Camera>, _original: Gc<RenderTexture>, copy: Gc<RenderTexture>, size: (i32, i32) }
#[derive(Default)]
struct State {
    game: usize, frame: i32,
    /// renderer, material and the texture it shows
    monitors: Vec<(Gc<Renderer>, Gc<Material>, usize)>,
    sources: Map<Gc<Camera>>, feeds: Map<Feed>, active: Vec<usize>, proxy: Gc<Camera>,
}
static S: MainCell<RefCell<Option<State>>> = MainCell::new(RefCell::new(None));
fn state<R>(f: impl FnOnce(&mut State) -> R) -> R { f(S.borrow_mut().get_or_insert_with(State::default)) }
fn free(t: RenderTexture) { if t.alive() { t.Release(); UObject::Destroy(t); } }

/// Notes which materials of the open minigame show the texture of a camera.
pub fn collect(game: Minigame) {
    let frame = runner::frame();
    // Read again when it opens and then every 30 frames: minigames exchange textures later too
    if state(|s| s.game != key(game) || frame - s.frame >= 30) {
        let mut monitors = Vec::new();
        for r in game.all_in_children::<Renderer>(true).iter() {
            let m = r.sharedMaterial();
            if !m.alive() || !raw::has(m, MAIN_TEX.id()) { continue; }
            let t = m.GetTexture_Int32(MAIN_TEX.id());
            if !t.alive() { continue; }
            let t = t.obj().cast::<RenderTexture>();
            if !t.is_null() { monitors.push((Gc::new(r), Gc::new(m), key(t))); }
        }
        // Also cameras that are off and that the minigame draws itself
        let mut sources = Map::default();
        if !monitors.is_empty() {
            for c in UObject::find_all::<Camera>(false).iter().filter(|c| c.alive()) {
                let t = c.targetTexture();
                if t.alive() && monitors.iter().any(|m| m.2 == key(t)) { sources.insert(key(t), Gc::new(c)); }
            }
        }
        state(|s| { s.game = key(game); s.frame = frame; s.monitors = monitors; s.sources = sources; });
    }
    state(|s| {
        s.active.clear();
        for (t, c) in &s.sources {
            if !c.alive() { continue; }
            let target = c.targetTexture();
            if !target.alive() || key(target) != *t { continue; }
            let size = (target.width(), target.height());
            if !s.feeds.get(t).is_some_and(|f| f.copy.alive() && f.size == size) {
                if let Some(old) = s.feeds.remove(t) { free(*old.copy); }
                let copy = RenderTexture::new_RenderTextureDescriptor(target.descriptor());
                copy.set_name("SmokescreenPublicMonitor");
                copy.set_hideFlags(HideFlags::HideAndDontSave);
                copy.Create();
                s.feeds.insert(*t, Feed { source: c.clone(), _original: target.into(), copy: copy.into(), size });
            }
            if let Some(f) = s.feeds.get_mut(t) { f.source = c.clone(); }
            s.active.push(*t);
        }
    })
}

/// After all rules, before the stack of cameras.
pub fn render() {
    let (blank, feeds, monitors) = state(|s| {
        let active = core::mem::take(&mut s.active);
        let blank: Vec<Renderer> = s.monitors.iter().filter(|m| !active.contains(&m.2)).map(|m| *m.0).collect();
        let feeds: Vec<(usize, Camera, RenderTexture)> = active.iter().filter_map(|t| s.feeds.get(t).map(|f| (*t, *f.source, *f.copy))).collect();
        (blank, feeds, if active.is_empty() { Vec::new() } else { s.monitors.iter().map(|m| (*m.1, m.2)).collect::<Vec<_>>() })
    });
    // A monitor whose camera cannot be drawn again stays empty in public.
    for r in blank { pass::hide(r); }
    if feeds.is_empty() { return; }
    let mut proxy = state(|s| *s.proxy);
    if !proxy.alive() { proxy = runner::hidden_camera("SmokescreenMonitorCamera"); state(|s| s.proxy = proxy.into()); }
    for (t, source, copy) in feeds {
        if !source.alive() || !copy.alive() { continue; }
        proxy.CopyFrom(source);
        proxy.set_targetTexture(copy);
        proxy.Render();
        for (m, shows) in &monitors { if *shows == t { pass::texture(*m, MAIN_TEX.id(), copy); } }
    }
    proxy.set_targetTexture(RenderTexture::NULL);
}
pub fn clear() {
    let Some(s) = S.borrow_mut().take() else { return };
    for f in s.feeds.values() { free(*f.copy); }
    state(|n| n.proxy = s.proxy);
}
