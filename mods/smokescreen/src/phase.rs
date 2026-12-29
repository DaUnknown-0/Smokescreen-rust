//! What the game is doing. The finished picture is only taken over where nobody has a role: main menu, lobby without a running
//! round, end screen (there the truth may be told). Everything else, also what is unclear, gets the public pass.
use common::now;
use game::*;
use il2::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase { Start, EndScreen, Intro, Meeting, Exile, Round, Menu, Lobby, Unclear }
pub static NOW: MainCell<Cell<Phase>> = MainCell::new(Cell::new(Phase::Start));
/// The running intro. IntroCutscene.Instance stays null online, so the patches hand it over.
pub static INTRO: MainCell<Held<IntroCutscene>> = MainCell::new(Held::new(IntroCutscene::NULL));
pub static ROLE_PAGE: MainCell<Cell<bool>> = MainCell::new(Cell::new(false));
pub static END: MainCell<Held<EndGameManager>> = MainCell::new(Held::new(EndGameManager::NULL));
/// Round, intro, meeting, exile or unclear
pub static IN_ROUND: MainCell<Cell<bool>> = MainCell::new(Cell::new(false));

pub fn scene_changed() { INTRO.set(IntroCutscene::NULL); ROLE_PAGE.set(false); }

fn look() -> Phase {
    if END.get().alive() { return Phase::EndScreen; }
    if INTRO.get().alive() { return Phase::Intro; }
    if now::meeting() { return Phase::Meeting; }
    if now::exile() { return Phase::Exile; }
    let state = now::client().map(|c| c.GameState());
    if now::ship() || state == Some(InnerNetClient_GameStates::Started) { return Phase::Round; }
    if state.map_or(true, |s| s == InnerNetClient_GameStates::NotJoined) { return Phase::Menu; }
    if now::lobby() { Phase::Lobby } else { Phase::Unclear }
}
pub fn safe_to_copy() -> bool {
    let p = look();
    NOW.set(p);
    matches!(p, Phase::EndScreen | Phase::Menu | Phase::Lobby)
}
