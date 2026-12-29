//! The own character when it looks different in a way only its role can (Morphling, Ninja, roles of other mods): the stream shows
//! it as it usually looks. That look is learned while the character wears it: for every body picture (walk cycle, direction) the
//! sprites beside it are noted. In the public pass these parts are drawn through own renderers that are otherwise disabled. The
//! character of the game is never changed. The pet beside it: own_pet.rs. What hits everybody (Camouflager, Mushroom Mixup) stays.
use crate::pass::{self, trees};
use crate::raw::{self, key, Map, Part as _};
use crate::tor_now::Tor;
use crate::{foreign, own_pet, reads, runner, self_check, twins};
use common::now;
use game::*;
use il2::prelude::*;
use std::collections::HashMap;

/// What one renderer shows, measured from the feet of the character.
#[derive(Clone)]
pub struct Piece {
    pub sprite: Gc<Sprite>, offset: Vector3, scale: Vector3, rot: Quaternion, pub flip_x: bool, flip_y: bool, tint: Color, mat: Gc<Material>,
    layer: i32, sort_layer: i32, order: i32, mask: SpriteMaskInteraction,
}
struct Pose { _key: Gc<Sprite>, parts: Vec<Piece>, frame: i32 }
struct Copy { _of: Gc<Renderer>, copy: Gc<Material>, source: Gc<Material>, body: Color }
#[derive(Default)]
struct State {
    poses: HashMap<(usize, bool), Pose>, last: Option<(usize, bool)>, materials: Map<Copy>, spots: Map<(Vector3, Vector3)>,
    stage: Vec<Gc<SpriteRenderer>>, stage_root: Gc<GameObject>,
    /// Name of the colour below the character, when the game shows it
    badge: Option<(String, Color)>,
    root: Vector3, look: Option<(i32, usize)>, look_frame: i32, look_default: bool, light: (Gc<GameObject>, Gc<Renderer>),
    private: bool, name: String, suit: Color,
}
static S: MainCell<RefCell<Option<State>>> = MainCell::new(RefCell::new(None));
fn state<R>(f: impl FnOnce(&mut State) -> R) -> R { f(S.borrow_mut().get_or_insert_with(State::default)) }
const REFRESH: i32 = 60;
const PREPARED: usize = 14;

/// The own character is changed in this frame in a way only its role can.
pub fn private() -> bool { state(|s| s.private) }
pub fn name() -> String { state(|s| s.name.clone()) }
/// Body colour of the usual look
pub fn suit() -> Color { state(|s| if s.suit == Color::default() { Color::GRAY } else { s.suit }) }

pub fn reset() {
    let old = S.borrow_mut().take(); // not in the `if`: it would stay borrowed
    if let Some(s) = old {
        for m in s.materials.values() { if m.copy.alive() { UObject::Destroy(*m.copy); } }
        if s.stage_root.alive() { UObject::Destroy(*s.stage_root); }
        // Name and colour stay as they are until the next look
        state(|n| { n.name = s.name; n.suit = s.suit; });
    }
    own_pet::reset();
}

/// Has the local player a role that can change its look?
fn shape_role(tor: &Tor) -> bool {
    use foreign::Ask;
    static ROLES: [Ask; 7] = [
        Ask::new("UnknownsCollection.Werewolf", "IsLocalWerewolf"),
        Ask::new("UnknownsCollection.Hunter", "IsLocalHunter"), // the crew sees this costume, the stream does not name him all the same
        Ask::new("UnknownsCollection.Copycat", "IsLocalCopycat"), Ask::new("UnknownsCollection.Skinwalker", "IsLocalSkinwalker"),
        Ask::new("UnknownsCollection.Scout", "IsLocalScout"), Ask::new("UnknownsCollection.Shade", "IsLocalShade"),
        Ask::new("UnknownsHalloween.Xenomorph", "IsLocalXenomorph"),
    ];
    tor.is(tor.ninja) || tor.is(tor.morphling) || ROLES.iter().any(|a| a.known() && a.yes())
}
fn everyone_disguised(tor: &Tor) -> bool { tor.camouflage_timer > 0.0 || now::mushroom_mixup() }

/// Does the character wear body colour and hat of its default look?
fn wears_default(c: CosmeticsLayer, outfit: NetworkedPlayerInfo_PlayerOutfit) -> bool {
    let frame = runner::frame();
    let hat = c.hat().live().map_or(HatData::NULL, |h| h.Hat());
    let look = (c.ColorId(), key(hat));
    if let Some(known) = state(|s| (s.look == Some(look) && frame - s.look_frame < 30).then_some(s.look_default)) { return known; }
    let empty = |h: Str| h.is_empty() || h.is("hat_NoHat") || h.is("missing");
    let (id, want) = (if hat.is_null() { Str::NULL } else { hat.ProductId() }, outfit.HatId());
    let yes = look.0 == outfit.ColorId() && (id.units() == want.units() || empty(id) && empty(want));
    state(|s| { s.look = Some(look); s.look_frame = frame; s.look_default = yes; });
    yes
}

