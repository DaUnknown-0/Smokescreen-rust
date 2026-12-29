//! What the public pass shows differently from the real picture. A rule writes only through `pass` and `twins`. An error in one of
//! them makes the whole picture invalid (runner.rs): no rule is skipped in silence.
use crate::pass::{self, hide_tree, trees};
use crate::raw::{self, key, ms, Part};
use crate::tor_now::Tor;
use crate::twins::{self, Public};
use crate::*;
use common::now;
use game::*;
use std::collections::HashSet;
use std::rc::Rc;

pub const CREW_NAME: Color = Color::WHITE; // RoleInfo.crewmate.color
fn crew_intro(a: f32) -> Color { Color { a, ..Palette::CrewmateBlue() } }

#[derive(Default)]
struct State {
    /// Name text -> the line "Info" beside it
    info: raw::Map<(Gc<TMP_Text>, Gc<TMP_Text>)>,
    own_info: Gc<TMP_Text>,
    task_tab: Gc<TMP_Text>, task_source: Gc<Str>, task_public: Rc<str>,
    /// text, its public one, since when, and by how much the public one is bigger
    panel: Option<(usize, Rc<str>, i32, Vector3)>,
    root_children: i32, root_clones: Vec<Gc<GameObject>>, flash_texts: Vec<Gc<TMP_Text>>,
    buttons: Vec<Gc<ActionButton>>, garlic: Gc<ActionButton>, buttons_seen: Option<(i32, i32)>,
    icons: Vec<Gc<PoolablePlayer>>, icons_seen: Option<(i32, i32)>,
    kill_extras: Vec<Gc<GameObject>>,
    area_children: Option<Rc<HashSet<String>>>, vote_icon: Rc<str>,
    map_places: Option<Rc<HashSet<String>>>, map_roots: Rc<HashSet<String>>, role_vents: Rc<HashSet<String>>, role_vents_at: i32,
    admin_ship: Gc<ShipStatus>, admin: Vec<Gc<MapConsole>>,
    lineup: Vec<Gc<PoolablePlayer>>, lineup_intro: Gc<IntroCutscene>,
    souls: Vec<Gc<SpriteRenderer>>, souls_next: i64, last_exile: i64,
    sealed: raw::Map<Sealed>, future_sealed: Vec<Gc<SpriteRenderer>>, plain_vent: Gc<Sprite>, seal_scan: i32,
}
struct Sealed { _vent: Gc<Vent>, rend: Gc<SpriteRenderer>, sprite: Gc<Sprite>, color: Color }
static S: MainCell<RefCell<Option<State>>> = MainCell::new(RefCell::new(None));
fn state<R>(f: impl FnOnce(&mut State) -> R) -> R {
    f(S.borrow_mut().get_or_insert_with(|| State { root_children: -1, role_vents_at: -100, seal_scan: -100, last_exile: -10000, ..Default::default() }))
}
/// Set by the patches, whatever scene runs
pub static INTRO_ENDED: MainCell<Cell<i64>> = MainCell::new(Cell::new(i64::MIN / 2));
pub static FLASH_UNTIL: MainCell<Cell<i64>> = MainCell::new(Cell::new(0));
pub static KILL_BY_ME: MainCell<Cell<bool>> = MainCell::new(Cell::new(false));
/// Until when, and from which child of the HUD on, new objects belong to a kill of the local player
pub static KILL_WINDOW: MainCell<Cell<(i64, i32)>> = MainCell::new(Cell::new((0, i32::MAX)));
pub static CREATING_LINEUP: MainCell<Cell<bool>> = MainCell::new(Cell::new(false));
pub static INTRO_PLAYERS: MainCell<RefCell<Vec<Gc<PoolablePlayer>>>> = MainCell::new(RefCell::new(Vec::new()));
/// All arrows since they were made, and whether The Other Roles made it: a vanilla arrow is made as a child of its task, these have no parent.
pub static ARROWS: MainCell<RefCell<Vec<(Gc<ArrowBehaviour>, bool)>>> = MainCell::new(RefCell::new(Vec::new()));
pub fn intro_ended_at() -> i64 { INTRO_ENDED.get() }

pub fn scene_changed() {
    *S.borrow_mut() = None;
    INTRO_PLAYERS.borrow_mut().clear();
    KILL_BY_ME.set(false);
    KILL_WINDOW.set((0, i32::MAX));
    reads::clear();
    own_look::reset();
    own_tasks::reset();
    hud_rules::scene_changed();
    chat_rules::scene_changed();
    vision::reset();
}

pub fn collect() {
    let me = now::me().filter(|p| now::data(*p).is_some());
    let dead = me.is_some_and(now::dead);
    let tor = Tor::read(me, dead);
    vision::FORCE_SHADOW.set(false);
    registry::apply();
    patch_notes::hide();
    if let Some(i) = phase::INTRO.get().live() { intro(i, me, &tor); }
    let Some(me) = me else { return };
    own_look::look(me, dead, &tor);
    players(me, &tor);
    if let Some(m) = MeetingHud::Instance().live() { meeting(m, me, &tor); }
    hud(me, &tor);
    hints(&tor);
    map(me, &tor);
    world(&tor);
    vents();
    sealed_vents();
    collection::apply();
    halloween::apply();
    vision::collect(me, &tor);
    own_look::apply(me, state(|s| *s.own_info), &tor);
    nightfall::apply(dead);
}

