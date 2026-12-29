//! The pet of the changed own character. Its pictures are recorded while it is there, and its way is computed as PetBehaviour does:
//! keep a distance, run after, jump over a big gap. Afterwards the made-up pet stays until the real one is in the same place.
//! Recorded only for roles that can change their look. A character that keeps its pet in disguise (Hunter) keeps the real one.
use crate::pass::{self, trees};
use crate::raw::{self, key, Part};
use crate::own_look::{self, Piece};
use game::*;
use il2::prelude::*;

#[derive(Default, Clone)]
struct Cel { parts: Vec<Piece>, flip: bool }
#[derive(Default)]
struct Tape { cels: Vec<Cel>, next: usize, at: f32, /* only pictures out of the change between standing and walking */ rough: bool }
impl Tape {
    fn clear(&mut self) { *self = Tape::default(); }
    fn put(&mut self, room: usize, c: Cel) { if self.cels.len() < room { self.cels.push(c) } else { self.cels[self.next] = c } self.next = (self.next + 1) % room; }
}
const IDLE: usize = 60;
const WALK: usize = 40;
const CEL_TIME: f32 = 0.05;
// The game's values, distances squared
const KEEP_AWAY: f32 = 0.2;
const SNAP: f32 = 2.0;
const PULL: f32 = 6.0;
const WALKS: f32 = 0.01;
const MEET: f32 = 0.01;
const FOLLOW_LIMIT: f32 = 30.0;

#[derive(Default)]
struct State {
    idle: Tape, walk: Tape, own: Gc<PetBehaviour>, foreign: usize, judged: Gc<PetBehaviour>, judged_own: bool, judged_look: Gc<SpriteRenderer>,
    at: Vector2, speed: Vector2, to_feet: Vector2, depth: f32, noted: f32, stepped: f32, clock: f32, since: f32, turned: f32,
    left: bool, walking: bool, seen: bool, following: bool,
}
static S: MainCell<RefCell<Option<State>>> = MainCell::new(RefCell::new(None));
fn state<R>(f: impl FnOnce(&mut State) -> R) -> R { f(S.borrow_mut().get_or_insert_with(State::default)) }
pub fn reset() { *S.borrow_mut() = None; }

/// Usual state: record, or still show the made-up pet after a transformation.
pub fn normal(me: PlayerControl, c: CosmeticsLayer, record: bool, part: &mut usize) {
    let pet = c.currentPet();
    let there = pet.alive() && pet.shown();
    let now = engine::time();
    let draw = state(|s| {
        if !s.following { return false; }
        let mine = there && (s.own.same(pet) || key(pet) != s.foreign || now - s.since > 3.0);
        if now - s.stepped > 0.5 || now - s.since > FOLLOW_LIMIT || mine && (raw::position(pet.tr()).xy() - s.at).sqr_magnitude() < MEET { s.following = false; s.seen = false; }
        s.following
    });
    if draw { if there { trees::hide(pet.object()); } return self::draw(me, now, part); }
    if !there { return state(|s| s.seen = false); }
    if record { note(pet, now); }
}

/// In disguise, but with the own unchanged pet? Then it stays where it is.
pub fn keep(c: CosmeticsLayer, outfit: NetworkedPlayerInfo_PlayerOutfit) -> bool {
    let pet = c.currentPet();
    if !pet.alive() || c.ColorId() != outfit.ColorId() { return false; }
    state(|s| {
        if !s.judged.same(pet) {
            s.judged = Gc::new(pet);
            let data = pet.Data();
            s.judged_own = data.alive() && data.ProductId().units() == outfit.PetId().units();
            s.judged_look = Gc::new(if s.judged_own { pet.renderers().iter().next().unwrap_or(SpriteRenderer::NULL) } else { SpriteRenderer::NULL });
        }
        if !s.judged_own || !s.judged_look.alive() || raw::tint(*s.judged_look).a < 0.95 { return false; }
        s.following = false;
        s.seen = false;
        true
    })
}

/// Transformed: the pet the game shows is hidden already.
pub fn private(me: PlayerControl, c: CosmeticsLayer, part: &mut usize) {
    let now = engine::time();
    let any = state(|s| {
        s.foreign = c.currentPet().live().map_or(0, key);
        s.since = now;
        if s.idle.cels.is_empty() && s.walk.cels.is_empty() { return false; } // no pet, or the round has only just begun
        if now - s.stepped > 0.5 { s.at = me.GetTruePosition() - s.to_feet; s.speed = Vector2::ZERO; s.walking = false; s.stepped = now; }
        s.following = true;
        true
    });
    if any { draw(me, now, part); }
}

