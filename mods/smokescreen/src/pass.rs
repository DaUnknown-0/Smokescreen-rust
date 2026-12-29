//! Everything that is only different in the public pass goes through here. The former value is written down and put back by
//! `restore()`, in the same end of frame: neither the game nor the next real picture ever sees a changed value.
//! Hiding is Renderer.forceRenderingOff: it stops the drawing only, without OnDisable, culling or collisions.
use crate::raw::{self, key, Part, Set};
use game::*;
use il2::prelude::*;

enum Undo {
    Hidden(Renderer), Shown(Renderer), Switched(Renderer),
    Keyword(Material, &'static str, bool), Float(Material, i32, f32), Color(Material, i32, Color), Texture(Material, i32, Texture),
    Tint(SpriteRenderer, Color), Sprite(SpriteRenderer, Sprite), Position(Transform, Vector3), Scale(Transform, Vector3), Text(TMP_Text, Color),
}
impl Undo {
    fn back(self) {
        match self {
            Undo::Hidden(r) => if r.alive() { raw::set_off(r, false) },
            Undo::Shown(r) => if r.alive() { raw::set_off(r, true) },
            Undo::Switched(r) => if r.alive() { raw::set_enabled(r, false) },
            Undo::Keyword(m, name, on) => if m.alive() { set_keyword(m, name, on) },
            Undo::Float(m, id, v) => if m.alive() { raw::set_number(m, id, v) },
            Undo::Color(m, id, v) => if m.alive() { raw::set_color(m, id, v) },
            Undo::Texture(m, id, v) => if m.alive() { m.SetTexture_Int32_Texture(id, v) },
            Undo::Tint(r, v) => if r.alive() { raw::set_tint(r, v) },
            Undo::Sprite(r, v) => if r.alive() { r.set_sprite(v) },
            Undo::Position(t, v) => if t.alive() { raw::set_local_position(t, v) },
            Undo::Scale(t, v) => if t.alive() { raw::set_scale(t, v) },
            Undo::Text(t, v) => if t.alive() { t.set_color(v); t.ForceMeshUpdate(false, false) },
        }
    }
}
struct State { undo: Vec<Undo>, hidden: Set }
static S: MainCell<RefCell<Option<State>>> = MainCell::new(RefCell::new(None));
fn state<R>(f: impl FnOnce(&mut State) -> R) -> R { f(S.borrow_mut().get_or_insert_with(|| State { undo: Vec::with_capacity(512), hidden: Set::default() })) }
fn note(u: Undo) { state(|s| s.undo.push(u)) }

pub fn hide(r: impl Is<Renderer>) {
    let r: Renderer = r.up();
    if !r.alive() || !state(|s| s.hidden.insert(key(r))) || raw::off(r) { return; }
    raw::set_off(r, true);
    note(Undo::Hidden(r));
}
/// Has a rule hidden this renderer in the running pass?
pub fn is_hidden(r: impl Is<Renderer>) -> bool { state(|s| s.hidden.contains(&key(r.up()))) }
/// An own renderer that is disabled outside of the pass, so that mods looking for visible renderers do not find it either.
pub fn switch_on(own: impl Is<Renderer>) { let r = own.up(); if r.alive() { raw::set_enabled(r, true); note(Undo::Switched(r)); } }
/// Draws a twin (otherwise always off) in the public pass.
pub fn show(twin: impl Is<Renderer>) { let r = twin.up(); if r.alive() { raw::set_off(r, false); note(Undo::Shown(r)); } }
/// How a twin stands outside of the pass.
pub fn park(twin: impl Is<Renderer>) { let r = twin.up(); if r.alive() { raw::set_enabled(r, true); raw::set_off(r, true); } }
pub fn is_drawn(r: Renderer) -> bool { r.alive() && raw::enabled(r) && !raw::off(r) }

pub fn float(m: Material, id: i32, v: f32) {
    if !m.alive() { return; }
    let old = raw::number(m, id);
    if old != v { note(Undo::Float(m, id, old)); raw::set_number(m, id, v); }
}
pub fn keyword(m: Material, name: &'static str, on: bool) {
    if !m.alive() { return; }
    let old = m.IsKeywordEnabled(name);
    if old != on { note(Undo::Keyword(m, name, old)); set_keyword(m, name, on); }
}
fn set_keyword(m: Material, name: &str, on: bool) { if on { m.EnableKeyword(name) } else { m.DisableKeyword(name) } }
/// C# calls two colours equal when they differ by less than this.
fn same(a: Color, b: Color) -> bool { let d = |x: f32, y: f32| (x - y) * (x - y); d(a.r, b.r) + d(a.g, b.g) + d(a.b, b.b) + d(a.a, b.a) < 1e-10 }
pub fn color(m: Material, id: i32, v: Color) {
    if !m.alive() { return; }
    let old = raw::color(m, id);
    if !same(old, v) { note(Undo::Color(m, id, old)); raw::set_color(m, id, v); }
}
pub fn texture(m: Material, id: i32, v: impl Is<Texture>) {
    if !m.alive() { return; }
    note(Undo::Texture(m, id, m.GetTexture_Int32(id)));
    m.SetTexture_Int32_Texture(id, v);
}
pub fn tint(r: SpriteRenderer, v: Color) {
    if !r.alive() { return; }
    let old = raw::tint(r);
    if !same(old, v) { note(Undo::Tint(r, old)); raw::set_tint(r, v); }
}
pub fn sprite(r: SpriteRenderer, v: Sprite) {
    if !r.alive() { return; }
    let old = r.sprite();
    if !old.same(v) { note(Undo::Sprite(r, old)); r.set_sprite(v); }
}
/// Only for objects without physics.
pub fn local_position(t: Transform, v: Vector3) { if t.alive() { note(Undo::Position(t, raw::local_position(t))); raw::set_local_position(t, v); } }
pub fn local_scale(t: Transform, v: Vector3) { if t.alive() { note(Undo::Scale(t, raw::scale(t))); raw::set_scale(t, v); } }
/// The mesh is rebuilt at once, and again when the colour goes back.
pub fn text_color(t: TMP_Text, v: Color) {
    if !t.alive() { return; }
    let old = t.m_fontColor();
    if !same(old, v) { note(Undo::Text(t, old)); t.set_color(v); t.ForceMeshUpdate(false, false); }
}

/// Puts every value back, the last change first. One that throws does not stop the others.
pub fn restore() {
    let mut list = state(|s| { s.hidden.clear(); core::mem::take(&mut s.undo) });
    while !list.is_empty() { let _ = guard(|| while let Some(u) = list.pop() { u.back() }); }
    state(|s| s.undo = list);
}

/// The renderers below an object. Read again at once when something is added anywhere in its hierarchy, otherwise every eighth
/// frame (components added later).
pub mod trees {
    use super::*;
    use crate::raw::Map;
    struct Tree { _object: Gc<GameObject>, transform: Gc<Transform>, list: Gc<Arr<Renderer>>, frame: i32, children: i32, total: i32 }
    static CACHE: MainCell<RefCell<Option<Map<Tree>>>> = MainCell::new(RefCell::new(None));
    static FRAME: MainCell<Cell<i32>> = MainCell::new(Cell::new(0));