// ---- names and role lines --------------------------------------------------------------------------------------------------

fn info_beside(name: impl Is<TMP_Text>) -> Option<TMP_Text> {
    let name: TMP_Text = name.up();
    if let Some(t) = state(|s| s.info.get(&key(name)).filter(|i| i.1.alive()).map(|i| *i.1)) { return Some(t); }
    let t = name.tr().parent().live()?.FindChild("Info").live()?.get::<TMP_Text>().live()?;
    state(|s| s.info.insert(key(name), (Gc::new(name), Gc::new(t))));
    Some(t)
}
/// The real name without what only a role sees
fn plain_name(name: TextMeshPro) { twins::text(name, &names::plain_of(reads::text(name.up())), CREW_NAME) }

fn players(me: PlayerControl, tor: &Tor) {
    state(|s| s.own_info = Gc::default());
    let mine = me.PlayerId();
    for p in PlayerControl::AllPlayerControls().copy() {
        if !p.alive() || now::data(p).is_none() { continue; }
        let Some(c) = p.cosmetics().live() else { continue };
        let own = p.PlayerId() == mine;
        // Invisible Ninja: Impostors and ghosts see him as a shadow, a living Crewmate not at all
        if !own && !tor.i_am_dead && tor.ninja_invisible() && tor.ninja.alive() && tor.ninja.PlayerId() == p.PlayerId() { trees::hide(p.object()); continue; }
        if let Some(name) = c.nameText().live() {
            let info = info_beside(name);
            if own { state(|s| s.own_info = info.unwrap_or(TMP_Text::NULL).into()); }
            if own && own_look::private() {
                // The own character is transformed or invisible: name and role line as always
                let look = |t: TMP_Text, text: &str| { twins::set(t, Public { text, rgb: CREW_NAME, even_if_hidden: true, alpha: Some(1.0) }); own_look::place(t); };
                look(name.up(), &own_look::name());
                if let Some(i) = info { look(i, names::CREW); }
            } else {
                if own || tor.hide_names == 0 { plain_name(name) } else { twins::text(name, "", CREW_NAME) }
                if let Some(i) = info { twins::text(i, if own { names::CREW } else { "" }, CREW_NAME); }
            }
        }
        // Outline of a target (kill button, Sheriff, Medic, Tracker ...): a value of the body's material. Read at the material shown;
        // `material` would make an own one and is only needed where something is changed.
        if let Some(body) = c.currentBodySprite().some().and_then(|b| b.BodySprite().live()) {
            let m = body.sharedMaterial();
            if m.alive() && raw::has(m, raw::OUTLINE.id()) && raw::number(m, raw::OUTLINE.id()) != 0.0 { pass::float(body.material(), raw::OUTLINE.id(), 0.0); }
        }
    }
}

// ---- meeting ---------------------------------------------------------------------------------------------------------------

