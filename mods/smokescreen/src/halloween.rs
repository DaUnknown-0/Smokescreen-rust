//! Unknown's Halloween: the ghost of the victim that scares the killer at his scene. Only the killer sees it.
use crate::collection::hide_any;
use crate::foreign;
use crate::pass::trees;
use game::*;
use il2::prelude::*;
use il2::thunk;

#[derive(Clone, Copy)]
enum Way { None, Field, Name }
pub fn apply() {
    static WAY: MainCell<Cell<Option<Way>>> = MainCell::new(Cell::new(None));
    let way = WAY.get().unwrap_or_else(|| {
        let there = foreign::has_type("UnknownsHalloween.HwHauntedKiller");
        let known = there && thunk!("call|UnknownsSmokescreen.Foreign|FindGhost" => bool);
        if there { crate::self_check::note("Halloween HwHauntedKiller.scare", known); }
        // Another version of the mod, or one in Rust: by the name
        let w = if known { Way::Field } else if there || foreign::loaded("UnknownsHalloween") { Way::Name } else { Way::None };
        WAY.set(Some(w));
        w
    });
    match way {
        Way::None => {}
        Way::Field => { let o = thunk!("call|UnknownsSmokescreen.Foreign|Ghost" => GameObject); if o.alive() { hide_any(Obj(o.0)); } }
        Way::Name => trees::hide(GameObject::Find("Hw_HauntGhost")),
    }
}
