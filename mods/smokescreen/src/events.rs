//! What the mask has to know the moment it happens. These patches only take notes: no state of the game, no argument and no result is
//! changed.
use crate::raw::{self, ms, Part};
use crate::{chat_rules, hud_rules, phase, rules};
use common::now;
use game::*;
use il2::prelude::*;

fn intro(i: IntroCutscene, role_page: bool) { phase::INTRO.set(i); phase::ROLE_PAGE.set(role_page); }
patch! { INTRO = IntroCutscene::M_CoBegin, (this: IntroCutscene) -> (steps: Obj); prefix @FIRST { intro(this, false); Run } }
patch! { TEAM = IntroCutscene::M_ShowTeam, (this: IntroCutscene, team: List<PlayerControl>, seconds: f32) -> (steps: Obj); prefix @FIRST { intro(this, false); Run } }
patch! { IMPOSTORS = IntroCutscene::M_BeginImpostor, (this: IntroCutscene, team: List<PlayerControl>); prefix @FIRST { intro(this, false); Run } }
patch! { CREW = IntroCutscene::M_BeginCrewmate, (this: IntroCutscene, team: List<PlayerControl>); prefix @FIRST { intro(this, false); Run } }
// From here on no line-up any more. The title of the team stays active, so its state does not tell.
patch! { ROLE = IntroCutscene::M_ShowRole, (this: IntroCutscene) -> (steps: Obj); prefix @FIRST { intro(this, true); Run } }
patch! { FIGURE = IntroCutscene::M_CreatePlayer, (this: IntroCutscene, i: i32, depth: i32, data: NetworkedPlayerInfo, impostor: bool) -> (made: PoolablePlayer); postfix {
    if !rules::CREATING_LINEUP.get() && made.alive() { rules::INTRO_PLAYERS.borrow_mut().push(made.into()); }
} }
patch! { INTRO_GONE = IntroCutscene::M_OnDestroy, (this: IntroCutscene); postfix {
    phase::INTRO.set(IntroCutscene::NULL);
    rules::INTRO_PLAYERS.borrow_mut().clear();
    rules::INTRO_ENDED.set(ms());
} }
patch! { END = EndGameManager::M_SetEverythingUp, (this: EndGameManager); prefix @FIRST { phase::END.set(this); Run } }
patch! { MEETING = MeetingHud::M_Start, (this: MeetingHud); postfix { rules::seals_are_public(); } }
patch! { HUD = HudManager::M_Start, (this: HudManager); prefix @FIRST { hud_rules::hud_starts(this); Run } }

// The Other Roles makes its arrows without a parent, a vanilla one is made as a child of its task.
patch! { ARROW = ArrowBehaviour::M_Awake, (this: ArrowBehaviour); postfix {
    let own = this.tr().parent().is_null() && this.object().name().is("Arrow");
    let mut a = rules::ARROWS.borrow_mut();
    if a.len() >= 64 { a.retain(|a| a.0.alive()); }
    a.push((this.into(), own));
} }

// Only the client of the Security Guard sees the new picture at once.
patch_tor! { SEAL = tor::RPCProcedure::M_sealVent, (id: i32); prefix @FIRST { rules::before_seal(id); Run } }
patch_tor! { FLASH = tor::Helpers::M_showFlash, (color: Color, duration: f32, message: Str);
    prefix { let until = ms() + (duration.max(0.0) * 1000.0) as i64 + 150; if until > rules::FLASH_UNTIL.get() { rules::FLASH_UNTIL.set(until); } Run }
    postfix { rules::note_flash_texts(); }
}

fn kill_shown(killer: NetworkedPlayerInfo, victim: NetworkedPlayerInfo) {
    let Some(me) = now::me().filter(|p| now::data(*p).is_some()) else { return };
    let mine = |i: NetworkedPlayerInfo| !i.is_null() && i.PlayerId() == me.PlayerId();
    if !mine(killer) || mine(victim) { return; }
    rules::KILL_BY_ME.set(true);
    // Other mods replace the animation with own objects at the HUD: what appears there from now on belongs to it (kill_extras).
    if let Some(h) = now::hud() { rules::KILL_WINDOW.set((ms() + 5000, raw::child_count(h.tr()))); }
}
patch! { KILL = KillOverlay::M_ShowKillAnimation, (this: KillOverlay, killer: NetworkedPlayerInfo, victim: NetworkedPlayerInfo); prefix { kill_shown(killer, victim); Run } }
patch! { KILL_OWN = KillOverlay::M_ShowKillAnimation_OverlayKillAnimation_NetworkedPlayerInfo_NetworkedPlayerInfo, (this: KillOverlay, scene: OverlayKillAnimation, killer: NetworkedPlayerInfo, victim: NetworkedPlayerInfo);
    prefix { kill_shown(killer, victim); Run } }

// Ordinary messages: everything added to the chat while one of these runs is for everybody. Counted down in a finalizer: left above
// zero by an exception, every later local line in a meeting (Trapper, Snitch ...) would count as public.
fn deliver(on: bool) { if on { chat_rules::DELIVERING.set(chat_rules::DELIVERING.get() + 1); } }
fn delivered(on: bool) -> bool { if on { chat_rules::DELIVERING.set((chat_rules::DELIVERING.get() - 1).max(0)); } false }
patch_tor! { RECEIVE = "PlayerControl|HandleRpc", (this: PlayerControl, call_id: u8, reader: MessageReader); state (on: bool);
    prefix @FIRST { on = call_id == RpcCalls::SendChat.0 || call_id == RpcCalls::SendQuickChat.0; deliver(on); Run }
    finalizer @LAST |e| { delivered(on) }
}
patch_tor! { SEND = "PlayerControl|RpcSendChat", (this: PlayerControl, text: Str) -> (sent: bool); state (on: bool); prefix @FIRST { on = true; deliver(on); Run } finalizer @LAST |e| { delivered(on) } }
patch_tor! { SEND_QUICK = "PlayerControl|RpcSendQuickChat", (this: PlayerControl, data: QuickChatPhraseBuilderResult) -> (sent: bool); state (on: bool); prefix @FIRST { on = true; deliver(on); Run } finalizer @LAST |e| { delivered(on) } }
patch! { LINE = ChatController::M_AddChat, (this: ChatController, from: PlayerControl, text: Str, censor: bool); state (before: usize);
    prefix @FIRST { before = chat_rules::newest(this); Run }
    postfix @LAST { chat_rules::added(this, before, false); }
}
patch! { NOTE = ChatController::M_AddChatNote, (this: ChatController, from: NetworkedPlayerInfo, kind: ChatNoteTypes); state (before: usize);
    prefix @FIRST { before = chat_rules::newest(this); Run }
    postfix @LAST { chat_rules::added(this, before, true); }
}