fn meeting(m: MeetingHud, me: PlayerControl, tor: &Tor) {
    let results = m.state() == MeetingHud_VoteStates::Results;
    if m.playerStates().is_null() { return; }
    let (fresh, vote_icon) = area_names(m);
    // Anonymous votes: who sees them in colour (Mayor with the option) sees more than a Crewmate. Public they are grey, except for
    // ghosts with "Ghosts see votes".
    let grey = results && guard(|| GameManager::Instance().LogicOptions().GetAnonymousVotes()).unwrap_or(true) && !(tor.i_am_dead && tor.ghosts_see_votes != 0);
    if grey && m.SkippedVoting().alive() { for k in reads::kids(m.SkippedVoting().transform()).iter() { if k.t.alive() && k.name == vote_icon { grey_vote(*k.t); } } }
    // Swapper "Confirm Swap" and Mayor "Double Vote": found over its text
    if let Some(p) = tor.meeting_extra.live().and_then(|t| t.tr().parent().live()) { hide_tree(p); }
    for area in m.playerStates().iter().filter(|a| a.alive()) {
        let own = area.TargetPlayerId() == me.PlayerId();
        if let Some(name) = area.NameText().live() {
            plain_name(name);
            if let Some(i) = info_beside(name) { if own && !results { twins::text(i, &names::crew_meeting_info(me), CREW_NAME) } else { twins::text(i, "", CREW_NAME) } }
        }
        // Guesser target ("ShootButton"), Swapper box (copy of CancelButton) and buttons of other mods: everything that is not in the
        // template of the row is missing in public. Except for the info line (own twin) and the votes in the result (public, maybe grey).
        for k in reads::kids(area.tr()).iter() {
            if !k.t.alive() || !k.t.on() { continue; }
            if k.name == vote_icon { if grey { grey_vote(*k.t); } continue; }
            if &*k.name == "ShootButton" || &*k.name == "CancelButton(Clone)" || !fresh.contains(&*k.name) { hide_tree(*k.t); }
        }
    }
    // Choice of the Guesser: a copy of PhoneUI directly below the meeting. The extra buttons hang below PhoneUI itself.
    for k in reads::kids(m.tr()).iter().filter(|k| k.t.alive()) {
        match &*k.name {
            "PhoneUI(Clone)" => hide_tree(*k.t),
            "PhoneUI" => for b in reads::kids(*k.t).iter().filter(|b| b.t.alive() && &*b.name == "New Game Object") {
                if reads::kids(*b.t).iter().any(|i| &*i.name == "votePlayerBase(Clone)") { hide_tree(*b.t); }
            },
            _ => {}
        }
    }
}
/// Names of the children of a fresh row, and "Info"; the name of a vote.
fn area_names(m: MeetingHud) -> (Rc<HashSet<String>>, Rc<str>) {
    if let Some(known) = state(|s| s.area_children.clone().map(|a| (a, s.vote_icon.clone()))) { return known; }
    let row = m.PlayerButtonPrefab();
    if !row.alive() { self_check::gap("MeetingHud.PlayerButtonPrefab"); }
    let mut set = reads::names_of(row.tr());
    set.insert("Info".into());
    let vote = m.PlayerVotePrefab();
    let icon: Rc<str> = if vote.alive() { format!("{}(Clone)", vote.name()) } else { "\u{1}".into() }.into();
    let set = Rc::new(set);
    state(|s| { s.area_children = Some(set.clone()); s.vote_icon = icon.clone(); });
    (set, icon)
}
fn grey_vote(icon: Transform) {
    let r = icon.get::<SpriteRenderer>();
    if !r.alive() { return; }
    let m = r.sharedMaterial();
    if !m.alive() { return; }
    let ids = [PlayerMaterial::BodyColor(), PlayerMaterial::BackColor(), PlayerMaterial::VisorColor()];
    static GREY: MainCell<Cell<Option<[Color; 3]>>> = MainCell::new(Cell::new(None));
    // Computed once by PlayerMaterial itself, as TOR sets it for anonymous votes, at an own renderer that is never drawn
    let grey = GREY.get().unwrap_or_else(|| {
        let o = GameObject::named("SmokescreenGreyProbe");
        o.set_hideFlags(HideFlags::HideAndDontSave);
        o.SetActive(false);
        let probe = o.add::<SpriteRenderer>();
        probe.set_sharedMaterial(Material::new_Material(m));
        PlayerMaterial::SetColors_Color_Renderer(Palette::DisabledGrey(), probe);
        let own = probe.sharedMaterial();
        let c = ids.map(|i| raw::color(own, i));
        UObject::DestroyImmediate(own);
        UObject::DestroyImmediate(o);
        GREY.set(Some(c));
        c
    });
    for (id, c) in ids.into_iter().zip(grey) { if raw::has(m, id) { pass::color(m, id, c); } }
}

// ---- HUD -------------------------------------------------------------------------------------------------------------------

fn hud(me: PlayerControl, tor: &Tor) {
    let Some(h) = now::hud() else { return }; // not Instance: after leaving a round its getter builds an empty HUD
    let dead = tor.i_am_dead;
    // Buttons of the game that an ordinary Crewmate has not. Haunting (AbilityButton) has every ghost.
    hide_tree(h.KillButton());
    hide_tree(h.SabotageButton());
    hide_tree(h.ImpostorVentButton());
    if !dead { hide_tree(h.AbilityButton()); }
    let (buttons, garlic) = buttons(tor);
    // Bar at the bottom right: only the buttons of a Crewmate stay (Use, Report, Pet, for a ghost Haunt). Everything else is missing,
    // also buttons of other mods and the second "AbilityButton" of roles that are Engineers for the game.
    if let Some(bar) = h.UseButton().live().and_then(|b| b.tr().parent().live()) {
        // Haunting only for a real ghost (no report button any more): after a revival the Engineer symbol stands there for a while.
        let ghost = dead && !h.ReportButton().live().is_some_and(|b| b.on());
        for k in reads::kids(bar).iter() {
            if !k.t.alive() || !k.t.on() || matches!(&*k.name, "UseButton" | "ReportButton" | "PetButton") || ghost && &*k.name == "AbilityButton" { continue; }
            if garlic.alive() && garlic.object().same(k.t.object()) { continue; }
            hide_tree(*k.t);
        }
    }
    // All buttons of TOR with cooldown, charges and label. Except for the garlic: every living player has it, it gives no role away.
    for b in &buttons { if !b.same(garlic) { hide_tree(*b); } }
    task_panel(h, me);
    flash(h, tor);
    if h.Chat().alive() { chat_rules::apply(h.Chat(), dead); } // in the round fully off in public, in a meeting only public bubbles
    // Kill animation when the local player is the killer. Also by its state: it is open and the local player lives, so he is not the
    // victim but killer or onlooker of a role; a Crewmate never sees that.
    if let Some(k) = h.KillOverlay().live() {
        if k.IsOpen() { if KILL_BY_ME.get() || !dead { hide_tree(k); } } else if ms() >= KILL_WINDOW.get().0 { KILL_BY_ME.set(false); }
    }
    kill_extras(h);
    if phase::IN_ROUND.get() { hud_rules::apply(h, tor); }
    // Portable minigames of roles (Hacker: vitals and door log, Security Guard: cameras)
    if let Some(g) = Minigame::Instance().live() {
        if [tor.hacker_vitals, tor.hacker_log, tor.security_cameras].into_iter().any(|m| m.alive() && m.same(g)) { hide_tree(g) } else { camera_screens::collect(g) }
    }
}
/// The buttons of TOR and the one for the garlic. The list is read again when its length changes, one is gone, and every eighth frame.
fn buttons(tor: &Tor) -> (Vec<ActionButton>, ActionButton) {
    static ROWS: Rows<ActionButton> = Rows::new("rows|TheOtherRoles.Objects.CustomButton|buttons|actionButton");
    let frame = runner::frame();
    state(|s| {
        if !s.buttons_seen.is_some_and(|(n, f)| n == tor.buttons && frame - f < 8) || s.buttons.iter().any(|b| !b.alive()) {
            s.buttons_seen = Some((tor.buttons, frame));
            s.buttons.clear();
            if tor.buttons > 0 { ROWS.each(|b| if b.alive() { s.buttons.push(Gc::new(*b)) }); }
            s.garlic = tor::HudManagerStartPatch::garlicButton().some().map_or(ActionButton::NULL, |g| g.actionButton()).into();
        }
        (s.buttons.iter().map(|b| **b).collect(), *s.garlic)
    })
}

