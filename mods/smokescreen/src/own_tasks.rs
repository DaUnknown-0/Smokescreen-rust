//! The task list of a player whose role takes tasks away or adds others. Line, state and map points of every task given are
//! remembered. Given is what stands in NetworkedPlayerInfo.Tasks. When one of them is missing in the real list, the stream shows the
//! line remembered; tasks that were not given are missing in public. For everybody who still has his tasks nothing changes.
use crate::pass::{self, trees};
use crate::raw::{self, ms, Part};
use crate::{names, rules, self_check};
use common::now;
use game::*;
use il2::prelude::*;
use std::collections::HashSet;

#[derive(Default, Clone)]
struct Entry { id: u32, kind: u8, done: bool, live: bool, line: Option<String>, places: Vec<Vector2> }
#[derive(Default)]
struct State { list: Vec<Entry>, /* lines of tasks that were not given */ foreign: HashSet<String>, /* lines of given ones that are there */ present: HashSet<String>, ship: Gc<ShipStatus>, read: Option<usize>, differs: bool, marks: Vec<Gc<SpriteRenderer>> }
static S: MainCell<RefCell<Option<State>>> = MainCell::new(RefCell::new(None));
fn state<R>(f: impl FnOnce(&mut State) -> R) -> R { f(S.borrow_mut().get_or_insert_with(State::default)) }

/// How many tasks were given when the list was read last.
pub fn read_count() -> Option<usize> { state(|s| s.read) }
/// The real list is not the one given.
pub fn differs() -> bool { state(|s| s.differs) }
pub fn reset() { if let Some(s) = S.borrow_mut().take() { for r in &s.marks { if r.alive() { UObject::Destroy(r.object()); } } } }

fn line_of(t: impl Is<PlayerTask>) -> String { let t: PlayerTask = t.up(); names::written(|b| t.AppendTaskText(b)).trim_matches(['\r', '\n']).to_string() }
/// A template without consoles has no point on the map.
fn locate(e: &mut Entry, t: NormalPlayerTask) { if let Ok(l) = guard(|| t.Locations().copy()) { if !l.is_empty() { e.places = l; } } }

/// Reads the list again. Called as soon as the real text of the list or the tasks given have changed.
pub fn read(me: PlayerControl) {
    let given: Vec<_> = now::data(me).map(|d| d.Tasks().copy()).unwrap_or_default();
    let ship = ShipStatus::Instance();
    if !ship.alive() { reset(); return state(|s| s.read = Some(given.len())); }
    if !state(|s| s.ship.same(ship)) { reset(); state(|s| s.ship = Gc::new(ship)); }
    let mut list = state(|s| core::mem::take(&mut s.list));
    if given.is_empty() { for e in &mut list { e.live = false; } } else {
        list = given.iter().filter(|i| !i.is_null()).map(|i| {
            let known = list.iter().find(|o| o.id == i.Id() && o.kind == i.TypeId()).cloned();
            Entry { done: i.Complete(), live: false, ..known.unwrap_or(Entry { id: i.Id(), kind: i.TypeId(), ..Default::default() }) }
        }).collect();
    }
    let (mut foreign, mut present) = (HashSet::new(), HashSet::new());
    for t in me.myTasks().copy() {
        if !t.alive() { continue; }
        let t = t.obj().cast::<NormalPlayerTask>();
        if t.is_null() { continue; }
        let (line, id) = (line_of(t), t.Id());
        let Some(e) = list.iter_mut().find(|e| !given.is_empty() && e.id == id) else { if !line.is_empty() { foreign.insert(line); } continue };
        e.live = true;
        if !line.is_empty() { present.insert(line.clone()); }
        e.line = Some(line);
        if e.places.is_empty() || t.LocationDirty() || e.done != t.IsComplete() { locate(e, t); }
    }
    // Switched on when the tasks were gone already: take what another player was given. Everybody has a list of this kind, and
    // nothing in it is a secret.
    if list.is_empty() && ms() - rules::intro_ended_at() > 4000 {
        if let Some(d) = now::players().into_iter().filter(|p| p.PlayerId() != me.PlayerId()).filter_map(now::data).find(|d| d.Tasks().len() > 0) {
            list.extend(d.Tasks().iter().filter(|i| !i.is_null()).map(|i| Entry { id: i.Id(), kind: i.TypeId(), ..Default::default() }));
        }
    }
    let mut missing = false;
    for e in list.iter_mut().filter(|e| !e.live) {
        missing = true;
        if e.line.is_some() { continue; }
        // Never seen: text and place from the template of the map
        let plan = ship.GetTaskById(e.kind);
        e.line = Some(if plan.alive() { line_of(plan) } else { String::new() });
        if plan.alive() { locate(e, plan); }
    }
    state(|s| { s.differs = missing || !foreign.is_empty(); s.list = list; s.foreign = foreign; s.present = present; s.read = Some(given.len()); });
}

