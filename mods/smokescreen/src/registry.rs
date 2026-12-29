//! What other mods have announced: renderers or whole trees that only the local player sees because of his role (AppDomain delegates,
//! see lib.rs). Destroyed ones clear themselves away.
use crate::pass::{self, trees};
use crate::raw::{self, key, Map, Part};
use game::*;
use il2::prelude::*;

#[derive(Default)]
struct State { renderers: Map<Gc<Renderer>>, trees: Map<Gc<GameObject>>, sweep_at: usize }
static S: MainCell<RefCell<Option<State>>> = MainCell::new(RefCell::new(None));
fn state<R>(f: impl FnOnce(&mut State) -> R) -> R { f(S.borrow_mut().get_or_insert_with(|| State { sweep_at: 256, ..Default::default() })) }
impl State {
    fn sweep(&mut self) { self.renderers.retain(|_, r| r.alive()); self.trees.retain(|_, o| o.alive()); }
    /// Without a running pass (stream window off) nobody else clears the lists.
    fn grown(&mut self) { if self.renderers.len() + self.trees.len() >= self.sweep_at { self.sweep(); self.sweep_at = 256.max(2 * (self.renderers.len() + self.trees.len())); } }
}
pub fn add_renderer(r: Renderer) { if r.alive() { state(|s| { s.grown(); s.renderers.insert(key(r), Gc::new(r)); }) } }
pub fn add_tree(o: GameObject) { if o.alive() { state(|s| { s.grown(); s.trees.insert(key(o), Gc::new(o)); }) } }

pub fn apply() {
    state(|s| {
        s.sweep();
        for r in s.renderers.values() { pass::hide(**r); }
        for o in s.trees.values() { trees::hide(**o); }
    })
}
/// Is something of it in the real picture right now? Then even in the lobby the finished picture may not be taken over.
pub fn any_drawn() -> bool {
    state(|s| s.renderers.values().any(|r| r.alive() && r.shown() && pass::is_drawn(**r)) || s.trees.values().any(|o| o.alive() && raw::in_scene(**o) && trees::of(**o).iter().any(pass::is_drawn)))
}