fn task_panel(h: HudManager, me: PlayerControl) {
    let Some(panel) = h.TaskPanel().live() else { return };
    let mut tab = state(|s| *s.task_tab);
    if !tab.alive() {
        tab = panel.tab().live().and_then(|t| t.tr().FindChild("TabText_TMP").live()).map_or(TMP_Text::NULL, |t| t.get::<TMP_Text>());
        state(|s| s.task_tab = tab.into());
    }
    if tab.alive() { twins::text(tab, &names::crew_tab(me), Color::WHITE); }
    let Some(list) = panel.taskText().live() else { return };
    let real = reads::text(list.up());
    let given = now::data(me).map_or(0, |d| d.Tasks().len());
    if own_tasks::read_count() != Some(given) || state(|s| !s.task_source.same(real) && s.task_source.units() != real.units() || s.task_public.is_empty()) {
        let public = names::crew_task_list(me, &real.to_string()).into();
        state(|s| { s.task_source = real.into(); s.task_public = public; });
    }
    let public = state(|s| s.task_public.clone());
    twins::text(list, &public, list.m_fontColor());
    fit_task_panel(panel, list, tab);
}
/// The game sizes the box and the tab of the task list by the REAL text in every frame (box: text and margin, place: half the box, tab
/// at its right, closed: moved left by its width). With another text the size would tell that lines are missing. So in the pass they
/// get the size of the public text. Computed with the difference of both texts, the margins of the game cancel out.
fn fit_task_panel(panel: TaskPanelBehaviour, list: TextMeshPro, tab: TMP_Text) {
    let (Some(copy), Some(back)) = (twins::copy_of(list), panel.background().live().filter(|b| b.sprite().alive())) else { return };
    let t = back.tr();
    let scale = raw::scale(t);
    if scale.x < 0.001 || scale.y < 0.001 { return; } // empty list: the game shows no box
    // Measured by walking over every letter: again when a text has changed, and every eighth frame
    let (real, frame) = (key(reads::text(list.up())), runner::frame());
    let known = state(|s| s.panel.as_ref().filter(|p| p.0 == real && p.1 == s.task_public && (2..8).contains(&(frame - p.2))).map(|p| p.3));
    let d = known.unwrap_or_else(|| {
        let d = (copy.textBounds().extents - list.textBounds().extents) * 2.0;
        state(|s| { let since = match &s.panel { Some(p) if p.0 == real && p.1 == s.task_public && frame - p.2 < 2 => p.2, _ => frame }; s.panel = Some((real, s.task_public.clone(), since, d)); });
        d
    });
    if d.x.abs() < 0.005 && d.y.abs() < 0.005 { return; }
    let want = v3((scale.x + d.x).max(0.05), (scale.y + d.y).max(0.05), scale.z);
    let pos = raw::local_position(t);
    let to = v3(pos.x * want.x / scale.x, pos.y * want.y / scale.y, pos.z);
    pass::local_scale(t, want);
    pass::local_position(t, to);
    if let Some(tab) = panel.tab().live() { let t = tab.tr(); let p = raw::local_position(t); pass::local_position(t, v3(p.x + 2.0 * (to.x - pos.x), p.y, p.z)); }
    // Closed (timer 0) the list stands left by the width of its box, in between with SmoothStep
    let k = panel.timer().clamp(0.0, 1.0);
    let closed = 1.0 - k * k * (3.0 - 2.0 * k);
    if closed > 0.001 {
        let width = back.sprite().bounds().extents.x * 2.0;
        let t = panel.tr();
        let p = raw::local_position(t);
        pass::local_position(t, v3(p.x - width * (want.x - scale.x) * closed, p.y, p.z));
    }
    twins::refollow(list); // the copies still stand where their originals were
    if tab.alive() { twins::refollow(tab); }
}

