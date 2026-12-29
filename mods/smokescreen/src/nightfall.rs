//! The 3D view of Nightfall: its finished picture lies as one surface ("NightfallScreen") in front of the game camera, nothing can be
//! taken out of it any more. So Nightfall offers a second picture on request, as a Crewmate without a role would see it (AppDomain
//! "Nightfall.PublicPicture"). With nothing to hide it returns the ordinary one. An older version offers nothing: then the stream shows
//! the ordinary view from above, and if that is impossible too the picture is invalid.
use crate::pass::{self, trees};
use crate::raw::{key, Part, MAIN_TEX};
use crate::{log, own_look, reads, vision};
use common::link;
use game::*;
use il2::prelude::*;
use il2::thunk;

/// Set: in this pass the game camera draws the world from above with this culling mask.
pub static WORLD_MASK: MainCell<Cell<Option<i32>>> = MainCell::new(Cell::new(None));

extern "system" fn is_hidden(r: Renderer) -> i32 { guard(|| pass::is_hidden(r)).unwrap_or(true) as i32 }

/// After all other rules: they decide what Nightfall has to leave out.
pub fn apply(dead: bool) {
    WORLD_MASK.set(None);
    let Some(cam) = Camera::main().live() else { return }; // missing: the stack of cameras reports it
    let Some(quad) = reads::kids(cam.tr()).iter().find(|k| &*k.name == "NightfallScreen" && k.t.alive() && k.t.on()).map(|k| *k.t) else { return };
    static MATERIAL: MainCell<RefCell<Option<(usize, Gc<Material>)>>> = MainCell::new(RefCell::new(None));
    if link::nightfall() || thunk!("call|UnknownsSmokescreen.Foreign|NightfallOffers" => bool) {
        let suit = own_look::suit();
        let radius = if dead { f32::MAX } else { vision::crew_radius() };
        let picture = if link::nightfall() {
            link::nightfall_picture(radius, own_look::private().then_some(suit), common::wire::Ask::of(&|r| guard(|| pass::is_hidden(r)).unwrap_or(true)))
        } else {
            let suit = [suit.r, suit.g, suit.b];
            let glove = if own_look::private() { suit.as_ptr() as i32 } else { 0 };
            thunk!("call|UnknownsSmokescreen.Foreign|NightfallPicture" => Texture, radius => f32, glove => i32, is_hidden as extern "system" fn(Renderer) -> i32 as usize as i32 => i32)
        };
        if !picture.alive() { panic!("Nightfall ohne öffentliches Bild"); }
        let known = MATERIAL.borrow().as_ref().filter(|m| m.0 == key(quad) && m.1.alive()).map(|m| *m.1);
        let m = known.unwrap_or_else(|| { let m = quad.get::<Renderer>().sharedMaterial(); *MATERIAL.borrow_mut() = Some((key(quad), m.into())); m });
        if !m.alive() { panic!("Nightfall-Fläche ohne Material"); }
        if !m.GetTexture_Int32(MAIN_TEX.id()).same(picture) { pass::texture(m, MAIN_TEX.id(), picture); }
        return;
    }
    let mask = thunk!("call|UnknownsSmokescreen.Foreign|NightfallMask" => i32);
    static TOLD: MainCell<Cell<bool>> = MainCell::new(Cell::new(false));
    if !TOLD.replace(true) { log::info(if mask != i32::MIN { "Nightfall ohne öffentliches Bild: der Stream zeigt bei 3D-Sicht die Sicht von oben." } else { "Nightfall ohne öffentliches Bild: der Stream zeigt bei 3D-Sicht das Standbild." }); }
    if mask == i32::MIN { panic!("Nightfall ohne öffentliches Bild"); }
    trees::hide(quad.object());
    WORLD_MASK.set(Some(mask));
}