/// (done, total) for the tab and the role line when what was given has been emptied.
pub fn count() -> (i32, i32) { state(|s| (s.list.iter().filter(|e| e.done).count() as i32, s.list.len() as i32)) }

/// The tasks in the public list: the lines given, then everything that is no task (sabotages).
pub fn rebuild(text: &str) -> String { state(|s| s.rebuild(text)) }
impl State {
    fn rebuild(&self, text: &str) -> String {
        let own = self.list.iter().filter_map(|e| e.line.as_deref()).filter(|l| !l.is_empty());
        let rest = text.split('\n').map(|l| l.trim_end_matches('\r')).filter(|l| !l.is_empty() && !self.foreign.contains(*l) && !self.present.contains(*l));
        own.chain(rest).flat_map(|l| [l, "\n"]).collect()
    }
}

/// The yellow points on the map, as in the public list. The red ones of sabotages stay.
pub fn marks(map: MapBehaviour) {
    if !differs() { return; }
    let overlay = map.taskOverlay();
    if !overlay.alive() || !overlay.shown() { return; }
    let pool = overlay.icons();
    if !pool.alive() { self_check::gap("MapTaskOverlay.icons"); }
    for icon in pool.activeChildren().copy() {
        if !icon.alive() { continue; }
        let icon = icon.obj().cast::<PooledMapIcon>();
        if !icon.is_null() && icon.rend().alive() && raw::tint(icon.rend()).g > 0.3 { trees::hide(icon.object()); } // yellow: task, red: sabotage
    }
    let prefab = pool.Prefab().obj().cast::<PooledMapIcon>();
    if !prefab.alive() { self_check::gap("ObjectPoolBehavior.Prefab"); }
    let scale = ShipStatus::Instance().MapScale();
    let places: Vec<Vector2> = state(|s| s.list.iter().filter(|e| !e.done).flat_map(|e| e.places.iter().copied()).collect());
    for (i, at) in places.into_iter().enumerate() {
        let known = state(|s| s.marks.get(i).map(|m| **m));
        let r = match known.and_then(|r| r.live()) { Some(r) => r, None => { let r = new_mark(prefab, pool.tr()); state(|s| if i < s.marks.len() { s.marks[i] = Gc::new(r) } else { s.marks.push(Gc::new(r)) }); r } };
        let t = r.tr();
        raw::set_local_position(t, v3(at.x / scale, at.y / scale, -1.0));
        raw::set_scale(t, Vector3::ONE * prefab.NormalSize());
        pass::show(r);
    }
}
fn new_mark(prefab: PooledMapIcon, parent: Transform) -> SpriteRenderer {
    let o = GameObject::named("SmokescreenTaskMark");
    o.set_layer(prefab.object().layer());
    o.transform().SetParent_Transform_Boolean(parent, false);
    let r = o.add::<SpriteRenderer>();
    let from = prefab.rend();
    r.set_sprite(from.sprite());
    r.set_sharedMaterial(from.sharedMaterial());
    r.set_sortingLayerID(from.sortingLayerID());
    r.set_sortingOrder(from.sortingOrder());
    r.set_color(Color::YELLOW);
    pass::park(r);
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn list_is_put_together_again() {
        let line = |l: &str| Entry { line: Some(l.into()), ..Default::default() };
        let s = State {
            list: vec![line("Electrical: Fix Wiring (1/3)"), line(""), line("Admin: Swipe Card"), Entry::default()],
            foreign: ["MedBay: Fake".to_string()].into(), present: ["Admin: Swipe Card".to_string()].into(), ..Default::default()
        };
        assert_eq!(s.rebuild("Admin: Swipe Card\r\nMedBay: Fake\n\nFix Lights (0%)\n"), "Electrical: Fix Wiring (1/3)\nAdmin: Swipe Card\nFix Lights (0%)\n");
        assert_eq!(State::default().rebuild("a\nb"), "a\nb\n");
    }
}