/// Coloured flash of TOR (Helpers.showFlash): Seer, Medic shield, Snitch, Tracker ... Reactor and oxygen alarm use the same surface, but
/// not showFlash. Besides the patch the state tells it: on, see-through and no alarm (TOR covers 75 % at most; fading and the background
/// of the draft are opaque). And copies of the kill timer's text at the HUD: text of the flash, "Snitch is alive: c/t".
fn flash(h: HudManager, tor: &Tor) {
    if let Some(full) = h.FullScreen().live() {
        if raw::enabled(full.up()) && full.shown() {
            let alarm = !h.ReactorFlash().is_null() || !h.OxyFlash().is_null();
            if ms() < FLASH_UNTIL.get() || !alarm && raw::tint(full).a < 0.99 { hide_tree(full); }
        }
    }
    let root = h.tr();
    let n = raw::child_count(root);
    if n != state(|s| s.root_children) {
        if let Some(timer) = h.KillButton().live().and_then(|k| k.cooldownTimerText().live()) {
            let clone = format!("{}(Clone)", timer.name());
            let list = (0..n).map(|i| raw::child(root, i)).filter(|c| c.name().is(&clone) && !is_settings_text(c.object(), tor)).map(|c| Gc::new(c.object())).collect();
            state(|s| { s.root_children = n; s.root_clones = list; });
        }
    }
    let list: Vec<GameObject> = state(|s| { s.flash_texts.retain(|t| t.alive()); s.root_clones.iter().map(|o| **o).chain(s.flash_texts.iter().map(|t| t.object())).collect() });
    for o in list { trees::hide(o); }
}
/// After showFlash: its text is a copy of the kill timer at the HUD.
pub fn note_flash_texts() {
    let Some(h) = now::hud() else { return };
    let Some(timer) = h.KillButton().live().and_then(|k| k.cooldownTimerText().live()) else { return };
    let clone = format!("{}(Clone)", timer.name());
    let root = h.tr();
    for c in (0..raw::child_count(root)).map(|i| raw::child(root, i)).filter(|c| c.name().is(&clone)) {
        let t = c.get::<TMP_Text>();
        if t.alive() { state(|s| if !s.flash_texts.iter().any(|x| x.same(t)) { s.flash_texts.push(t.into()) }); }
    }
}
/// Texts of TOR's list of settings and summary in the round (F1, public truth)
fn is_settings_text(o: GameObject, tor: &Tor) -> bool {
    // The four texts come and go with their background
    tor.summary_text.alive() && tor.summary_text.object().same(o) || tor.settings_back.alive() && tor::HudManagerUpdate::settingsTMPs().to_vec().into_iter().any(|t| t.alive() && t.object().same(o))
}
pub fn is_settings_list(o: GameObject, tor: &Tor) -> bool { [tor.settings_back, tor.summary_back].into_iter().any(|x| x.alive() && x.same(o)) || is_settings_text(o, tor) }

/// After a kill by the local player: objects that appear directly at the HUD within 5 s (kill scenes of other mods) are missing in public
/// as long as they are active.
fn kill_extras(h: HudManager) {
    let (until, first) = KILL_WINDOW.get();
    let open = ms() < until;
    if open {
        let root = h.tr();
        for i in first.max(0)..raw::child_count(root) { let o = raw::child(root, i).object(); state(|s| if !s.kill_extras.iter().any(|x| x.same(o)) { s.kill_extras.push(o.into()) }); }
    }
    let list: Vec<GameObject> = state(|s| { s.kill_extras.retain(|o| o.alive() && (open || raw::in_scene(**o))); s.kill_extras.iter().map(|o| **o).collect() });
    for o in list { trees::hide(o); }
}

// ---- arrows, symbols, gauges -----------------------------------------------------------------------------------------------

fn hints(tor: &Tor) {
    let arrows: Vec<(ArrowBehaviour, bool)> = { let mut a = ARROWS.borrow_mut(); a.retain(|a| a.0.alive()); a.iter().map(|a| (*a.0, a.1)).collect() };
    for (a, own) in arrows {
        // Of other mods: without a parent and with the picture of The Other Roles
        if own || a.tr().parent().is_null() && a.image().live().is_some_and(|i| !i.sprite().is_null() && i.sprite().same(tor::Arrow::getSprite())) { hide_tree(a); }
    }
    let frame = runner::frame();
    // Symbols at the bottom left (Arsonist, Bounty Hunter, Pursuer ...)
    let icons: Vec<PoolablePlayer> = state(|s| {
        if !s.icons_seen.is_some_and(|(n, f)| n == tor.icons && frame - f < 8) || s.icons.iter().any(|p| !p.alive()) {
            s.icons_seen = Some((tor.icons, frame));
            s.icons = if tor.icons > 0 { tor::TORMapOptions::playerIcons().to_vec().into_iter().filter(|(_, p)| p.alive()).map(|(_, p)| Gc::new(p)).collect() } else { Vec::new() };
        }
        s.icons.iter().map(|p| **p).collect()
    });
    for p in icons { hide_tree(p); }
    trees::hide(tor.danger_meter);
    hide_tree(tor.bounty_text);
}

// ---- map -------------------------------------------------------------------------------------------------------------------