    pub fn next_frame(f: i32) { FRAME.set(f); if let Some(c) = CACHE.borrow_mut().as_mut() { if c.len() > 4096 { c.clear(); } } }
    pub fn clear() { *CACHE.borrow_mut() = None; }
    pub fn of(o: GameObject) -> Arr<Renderer> {
        if !o.alive() { return Arr::NULL; }
        let mut cache = CACHE.borrow_mut();
        let cache = cache.get_or_insert_with(Map::default);
        // At first in turns, so that not every tree is read again in the same frame
        let turn = (cache.len() & 7) as i32;
        let e = cache.entry(key(o)).or_insert_with(|| Tree { _object: Gc::new(o), transform: Gc::new(raw::transform_of(o)), list: Gc::new(Arr::NULL), frame: i32::MIN / 2, children: 0, total: 0 });
        let (frame, children, total) = (FRAME.get(), raw::child_count(*e.transform), e.transform.hierarchyCount());
        if frame - e.frame >= 8 || e.children != children || e.total != total {
            let first = e.frame < 0;
            *e = Tree { list: Gc::new(o.all_in_children::<Renderer>(true)), frame: if first { frame - turn } else { frame }, children, total, _object: core::mem::take(&mut e._object), transform: core::mem::take(&mut e.transform) };
        }
        *e.list
    }
    /// Not drawn in the public pass, with everything below it.
    pub fn hide(o: GameObject) { if o.alive() && raw::in_scene(o) { for r in of(o).iter() { super::hide(r); } } }
}
/// `trees::hide` for a component; null and destroyed ones are fine.
pub fn hide_tree(c: impl Is<Component>) { let c: Component = c.up(); if c.alive() { trees::hide(c.object()); } }
