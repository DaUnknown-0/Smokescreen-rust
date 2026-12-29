//! Unknown's Collection: what only the holder of a role sees and what no other rule covers (buttons, arrows, names, role lines, task
//! list, flash and buttons in a meeting are covered in general). No fixed reference. When a field is missing (another version of the
//! mod) and the local player has the role, or that cannot be told, the picture is invalid.
use crate::foreign::{self, Ask};
use crate::pass::{hide_tree, trees};
use crate::raw::{ms, Part};
use crate::{log, rules, self_check, vision};
use common::now;
use game::*;
use il2::prelude::*;

const NS: &str = "UnknownsCollection";
enum Owner { Is(Ask), Impostor, /* roles are given at the end of the intro, the confirmation runs a few seconds later */ RecentIntro, Nobody }
impl Owner {
    /// Unknown counts as yes.
    fn me(&self) -> bool {
        match self {
            Owner::Is(a) => a.yes(),
            Owner::Impostor => now::my_data().is_some_and(|d| d.Role().alive() && d.Role().IsImpostor()),
            Owner::RecentIntro => ms() - rules::intro_ended_at() < 20000,
            Owner::Nobody => false,
        }
    }
}
const fn is(kind: &'static str, method: &'static str) -> Owner { Owner::Is(Ask::new(kind, method)) }
/// Fields that belong to one role; the second list only when the local player has it (others see these too, that is public).
struct Group { owner: Owner, always: &'static [(&'static str, &'static str)], own: &'static [(&'static str, &'static str)] }
const fn group(owner: Owner, always: &'static [(&'static str, &'static str)]) -> Group { Group { owner, always, own: &[] } }

static GROUPS: [Group; 26] = [
    group(Owner::Impostor, &[("SaboteurTrap", "traps")]),
    group(is("UnknownsCollection.Collector", "IsLocalCollector"), &[("CollectorRelics", "relics"), ("CollectorRelics", "bursts"), ("CollectorFx", "auraGo")]),
    group(is("UnknownsCollection.Copycat", "IsLocalCopycat"), &[("CopycatFx", "auraGo")]),
    Group { owner: is("UnknownsCollection.Poltergeist", "IsLocalPoltergeist"), always: &[("PoltergeistFx", "auraGo")], own: &[("PoltergeistFx", "channelGo"), ("PoltergeistFx", "hexIndicatorGo")] },
    group(is("UnknownsCollection.Siphoner", "IsLocalSiphoner"), &[("SiphonerFx", "ringGo")]),
    group(is("UnknownsCollection.Manipulator", "IsLocalManipulator"), &[("ManipulatorFx", "swirls")]),
    group(is("UnknownsCollection.CursedPirate", "IsLocalPirate"), &[("CursedPirate", "mapPoints")]),
    group(is("UnknownsCollection.Shade", "IsLocalShade"), &[("Shade", "bodyMarkers")]),
    group(is("UnknownsCollection.Bellringer", "IsLocalBellringer"), &[("Bellringer", "bells")]),
    group(is("UnknownsCollection.Saboteur", "IsLocalSaboteur"), &[("SaboteurKillFx", "markerGo"), ("SaboteurScanUI", "root")]),
    group(is("UnknownsCollection.Follower", "IsLocalFollower"), &[("FollowerFx", "effects")]),
    Group { owner: is("UnknownsCollection.Werewolf", "IsLocalWerewolf"), always: &[], own: &[("WerewolfFx", "flares")] }, // flash of the transformation at the own character
    group(Owner::RecentIntro, &[("UCRevealFx", "effects")]),
    group(is("UnknownsCollection.Pelican", "IsLocalPelican"), &[("PelicanHud", "bellyIcon"), ("PelicanHud", "bellyText"), ("PelicanHud", "huntText")]),
    group(is("UnknownsCollection.Gambler", "IsLocalGambler"), &[("GamblerUI", "panel"), ("GamblerUI", "strip")]),
    group(is("UnknownsCollection.Auditor", "IsLocalAuditor"), &[("AuditorHud", "panel"), ("AuditorHud", "notice")]),
    group(is("UnknownsCollection.Beacon", "IsLocalBeacon"), &[("BeaconFx", "badgeText"), ("BeaconFx", "vignetteGo")]),
    group(is("UnknownsCollection.Tesla", "tesla"), &[("TeslaIndicator", "text"), ("TeslaIndicator", "iconParts"), ("TeslaIndicator", "selfText")]),
    group(is("UnknownsCollection.Stalker", "IsLocalStalker"), &[("Stalker", "meterText")]),
    group(is("UnknownsCollection.Surveyor", "IsLocalSurveyor"), &[("Surveyor", "hudText")]),
    group(is("UnknownsCollection.Illusionist", "IsLocalIllusionist"), &[("Illusionist", "recordIndicatorText")]),
    group(is("UnknownsCollection.Hypnotist", "IsLocalHypnotist"), &[("HypnotistView", "overlay")]),
    group(is("UnknownsCollection.SixthSense", "IsLocalCarrier"), &[("SixthSense", "vignette")]),
    group(is("UnknownsCollection.LastWords", "IsLocalCarrier"), &[("LastWords", "hintText")]),
    group(is("UnknownsCollection.Sleepwalker", "IsLocalSleepwalker"), &[("Sleepwalker", "blackOverlay"), ("Sleepwalker", "wakeText")]),
    group(Owner::Nobody, &[("ManiacDefuse", "panel")]), // private, but tells no role: no gap when it is missing
];
/// The second light of the Stalker. It is missing in public, and the shadow is drawn anew without it.
const STALKER: usize = 18;
const LIGHT: (&str, &str) = ("Stalker", "coneLight");

#[derive(Default)]
struct Found {
    always: Vec<i32>, /* fields that stand for the own role, by group */ own: Vec<(usize, Vec<i32>)>, /* name of a missing field, by group */ missing: Vec<(usize, String)>,
    light: Option<i32>,
}
static S: MainCell<RefCell<Option<Option<Found>>>> = MainCell::new(RefCell::new(None));

pub fn resolve() {
    if S.borrow().is_some() { return; }
    if !foreign::loaded(NS) { *S.borrow_mut() = Some(None); return log::info("Unknown's Collection nicht geladen: keine Zusatzregeln nötig."); }
    let moved = common::collection::here() || foreign::answers(NS); // written in Rust: hides its objects itself and only answers questions
    let mut f = Found::default();
    let mut n = 0;
    let mut look = |g: usize, (kind, name): (&str, &str), missing: &mut Vec<(usize, String)>| {
        n += 1;
        let at = foreign::field(&format!("{NS}.{kind}"), name);
        if !moved { self_check::note(&format!("UC {kind}.{name}"), at.is_some()); if at.is_none() { missing.push((g, format!("{kind}.{name}"))); } }
        at
    };
    for (i, g) in GROUPS.iter().enumerate() {
        if let Owner::Is(a) = &g.owner { let known = a.known(); self_check::note(&format!("UC {}", a.name()), known); }
        for x in g.always { f.always.extend(look(i, *x, &mut f.missing)); }
        let own: Vec<i32> = g.own.iter().filter_map(|x| look(i, *x, &mut f.missing)).collect();
        if !own.is_empty() { f.own.push((i, own)); }
    }
    f.light = look(STALKER, LIGHT, &mut f.missing);
    log::info(&format!("Unknown's Collection erkannt: {} Zusatzregeln.", n - 1));
    *S.borrow_mut() = Some(Some(f));
}

pub fn apply() {
    resolve();
    let s = S.borrow();
    let Some(Some(f)) = s.as_ref() else { return };
    for (g, name) in &f.missing { if GROUPS[*g].owner.me() { self_check::gap(&format!("UC {name}")); } }
    let mut fields = f.always.clone();
    for (g, own) in &f.own { if GROUPS[*g].owner.me() { fields.extend(own); } }
    for o in foreign::values(&fields) { hide_any(o); }
    if let Some(light) = f.light.and_then(|i| foreign::values(&[i]).into_iter().next()) {
        let light = LightSource::from_ptr(light.0);
        if light.alive() && light.shown() { trees::hide(light.lightChild()); vision::FORCE_SHADOW.set(true); }
    }
}
/// A game object or a component of the game
pub fn hide_any(o: Obj) { let g = o.cast::<GameObject>(); if g.is_null() { hide_tree(o.cast::<Component>()) } else { trees::hide(g) } }
