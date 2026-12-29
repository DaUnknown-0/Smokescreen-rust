//! Public copies of texts. In the public pass the original is hidden and its copy is drawn in the same place; the copy is never in
//! the real picture. The text of the game itself is not touched.
use crate::pass::{self, trees};
use crate::raw::{self, key, Map, Part};
use crate::{reads, runner};
use game::*;
use il2::prelude::*;

struct Twin {
    original: Gc<TMP_Text>, copy: Gc<TextMeshPro>, copy_object: Gc<GameObject>, renderer: Gc<Renderer>,
    text: Option<String>, rgb: Color32, place: Option<(Vector3, Vector3, Quaternion)>, used: i32,
}
struct State { root: Gc<GameObject>, scene: i32, twins: Map<Twin>, renderers: Map<(Gc<Component>, Gc<Renderer>)> }
static S: MainCell<RefCell<Option<State>>> = MainCell::new(RefCell::new(None));
fn state<R>(f: impl FnOnce(&mut State) -> R) -> R { f(S.borrow_mut().get_or_insert_with(|| State { root: Gc::default(), scene: -1, twins: Map::default(), renderers: Map::default() })) }

impl State {
    fn clear(&mut self) {
        for t in self.twins.values() { t.destroy(); }
        self.twins.clear();
        if self.root.alive() { UObject::Destroy(*self.root); }
        self.root = Gc::default();
    }
    fn root(&mut self) -> Transform {
        let scene = runner::scene();
        if !self.root.alive() || self.scene != scene { self.clear(); self.root = Gc::new(GameObject::named("SmokescreenPublicTwins")); self.scene = scene; }
        self.root.transform()
    }
    fn renderer(&mut self, c: Component) -> Renderer {
        if let Some((_, r)) = self.renderers.get(&key(c)) { if r.alive() { return **r; } }
        if self.renderers.len() > 4096 { self.renderers.clear(); }
        let r = c.get::<Renderer>();
        self.renderers.insert(key(c), (Gc::new(c), Gc::new(r)));
        r
    }
}
impl Twin {
    fn destroy(&self) { if self.copy.alive() { UObject::Destroy(self.copy.object()); } }
    /// The copy lies below an own root at zero; nobody else moves it.
    fn follow(&mut self) {
        let from = self.original.tr();
        let place = (raw::position(from), from.lossyScale(), from.rotation());
        if self.place == Some(place) { return; }
        self.place = Some(place);
        let t = self.copy.tr();
        t.SetPositionAndRotation(place.0, place.2);
        raw::set_scale(t, place.1);
    }
}

pub fn clear() { state(State::clear) }
/// Lets go of twins whose original is gone or that nobody needed for a while.
pub fn sweep(frame: i32) {
    state(|s| s.twins.retain(|_, t| { let keep = t.original.alive() && t.copy.alive() && frame - t.used <= 600; if !keep { t.destroy(); } keep }));
}
pub fn renderer_of(c: impl Is<Component>) -> Renderer { let c = c.up(); state(|s| s.renderer(c)) }
/// Is the text in the real picture at all?
pub fn visible(t: impl Is<TMP_Text>) -> bool { let t: TMP_Text = t.up(); t.alive() && raw::live(t) && pass::is_drawn(renderer_of(t)) }