fn map(me: PlayerControl, tor: &Tor) {
    const BLUE: Color = Color::rgb(0.05, 0.2, 1.0);
    let Some(m) = MapBehaviour::Instance().live().filter(|m| m.IsOpen()) else { return };
    map_marks(m, tor);
    // Counting players from anywhere (Hacker, Yoyo, buttons of the special modes): a Crewmate sees that only at the admin table. Away
    // from one the whole map is missing in public, and also at one while the hack runs, which colours the symbols.
    if m.countOverlay().live().is_some_and(|o| o.shown()) {
        if tor.is(tor.hacker) && tor.hacker_timer > 0.0 || !at_admin(me) { hide_tree(m); }
        return; // this map is green for everybody, nothing to recolour
    }
    hide_tree(m.infectedOverlay());
    own_tasks::marks(m);
    let Some(p) = m.ColorControl().live() else { return };
    if let Some(r) = p.rend().live() { pass::tint(r, BLUE.alpha(raw::tint(r).a)); }
    if let Some(m) = p.mesh().live().and_then(|m| m.material().live()) { let id = raw::COLOR.id(); if raw::has(m, id) { pass::color(m, id, BLUE.alpha(raw::color(m, id).a)); } }
}
/// TOR and other mods hang their points as copies beside HerePoint or directly at the map. Public stays what is in the template of the
/// map, and the points everybody sees. Everything else is missing, also points that future mods add.
fn map_marks(m: MapBehaviour, tor: &Tor) {
    let here = m.HerePoint();
    let Some(space) = here.live().and_then(|h| h.tr().parent().live()) else { self_check::gap("MapBehaviour.HerePoint") };
    let ship = ShipStatus::Instance();
    if state(|s| s.map_places.is_none()) {
        let prefab = if ship.alive() { ship.MapPrefab() } else { MapBehaviour::NULL };
        let Some(there) = prefab.live().and_then(|p| p.HerePoint().live()).and_then(|h| h.tr().parent().live()) else { self_check::gap("ShipStatus.MapPrefab") };
        let mut places = reads::names_of(there);
        places.insert("Atlas_FunPing".into()); // onlookers' point of the Atlas maps, for everybody
        let mut roots = reads::names_of(prefab.tr());
        roots.extend(["Atlas_VCrisisNoise".into(), "UTSMapLangDropdown".into()]); // radio noise of a crisis, language of the map: for everybody
        state(|s| { s.map_places = Some(places.into()); s.map_roots = roots.into(); });
    }
    let frame = runner::frame();
    // Vents that TOR puts on the map only for the Trickster and ghosts
    if frame - state(|s| s.role_vents_at) >= 15 {
        let list = if ship.alive() { ship.AllVents().iter().filter(|v| v.alive() && v.name().to_string().starts_with("JackInThe")).map(|v| format!("vent {} icon", v.Id())).collect() } else { HashSet::new() };
        state(|s| { s.role_vents_at = frame; s.role_vents = list.into(); });
    }
    let (places, roots, role_vents) = state(|s| (s.map_places.clone().unwrap_or_default(), s.map_roots.clone(), s.role_vents.clone()));
    for k in reads::kids(space).iter() {
        if !k.t.alive() || !k.t.on() || k.t.same(here.tr()) || places.contains(&*k.name) || public_mark(&k.name, tor.i_am_dead, &role_vents) { continue; }
        hide_unknown("Karte", &k.name, *k.t);
    }
    if space.same(m.tr()) { return; }
    for k in reads::kids(m.tr()).iter() { if k.t.alive() && k.t.on() && !roots.contains(&*k.name) { hide_unknown("Karte", &k.name, *k.t); } }
}
/// Points everybody sees: pings of Forgotten Fixes, vents (client option of TOR, the same for every role), and for a ghost all players.
fn public_mark(name: &str, dead: bool, role_vents: &HashSet<String>) -> bool {
    name.starts_with("UsefulMapPing_") || name.starts_with("vent ") && name.ends_with(" icon") && (dead || !role_vents.contains(name)) || dead && name.starts_with("TOR HerePoint ")
}
/// Leaves out what no list knows; every name stands in the log once per session.
pub fn hide_unknown(place: &'static str, name: &str, t: Transform) {
    static SEEN: MainCell<RefCell<Vec<(&str, HashSet<String>)>>> = MainCell::new(RefCell::new(Vec::new()));
    hide_tree(t);
    let mut seen = SEEN.borrow_mut();
    let i = seen.iter().position(|s| s.0 == place).unwrap_or_else(|| { seen.push((place, HashSet::new())); seen.len() - 1 });
    if !seen[i].1.contains(name) && !trees::of(t.object()).is_empty() { seen[i].1.insert(name.into()); log::info(&format!("{place}: '{name}' ist nicht als öffentlich bekannt und fehlt im Stream.")); }
}
/// In reach of an admin table, with a little room? In doubt no.
fn at_admin(me: PlayerControl) -> bool {
    let Some(ship) = ShipStatus::Instance().live() else { return false };
    if !state(|s| s.admin_ship.same(ship)) { let l = ship.all_in_children::<MapConsole>(true).iter().map(Gc::new).collect(); state(|s| { s.admin_ship = ship.into(); s.admin = l; }); }
    let at = me.GetTruePosition();
    state(|s| s.admin.iter().any(|c| c.alive() && at.distance(raw::position(c.tr()).xy()) <= c.usableDistance().max(1.0) + 0.5))
}