fn note(pet: PetBehaviour, now: f32) {
    let p = raw::position(pet.tr());
    let here = p.xy();
    let go = state(|s| {
        let dt = now - s.noted;
        if s.seen && s.own.same(pet) && dt < 0.0001 { return false; }
        if !s.own.same(pet) { s.own = Gc::new(pet); s.seen = false; s.to_feet = pet.GetTruePosition() - here; }
        s.speed = if s.seen && dt < 0.5 { (here - s.at) / dt } else { Vector2::ZERO };
        s.at = here;
        s.depth = p.z - p.y / 1000.0;
        s.noted = now;
        s.stepped = now;
        s.seen = true;
        let moving = s.speed.sqr_magnitude() > WALKS;
        if moving != s.walking { s.walking = moving; s.turned = now; }
        // Shortly after starting or stopping some pets still show the old picture (a bat has to land first). Such pictures only as long
        // as there are no better ones.
        let settled = now - s.turned > if s.walking { 0.15 } else { 0.8 };
        let tape = if s.walking { &mut s.walk } else { &mut s.idle };
        if now - tape.at < CEL_TIME * 0.9 { return false; }
        if settled && tape.rough { tape.clear(); }
        if !settled { if !tape.cels.is_empty() && !tape.rough { return false; } tape.rough = true; }
        tape.at = now;
        true
    });
    if !go { return; }
    let mut cel = Cel::default();
    for r in trees::of(pet.object()).iter() {
        if !r.alive() || !raw::enabled(r) || !r.shown() || pass::is_hidden(r) { continue; }
        let r = r.obj().cast::<SpriteRenderer>();
        if !r.is_null() { cel.parts.extend(own_look::read(r, p)); }
    }
    let Some(first) = cel.parts.first() else { return };
    cel.flip = first.flip_x;
    state(|s| { s.left = cel.flip; if s.walking { s.walk.put(WALK, cel) } else { s.idle.put(IDLE, cel) } });
}

impl State {
    fn step(&mut self, feet: Vector2, dt: f32) {
        let way = feet - (self.at + self.to_feet);
        let far = way.sqr_magnitude();
        if far > SNAP { self.at = self.at + way; self.speed = Vector2::ZERO; return; }
        let ease = 0.8f32.powf(dt / 0.02);
        self.speed = if far > KEEP_AWAY { self.speed * ease + way * (PULL * (1.0 - ease)) } else { self.speed * 0.7f32.powf(dt / 0.02) };
        self.at = self.at + self.speed * dt;
    }
}
fn draw(me: PlayerControl, now: f32, part: &mut usize) {
    let feet = me.GetTruePosition();
    let (cel, left, root) = state(|s| {
        let mut dt = now - s.stepped;
        s.stepped = now;
        while dt > 0.0 { s.step(feet, dt.min(0.05)); dt -= 0.05; }
        let moving = s.speed.sqr_magnitude() > WALKS;
        if moving != s.walking { s.walking = moving; s.clock = now; }
        if s.speed.x < -0.1 { s.left = true } else if s.speed.x > 0.1 { s.left = false }
        let (tape, room) = if s.walking && !s.walk.cels.is_empty() || s.idle.cels.is_empty() { (&s.walk, WALK) } else { (&s.idle, IDLE) };
        let n = tape.cels.len();
        let first = if n < room { 0 } else { tape.next };
        let i = (((now - s.clock) / CEL_TIME) as i32).max(0) as usize % n;
        (tape.cels[(first + i) % n].clone(), s.left, v3(s.at.x, s.at.y, s.at.y / 1000.0 + s.depth))
    });
    for p in cel.parts.iter().filter(|p| p.sprite.alive()) {
        let r = own_look::put(*part, p, root);
        *part += 1;
        if cel.flip != left { r.set_flipX(!p.flip_x); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn follows_like_the_game() {
        let mut s = State::default();
        s.step(v2(2.0, 0.0), 0.02); // far away: jumps
        assert_eq!((s.at, s.speed), (v2(2.0, 0.0), Vector2::ZERO));
        s.step(v2(2.3, 0.0), 0.02); // close: stays
        assert_eq!(s.at, v2(2.0, 0.0));
        for _ in 0..200 { s.step(v2(3.0, 0.0), 0.02); } // in between: comes up to the distance and stops
        let d = (v2(3.0, 0.0) - s.at).sqr_magnitude();
        assert!(d <= KEEP_AWAY + 0.01 && d > 0.05, "{d}");
        assert!(s.speed.magnitude() < 0.1);
    }
    #[test]
    fn tape_runs_in_a_ring() {
        let mut t = Tape::default();
        for i in 0..5 { t.put(3, Cel { parts: Vec::new(), flip: i % 2 == 0 }); }
        assert_eq!((t.cels.len(), t.next), (3, 2));
        assert_eq!(t.cels.iter().map(|c| c.flip).collect::<Vec<_>>(), [false, true, true]);
    }
}