/// How a text shall look in public. The alpha follows the original unless it is given.
pub struct Public<'a> { pub text: &'a str, pub rgb: Color, pub even_if_hidden: bool, pub alpha: Option<f32> }
/// `text` in `rgb` instead of what stands there.
pub fn text(original: impl Is<TMP_Text>, text: &str, rgb: Color) { set(original, Public { text, rgb, even_if_hidden: false, alpha: None }) }
pub fn set(original: impl Is<TMP_Text>, p: Public) {
    let original: TMP_Text = original.up();
    let seen = visible(original);
    if !seen && !p.even_if_hidden { return; }
    let mut color = original.m_fontColor();
    match p.alpha {
        Some(a) => color.a = a, // a value of its own: always the copy, also for the same text
        None => if (if seen { is(reads::text(original), p.text) } else { p.text.is_empty() }) && near(color, p.rgb) { return },
    }
    // The original with its parts for replacement fonts (the heart) is off in the public pass
    if seen { trees::hide(original.object()); }
    if p.text.is_empty() { return; }
    let frame = runner::frame();
    let Some((renderer, object)) = state(|s| {
        if !s.twins.get(&key(original)).is_some_and(|t| t.copy.alive()) {
            let root = s.root();
            let t = match guard(|| create(original, root)) { Ok(t) => t?, Err(e) => { crate::log::warn(&format!("Textzwilling: {e}")); return None; } };
            s.twins.insert(key(original), t);
        }
        let t = s.twins.get_mut(&key(original))?;
        t.used = frame;
        t.follow();
        let want: Color32 = Color { a: color.a, ..p.rgb }.into();
        if t.text.as_deref() != Some(p.text) || t.rgb != want {
            t.text = Some(p.text.to_string());
            t.rgb = want;
            t.copy.set_text(p.text);
            t.copy.set_color(want.into());
            t.copy.ForceMeshUpdate(false, false);
        }
        Some((*t.renderer, *t.copy_object))
    }) else { return };
    pass::show(renderer);
    for r in trees::of(object).iter() { if !r.same(renderer) { pass::show(r); } }
}
fn is(s: Str, text: &str) -> bool { if s.is_null() { text.is_empty() } else { s.is(text) } }
fn near(a: Color, b: Color) -> bool { (a.r - b.r).abs() < 0.004 && (a.g - b.g).abs() < 0.004 && (a.b - b.b).abs() < 0.004 }

/// The public copy that stands for `original` in this frame, if any.
pub fn copy_of(original: impl Is<TMP_Text>) -> Option<TextMeshPro> {
    let o: TMP_Text = original.up();
    if !o.alive() { return None; }
    state(|s| s.twins.get(&key(o)).filter(|t| t.used == runner::frame() && t.copy.alive()).map(|t| *t.copy))
}
/// Puts the copy back at its original, after the pass has moved that.
pub fn refollow(original: impl Is<TMP_Text>) { let o: TMP_Text = original.up(); if copy_of(o).is_some() { state(|s| if let Some(t) = s.twins.get_mut(&key(o)) { t.follow() }) } }
/// Puts the copy of this frame somewhere else; in the next frame it follows its original again.
pub fn place(original: TMP_Text, position: Vector3, scale: Vector3) {
    if copy_of(original).is_none() { return; }
    state(|s| if let Some(t) = s.twins.get_mut(&key(original)) { let at = t.copy.tr(); raw::set_position(at, position); raw::set_scale(at, scale); t.place = None; })
}

fn create(original: TMP_Text, root: Transform) -> Option<Twin> {
    let object = GameObject::from_ptr(UObject::Instantiate_Object_Transform_Boolean(original.object(), root, true).ptr());
    object.set_name("SmokescreenTwin");
    // Only the text itself and its parts are needed, no children of others
    let t = object.transform();
    for i in (0..t.childCount()).rev() { let c = t.GetChild(i).gameObject(); if !c.get::<TMP_SubMesh>().alive() { UObject::Destroy(c); } }
    let tmp = object.get::<TextMeshPro>();
    if !tmp.alive() { UObject::Destroy(object); return None; }
    // Scripts of others on the copy (effects that set text or colour) are switched off
    for c in object.GetComponents(il2::obj::type_of::<MonoBehaviour>()).iter() { let b = MonoBehaviour::from_ptr(c.ptr()); if b.alive() && !b.same(tmp) { b.set_enabled(false); } }
    object.SetActive(true);
    tmp.set_enableVertexGradient(false);
    let renderer = tmp.get::<Renderer>();
    pass::park(renderer);
    Some(Twin { original: Gc::new(original), copy: Gc::new(tmp), copy_object: Gc::new(object), renderer: Gc::new(renderer), text: None, rgb: Color32::default(), place: None, used: 0 })
}