fn vents() {
    let Some(ship) = ShipStatus::Instance().live() else { return };
    for v in ship.AllVents().iter() {
        let Some(m) = v.live().and_then(|v| v.myRend().live()).and_then(|r| r.sharedMaterial().live()) else { continue };
        if raw::has(m, raw::OUTLINE.id()) { pass::float(m, raw::OUTLINE.id(), 0.0); }
        if raw::has(m, raw::ADD_COLOR.id()) { pass::color(m, raw::ADD_COLOR.id(), Color::CLEAR); }
    }
}

// ---- intro -----------------------------------------------------------------------------------------------------------------

fn intro(i: IntroCutscene, me: Option<PlayerControl>, tor: &Tor) {
    let title = i.TeamTitle();
    // Role Draft: title "Currently Picking" and the feed are seen by all, the buttons with roles and the own line are not.
    if tor.drafting != 0 {
        // The base colour of the draft's texts comes from TeamTitle, which the intro turns red for Impostors.
        if title.alive() { pass::text_color(title.up(), crew_intro(title.m_fontColor().a)); }
        for b in tor::RoleDraft::buttons().to_vec() { hide_tree(b); }
        if let Some(feed) = tor.draft_feed.live() { twins::text(feed, &names::draft_feed(&names::string(feed.up())), crew_intro(1.0)); }
    } else if !phase::ROLE_PAGE.get() && title.alive() && title.shown() {
        twins::text(title, names::CREW, crew_intro(1.0));
        // "There is 1 Impostor among us" is only in the crew's intro. Public always.
        if i.ImpostorText().alive() { twins::set(i.ImpostorText(), Public { text: &names::impostor_line(), rgb: Color::WHITE, even_if_hidden: true, alpha: None }); }
        if let Some(m) = i.BackgroundBar().live().and_then(|b| b.material().live()) { let id = raw::COLOR.id(); if raw::has(m, id) { pass::color(m, id, crew_intro(raw::color(m, id).a)); } }
        lineup(i, me.unwrap_or_else(|| self_check::gap("PlayerControl.LocalPlayer")));
    }
    if let Some(t) = i.YouAreText().live() { twins::text(t, &names::plain(&t.text().to_string()), crew_intro(1.0)); }
    if i.RoleText().alive() { twins::text(i.RoleText(), names::CREW, crew_intro(1.0)); }
    if i.RoleBlurbText().alive() { twins::text(i.RoleBlurbText(), names::CREW_INTRO, crew_intro(1.0)); }
}
/// Line-up of the crew: everybody, the local player in the middle. Made once per intro, never in the real picture, in place of the real
/// one (an Impostor sees only his team, the Jackal only himself).
fn lineup(i: IntroCutscene, me: PlayerControl) {
    if !state(|s| s.lineup_intro.same(i)) {
        for p in state(|s| { s.lineup_intro = i.into(); core::mem::take(&mut s.lineup) }) { if p.alive() { UObject::Destroy(p.object()); } }
        let others = now::players().into_iter().filter(|p| p.PlayerId() != me.PlayerId() && now::data(*p).is_some_and(|d| !d.Disconnected()));
        let all: Vec<PlayerControl> = [me].into_iter().chain(others).collect();
        let depth = (all.len() as i32 + 1) / 2;
        CREATING_LINEUP.set(true);
        let made = guard(|| for (n, p) in all.iter().enumerate() {
            let icon = i.CreatePlayer(n as i32, depth.max(1), p.Data(), false);
            if !icon.alive() { continue; }
            icon.set_name("SmokescreenCrewLineup");
            icon.object().SetActive(true);
            for r in icon.all_in_children::<Renderer>(true).iter() { pass::park(r); }
            for t in icon.all_in_children::<TMP_Text>(true).iter() { t.set_text(names::plain(&t.text().to_string())); t.set_color(Color::WHITE); }
            state(|s| s.lineup.push(icon.into()));
        });
        CREATING_LINEUP.set(false);
        if let Err(e) = made { panic!("{e}"); }
    }
    let real: Vec<PoolablePlayer> = INTRO_PLAYERS.borrow().iter().map(|p| **p).collect();
    for p in real { hide_tree(p); }
    let own: Vec<PoolablePlayer> = state(|s| s.lineup.iter().map(|p| **p).collect());
    for p in own { if p.alive() { for r in trees::of(p.object()).iter() { pass::show(r); } } }
}

// ---- things of single roles in the world -----------------------------------------------------------------------------------