fn body_of(c: CosmeticsLayer) -> Option<SpriteRenderer> { c.live()?.currentBodySprite().some()?.BodySprite().live() }

/// At the beginning of the pass: is the own character changed?
pub fn look(me: PlayerControl, dead: bool, tor: &Tor) {
    state(|s| s.private = false);
    let c = me.cosmetics();
    if dead || !c.alive() || now::meeting() { return; }
    let (Some(body), Some(outfit)) = (body_of(c), me.Data().DefaultOutfit().some()) else { return };
    let color = Palette::PlayerColors().slice().get(outfit.ColorId() as usize).copied();
    state(|s| { s.root = raw::position(me.tr()); if let Some(c) = color { s.suit = c.into(); } });
    if !me.Visible() { return; } // in a vent, or hidden by an effect
    let faded = raw::tint(body).a < 0.95;
    let other = !everyone_disguised(tor) && !wears_default(c, outfit) && shape_role(tor);
    let private = faded || other || tor.ninja_invisible() && tor.is(tor.ninja);
    state(|s| { s.private = private; if private { s.name = outfit.PlayerName().to_string(); } });
}

/// Puts a text of the character where it usually stands (the character may be bigger right now).
pub fn place(text: TMP_Text) { if let Some((root, at)) = state(|s| s.spots.get(&key(text)).map(|v| (s.root, *v))) { twins::place(text, root + at.0, at.1) } }
fn note_text(t: impl Is<TMP_Text>) { let t: TMP_Text = t.up(); if t.alive() { let at = (raw::position(t.tr()), t.tr().lossyScale()); state(|s| { let root = s.root; s.spots.insert(key(t), (at.0 - root, at.1)); }); } }

/// At the end of the rules, everything private is hidden already.
pub fn apply(me: PlayerControl, info: TMP_Text, tor: &Tor) {
    let c = me.cosmetics();
    let body = body_of(c);
    if private() { return show(me, c, body.unwrap_or_else(|| self_check::gap("eigene Figur ohne Körper")), tor); }
    let Some(body) = body else { return };
    if tor.i_am_dead || now::meeting() || !me.Visible() || everyone_disguised(tor) { return; }
    let may_change = shape_role(tor);
    let default = state(|s| s.look_default);
    own_pet::normal(me, c, default && may_change, &mut 0);
    let staged = state(|s| s.stage.len());
    if may_change && staged < PREPARED { stage(staged); } // one per frame instead of all of them at the transformation
    let sprite = body.sprite();
    if !sprite.alive() { return; }
    let frame = runner::frame();
    let pose = (key(sprite), body.flipX());
    if state(|s| { let known = s.poses.get(&pose).map(|p| p.frame); if known.is_some() { s.last = Some(pose); } known }).is_some_and(|f| frame - f < REFRESH) || !default { return; }
    let root = state(|s| s.root);
    let mut parts: Vec<Piece> = read(body, root).into_iter().collect();
    for r in trees::of(c.object()).iter() {
        if r.same(body) || !r.alive() || !raw::enabled(r) || !r.shown() || pass::is_hidden(r) { continue; }
        let s = r.obj().cast::<SpriteRenderer>();
        if !s.is_null() && !of_pet(c, r) { parts.extend(read(s, root)); }
    }
    state(|s| {
        if s.poses.len() > 512 { s.poses.clear(); }
        s.poses.insert(pose, Pose { _key: Gc::new(sprite), parts, frame });
        s.last = Some(pose);
    });
    note_text(c.nameText());
    note_text(info);
    let label = c.colorBlindText();
    let badge = twins::visible(label).then(|| (reads::text(label.up()).to_string(), label.m_fontColor()));
    if badge.is_some() { note_text(label); }
    state(|s| s.badge = badge);
}
fn of_pet(c: CosmeticsLayer, r: Renderer) -> bool { let p = c.currentPet(); p.alive() && r.tr().IsChildOf(p.tr()) }

