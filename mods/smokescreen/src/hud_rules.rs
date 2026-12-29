//! What hangs directly at the HUD in a round. Public stays what the game itself puts there, and what looks the same and appears equally
//! often for every role. Everything else is missing, also what future mods add.
use crate::raw::{key, Map, Part};
use crate::tor_now::Tor;
use crate::{reads, rules, self_check};
use game::*;
use il2::prelude::*;
use std::collections::HashSet;

/// Not here on purpose: cards and lists of sweets and cookies (they name another text to Impostors), "HalloweenModeLine" (differs by side
/// in the final duel), the role help of Unknown's Collection.
const OPEN: [&str; 13] = [
    "Atlas_CrisisHud", "Atlas_Fireworks", // time left in a crisis, fireworks
    "ScaredyBanner", "OmenCard", "MidnightStrike", // scream, omen, midnight: told to everybody
    "Hollowmere_BreakoutHud", "DixiPeephole", "TreatHint", "CookieHint", "NightfallFlareCount", "UCHelpButton", "CandyRain", "LobbySpiral",
];
/// Kill scenes of the mods: like the game's only for the victim, who is dead by then.
const KILL_SCENES: [&str; 3] = ["UCKillOverlay", "HalloweenKill", "ColdCaseKill"];

static VANILLA: MainCell<RefCell<Option<HashSet<String>>>> = MainCell::new(RefCell::new(None));
static WINDOWS: MainCell<RefCell<Option<Map<(Gc<Transform>, bool)>>>> = MainCell::new(RefCell::new(None));
/// Before HudManager.Start and so before every mod: what hangs at the HUD now belongs to the game.
pub fn hud_starts(hud: HudManager) { let n = reads::names_of(hud.transform()); VANILLA.borrow_mut().get_or_insert_with(HashSet::new).extend(n); }
pub fn scene_changed() { *WINDOWS.borrow_mut() = None; }

pub fn apply(hud: HudManager, tor: &Tor) {
    let vanilla = VANILLA.borrow();
    let Some(vanilla) = vanilla.as_ref().filter(|v| !v.is_empty()) else { self_check::gap("HudManager.Start") };
    for k in reads::kids(hud.tr()).iter() {
        if !k.t.alive() || !k.t.on() { continue; }
        if vanilla.contains(&*k.name) || is_open(&k.name) || KILL_SCENES.contains(&&*k.name) && tor.i_am_dead && !rules::KILL_BY_ME.get() { continue; }
        if !is_window(*k.t) && !rules::is_settings_list(k.t.object(), tor) { rules::hide_unknown("HUD", &k.name, *k.t); }
    }
}
fn is_open(name: &str) -> bool { OPEN.contains(&name) || name.starts_with("Smokescreen") }
/// Windows that the game itself hangs at the HUD later.
fn is_window(t: Transform) -> bool {
    fn has<T: Typed + Is<UObject>>(t: Transform) -> bool { t.get::<T>().alive() }
    WINDOWS.borrow_mut().get_or_insert_with(Map::default).entry(key(t)).or_insert_with(|| {
        let window = has::<MeetingHud>(t) || has::<ExileController>(t) || has::<IntroCutscene>(t) || has::<MapBehaviour>(t) || has::<Minigame>(t)
            || has::<OptionsMenuBehaviour>(t) || has::<HideAndSeekTimerBar>(t) || has::<HideAndSeekDeathPopup>(t);
        (Gc::new(t), window)
    }).1
}

#[cfg(test)]
mod tests {
    #[test]
    fn known_names() { for (n, open) in [("OmenCard", true), ("SmokescreenMenu", true), ("CandyCard", false), ("HalloweenModeLine", false), ("omencard", false)] { assert_eq!(super::is_open(n), open, "{n}"); } }
}
