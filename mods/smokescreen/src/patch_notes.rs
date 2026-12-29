//! Patch notes of "TOR - Host Tools" tell the audience that the streamer uses host tools. They appear where otherwise the finished
//! picture is taken over (main menu), so while such a board is open the public pass runs there too:
//!   - the update announcement (a copy of AnnouncementPopUp): drawn by cameras, its renderers are switched off;
//!   - "New in TOR - Host Tools" and the update notes in the Mod Manager (both Forgotten Fixes): overlay canvases, which the public pass
//!     never draws.
use crate::raw::{self, Part};
use crate::{foreign, pass, reads, runner};
use game::*;
use il2::prelude::*;
use il2::thunk;

const MARKER: &str = "host tools"; // in title and text in every language
static SEEN: MainCell<RefCell<Vec<Gc<AnnouncementPopUp>>>> = MainCell::new(RefCell::new(Vec::new()));
static OPEN: MainCell<RefCell<Vec<Gc<GameObject>>>> = MainCell::new(RefCell::new(Vec::new()));

patch! { LIST = AnnouncementPopUp::M_CreateAnnouncementList, (this: AnnouncementPopUp); postfix { saw(this) } }
patch! { TEXT = AnnouncementPopUp::M_UpdateAnnouncementText, (this: AnnouncementPopUp, id: i32, preview: bool); postfix { saw(this) } }
fn saw(p: AnnouncementPopUp) { let mut s = SEEN.borrow_mut(); if p.alive() && !s.iter().any(|x| x.same(p)) { s.push(p.into()); } }

/// Once per frame. `safe`: only there the boards can appear and matter.
pub fn scan(safe: bool) -> bool { let open = look(safe); ANY.set(open); open }
static ANY: MainCell<Cell<bool>> = MainCell::new(Cell::new(false));
/// Was a board open in the last frame?
pub fn any() -> bool { ANY.get() }
fn look(safe: bool) -> bool {
    OPEN.borrow_mut().clear();
    if !safe { return false; }
    let list: Vec<GameObject> = { let mut s = SEEN.borrow_mut(); s.retain(|p| p.alive()); s.iter().map(|p| p.object()).collect() };
    for o in list { if raw::in_scene(o) && mentions(o) { OPEN.borrow_mut().push(o.into()); } }
    static CARD: Board = Board::new("UTSWhatsNew", "UsefulTORStuff.WhatsNew", "root");
    static MANAGER: Board = Board::new("ModManagerUI", "UsefulTORStuff.ModManagerUI", "_popup");
    !OPEN.borrow().is_empty() || CARD.shown().is_some_and(mentions) || MANAGER.shown().is_some_and(manager_shows_notes)
}
/// In the public pass. The renderers are searched every time: the board builds its content after it has opened.
pub fn hide() { for o in OPEN.borrow().iter() { if o.alive() { for r in o.all_in_children::<Renderer>(false).iter() { pass::hide(r); } } } }

fn mentions(root: GameObject) -> bool { root.all_in_children::<TMP_Text>(false).iter().any(|t| t.alive() && reads::text(t).to_string().to_lowercase().contains(MARKER)) }
fn manager_shows_notes(window: GameObject) -> bool {
    match thunk!("call|UnknownsSmokescreen.Foreign|HostNotes" => i32) { -1 => mentions(window), n => n == 1 } // -1: Host Tools in Rust, no such updater
}

/// One of the boards of Forgotten Fixes. In C# it stands in a field of its class; in Rust only its name is known.
struct Board { canvas: &'static str, kind: &'static str, field: &'static str, at: MainCell<Cell<Option<i32>>>, next: MainCell<Cell<i32>>, found: MainCell<Held<GameObject>> }
impl Board {
    const fn new(canvas: &'static str, kind: &'static str, field: &'static str) -> Self { Board { canvas, kind, field, at: MainCell::new(Cell::new(None)), next: MainCell::new(Cell::new(0)), found: MainCell::new(Held::new(GameObject::NULL)) } }
    fn shown(&self) -> Option<GameObject> {
        let at = self.at.get().unwrap_or_else(|| { let i = thunk!("call|UnknownsSmokescreen.Foreign|Board" => i32, Str::new(self.kind) => Str, Str::new(self.field) => Str); self.at.set(Some(i)); i });
        if at >= 0 { let o = thunk!("call|UnknownsSmokescreen.Foreign|BoardShown" => GameObject, at => i32); if o.alive() && raw::in_scene(o) { return Some(o); } }
        else if !foreign::forgotten_fixes() { return None; }
        if runner::frame() >= self.next.get() { self.next.set(runner::frame() + if at >= 0 { 30 } else { 1 }); self.found.set(GameObject::Find(self.canvas)); }
        self.found.get().live().filter(|o| raw::in_scene(*o))
    }
}