pub fn read(r: SpriteRenderer, from: Vector3) -> Option<Piece> {
    let tint = raw::tint(r);
    if !raw::enabled(r.up()) || tint.a < 0.02 { return None; }
    let sprite = r.sprite();
    if sprite.is_null() { return None; }
    let t = r.tr();
    Some(Piece {
        sprite: Gc::new(sprite), offset: raw::position(t) - from, scale: t.lossyScale(), rot: t.rotation(), flip_x: r.flipX(), flip_y: r.flipY(), tint,
        mat: Gc::new(copy_of(r)), layer: r.object().layer(), sort_layer: r.sortingLayerID(), order: r.sortingOrder(), mask: r.maskInteraction(),
    })
}
fn copy_of(r: SpriteRenderer) -> Material {
    let source = r.sharedMaterial();
    if !source.alive() { return Material::NULL; }
    let id = PlayerMaterial::BodyColor();
    let body = if raw::has(source, id) { raw::color(source, id) } else { Color::CLEAR };
    if let Some(known) = state(|s| s.materials.get(&key(r)).filter(|m| m.source.same(source) && m.body == body && m.copy.alive()).map(|m| *m.copy)) { return known; }
    // The old copy stays with poses noted before; those are noted anew within a second of walking.
    let copy = Material::new_Material(source);
    copy.set_hideFlags(HideFlags::HideAndDontSave);
    if raw::has(copy, raw::OUTLINE.id()) { raw::set_number(copy, raw::OUTLINE.id(), 0.0); }
    state(|s| s.materials.insert(key(r), Copy { _of: Gc::new(r.up()), copy: Gc::new(copy), source: Gc::new(source), body }));
    copy
}

fn show(me: PlayerControl, c: CosmeticsLayer, body: SpriteRenderer, tor: &Tor) {
    // Everything of the character off, except for its light (the shadow camera draws it too)
    let light = light_renderer(me);
    let keep_pet = own_pet::keep(c, me.Data().DefaultOutfit());
    for r in trees::of(me.object()).iter() { if !r.same(light) && !(keep_pet && r.alive() && of_pet(c, r)) { pass::hide(r); } }
    if !keep_pet { pass::hide_tree(c.currentPet()); }

    let (sprite, flip) = (key(body.sprite()), body.flipX());
    let (parts, root) = state(|s| {
        let pose = [(sprite, flip), (sprite, !flip)].into_iter().find(|k| s.poses.contains_key(k)).or(s.last);
        (pose.and_then(|k| s.poses.get(&k)).map(|p| p.parts.clone()), s.root)
    });
    let Some(parts) = parts else { self_check::gap("eigenes Aussehen noch nicht gemerkt") };
    let grey = everyone_disguised(tor); // all grey and without a hat: then the own character too
    let mut n = 0;
    for p in parts.iter().take(if grey { 1 } else { usize::MAX }) {
        let r = put(n, p, root);
        n += 1;
        if grey { PlayerMaterial::SetColors(6, r); } // makes a material of its own, the noted copy stays
    }
    if grey { return; }
    if !keep_pet { own_pet::private(me, c, &mut n); }
    let label = c.colorBlindText();
    if let (Some((text, rgb)), true) = (state(|s| s.badge.clone()), label.alive()) {
        twins::set(label, twins::Public { text: &text, rgb, even_if_hidden: true, alpha: Some(1.0) });
        place(label.up());
    }
}

/// Shows a noted part through the own renderer number `i`.
pub fn put(i: usize, p: &Piece, from: Vector3) -> SpriteRenderer {
    let r = stage(i);
    let t = r.tr();
    r.set_sprite(*p.sprite);
    t.SetPositionAndRotation(from + p.offset, p.rot);
    raw::set_scale(t, p.scale);
    r.set_flipX(p.flip_x);
    r.set_flipY(p.flip_y);
    raw::set_tint(r, p.tint);
    r.object().set_layer(p.layer);
    r.set_sortingLayerID(p.sort_layer);
    r.set_sortingOrder(p.order);
    r.set_maskInteraction(p.mask);
    r.set_sharedMaterial(*p.mat);
    pass::switch_on(r);
    r
}
/// The own renderer number `i`, disabled outside of the pass.
fn stage(i: usize) -> SpriteRenderer {
    state(|s| {
        if !s.stage_root.alive() { s.stage.clear(); s.stage_root = Gc::new(GameObject::named("SmokescreenOwnLook")); }
        while s.stage.len() <= i {
            let o = GameObject::named("SmokescreenOwnLookPart");
            o.transform().SetParent_Transform_Boolean(s.stage_root.transform(), false);
            let r = o.add::<SpriteRenderer>();
            r.set_enabled(false);
            s.stage.push(Gc::new(r));
        }
        *s.stage[i]
    })
}
fn light_renderer(me: PlayerControl) -> Renderer {
    let light = me.lightSource();
    let child = if light.alive() { light.lightChild() } else { GameObject::NULL };
    if !child.alive() { return Renderer::NULL; }
    if !state(|s| s.light.0.same(child)) { let r = child.get::<Renderer>(); state(|s| s.light = (Gc::new(child), Gc::new(r))); }
    state(|s| *s.light.1)
}

il2::on_test! {
    // mask: what the rules know of the Collection right now
    "mask" => |_| { let tor = Tor::read(now::me(), now::i_am_dead()); format!("own look can change {}, private {}, picture valid {}, crew sees {:.2}", shape_role(&tor), private(), runner::valid(), crate::vision::crew_radius()) };
}