fn world(tor: &Tor) {
    // Detective: one holder with all footprints
    hide_tree(tor.footprints);
    if tor.is(tor.medium) && tor.medium_souls > 0 { for s in tor::Medium::souls().to_vec() { pass::hide(s); } }
    if tor.is(tor.seer) { seer_souls(); }
    if tor.is(tor.trapper) && tor.traps > 0 { static T: Rows<GameObject> = Rows::new("rows|TheOtherRoles.Objects.Trap|traps|trap"); T.each(|o| trees::hide(*o)); }
    if tor.is(tor.bomber) && tor.bomb_active == 0 { if let Some(b) = tor::Bomber::bomb().some() { trees::hide(b.bomb()); trees::hide(b.background()); } }
    if tor.boxes_are_vents == 0 && tor.boxes > 0 { static T: Rows<GameObject> = Rows::new("rows|TheOtherRoles.Objects.JackInTheBox|AllJackInTheBoxes|gameObject"); T.each(|o| trees::hide(*o)); }
    if (tor.is(tor.yoyo) || tor.i_am_dead) && tor.silhouettes > 0 {
        #[repr(C)] #[derive(Clone, Copy)] struct Row(GameObject, u32);
        static T: Rows<Row> = Rows::new("rows|TheOtherRoles.Objects.Silhouette|silhouettes|gameObject,visibleForEveryOne");
        T.each(|r| if r.1 == 0 { trees::hide(r.0) });
    }
    if tor.is(tor.portalmaker) { if let Some(p) = tor::Portal::firstPortal().some() { if tor::Portal::secondPortal().is_null() { trees::hide(p.portalGameObject()); } } }
    if tor.is(tor.security_guard) && tor.new_cameras > 0 { for c in tor::TORMapOptions::camerasToAdd().to_vec() { hide_tree(c); } }
}
/// Seer: souls where somebody died, root objects without a name and with the picture of a soul. Looked for once a second, and in every
/// frame of the two seconds after an exile.
fn seer_souls() {
    let (now, exile) = (ms(), now::exile());
    if state(|s| { if exile { s.last_exile = now; } let go = now - s.last_exile < 2000 || now >= s.souls_next; if go { s.souls_next = now + 1000; } go }) {
        let soul = guard(tor::Seer::getSoulSprite).unwrap_or(Sprite::NULL);
        let list = if soul.alive() { scene_roots(scene_now()).into_iter().filter(|o| o.alive()).map(|o| o.get::<SpriteRenderer>()).filter(|r| r.alive() && r.sprite().same(soul)).map(Gc::new).collect() } else { Vec::new() };
        state(|s| s.souls = list);
    }
    let list: Vec<SpriteRenderer> = state(|s| s.souls.iter().map(|r| **r).collect());
    for r in list { pass::hide(r); }
}

// ---- Security Guard: only he sees a sealed vent at once, all others after the next meeting ---------------------------------

fn vent_picture(v: Vent) -> SpriteRenderer { let t = v.tr(); if raw::child_count(t) > 3 && tor::Helpers::isFungle() { raw::child(t, 3).get::<SpriteRenderer>() } else { v.myRend() } }
/// Before RPCProcedure.sealVent on the client of the Security Guard: notes how the vent looks.
pub fn before_seal(id: i32) {
    let Some(me) = now::me() else { return };
    let guard = tor::SecurityGuard::securityGuard();
    if !guard.alive() || guard.PlayerId() != me.PlayerId() || !now::ship() { return; }
    let Some(v) = ShipStatus::Instance().AllVents().iter().find(|v| v.alive() && v.Id() == id) else { return };
    let r = vent_picture(v);
    if r.alive() { let look = Sealed { _vent: v.into(), rend: r.into(), sprite: r.sprite().into(), color: raw::tint(r) }; state(|s| { s.sealed.entry(key(v)).or_insert(look); }); }
}
/// From the meeting on everybody sees the seal.
pub fn seals_are_public() { state(|s| s.sealed.clear()); }

fn sealed_vents() {
    if now::meeting_or_exile() { return; }
    let looks: Vec<_> = state(|s| s.sealed.values().map(|l| (*l.rend, *l.sprite, l.color)).collect());
    for (r, sprite, color) in looks { if r.alive() { pass::sprite(r, sprite); pass::tint(r, color); } }
    // Without the patch: TOR renames the vent to "FutureSealedVent_..." only for the Security Guard. Public it gets the picture of an
    // ordinary vent of this map.
    let frame = runner::frame();
    if frame - state(|s| s.seal_scan) >= 15 {
        let (mut future, mut plain) = (Vec::new(), Sprite::NULL);
        if let Some(ship) = ShipStatus::Instance().live() {
            for v in ship.AllVents().iter().filter(|v| v.alive()) {
                let Some(r) = vent_picture(v).live() else { continue };
                let n = v.name().to_string();
                if n.starts_with("FutureSealedVent_") { if !state(|s| s.sealed.contains_key(&key(v))) { future.push(Gc::new(r)); } }
                else if plain.is_null() && !n.starts_with("SealedVent_") && !n.starts_with("JackInTheBoxVent_") { plain = r.sprite(); }
            }
        }
        state(|s| { s.seal_scan = frame; s.future_sealed = future; s.plain_vent = plain.into(); });
    }
    let (future, plain): (Vec<SpriteRenderer>, Sprite) = state(|s| (s.future_sealed.iter().map(|r| **r).collect(), *s.plain_vent));
    for r in future.into_iter().filter(|r| r.alive()) { if plain.alive() { pass::sprite(r, plain) } else { pass::hide(r) } pass::tint(r, Color::WHITE); }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn marks_on_the_map() {
        let own: HashSet<String> = ["vent 12 icon".to_string()].into();
        for (name, alive, dead) in [("UsefulMapPing_3", true, true), ("vent 1 icon", true, true), ("vent 12 icon", false, true), ("TOR HerePoint 4", false, true), ("HerePoint(Clone)", false, false), ("vent 1", false, false)] {
            assert_eq!((public_mark(name, false, &own), public_mark(name, true, &own)), (alive, dead), "{name}");
        }
    }
}
