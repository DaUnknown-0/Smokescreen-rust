//! Chat. In the round a living Crewmate has none (only Lovers), so it is missing in public. In a meeting, in the lobby and for the dead a
//! bubble is public only when
//!   - it came as an ordinary message of a player for everybody (RPC SendChat / SendQuickChat, or the own one through RpcSendChat), or is
//!     a note of the game (AddChatNote, "has voted"), and
//!   - it came in a meeting, in the lobby or when the local player was dead (otherwise only a Lover sees it), and
//!   - its text has not changed since (bubbles come from a pool and are used again).
//! Everything else (messages of roles and systems put in locally, of TOR or other mods, of Lovers, warnings) is missing, also later.
//! Public bubbles move up over the private ones, only in the pass. The dot shines in public only after a public bubble.
use crate::pass::{self, hide_tree};
use crate::raw::{self, key, Map, Part};
use crate::reads;
use common::now;
use game::*;
use il2::prelude::*;

struct Mark { bubble: Gc<ChatBubble>, text: Gc<Str>, public: bool }
static MARKS: MainCell<RefCell<Option<Map<Mark>>>> = MainCell::new(RefCell::new(None));
/// How deep we are in the delivery of an ordinary message
pub static DELIVERING: MainCell<Cell<i32>> = MainCell::new(Cell::new(0));
static UNREAD: MainCell<Cell<bool>> = MainCell::new(Cell::new(false));

pub fn scene_changed() { *MARKS.borrow_mut() = None; UNREAD.set(false); }
pub fn newest(chat: ChatController) -> usize { guard(|| chat.chatBubblePool().activeChildren().slice().last().copied()).ok().flatten().filter(|b| b.alive()).map_or(0, key) }

/// After ChatController.AddChat / AddChatNote: sorts the new bubble in.
pub fn added(chat: ChatController, before: usize, note: bool) {
    if !chat.alive() || !now::hud().is_some_and(|h| h.Chat().alive() && h.Chat().same(chat)) { return; }
    let list = chat.chatBubblePool().activeChildren();
    let Some(b) = list.slice().last().copied().filter(|b| b.alive() && key(*b) != before) else { return };
    let bubble = b.obj().cast::<ChatBubble>();
    if bubble.is_null() { return; }
    let public = (note || DELIVERING.get() > 0) && (now::meeting() || now::lobby() || now::i_am_dead());
    let mut marks = MARKS.borrow_mut();
    let marks = marks.get_or_insert_with(Map::default);
    marks.insert(key(bubble), Mark { bubble: bubble.into(), text: text_of(bubble).into(), public });
    if public && !chat.IsOpenOrOpening() { UNREAD.set(true); }
    if marks.len() > 512 { let live: raw::Set = list.iter().filter(|b| b.alive()).map(key).collect(); marks.retain(|_, m| live.contains(&key(*m.bubble))); }
}
fn text_of(b: ChatBubble) -> Str { let t = b.TextArea(); if t.alive() { reads::text(t.up()) } else { Str::NULL } }
fn is_public(b: ChatBubble) -> bool { MARKS.borrow().as_ref().and_then(|m| m.get(&key(b))).is_some_and(|m| m.public && m.text.units() == text_of(b).units()) }

pub fn apply(chat: ChatController, dead: bool) {
    if !now::meeting() && !dead { return hide_tree(chat); }
    if chat.IsOpenOrOpening() { UNREAD.set(false); }
    if !UNREAD.get() { hide_tree(chat.chatNotifyDot()); }
    let mut rows: Vec<(ChatBubble, f32, bool)> = Vec::new();
    for b in chat.chatBubblePool().activeChildren().copy() {
        if !b.alive() || !b.shown() { continue; }
        let b = b.obj().cast::<ChatBubble>();
        if !b.is_null() { rows.push((b, raw::local_position(b.tr()).y, is_public(b))); }
    }
    rows.sort_by(|a, b| a.1.total_cmp(&b.1));
    let heights: Vec<(f32, bool)> = rows.iter().map(|r| (r.1, r.2)).collect();
    for ((b, _, _), shift) in rows.into_iter().zip(shifts(&heights)) {
        let Some(shift) = shift else { hide_tree(b); continue };
        let t = b.tr();
        if shift > 0.0001 { let p = raw::local_position(t); pass::local_position(t, v3(p.x, p.y - shift, p.z)); }
        // Impostors see team mates and the Spy in red: white in public
        if let Some(n) = b.NameText().live() { let c = n.m_fontColor(); if c.r < 0.99 || c.g < 0.99 || c.b < 0.99 { pass::text_color(n.up(), Color::WHITE.alpha(c.a)); } }
    }
}
/// From the bottom up: every private bubble gives its room (up to the next one above) free, and all public ones above move down by it.
/// None for a private one.
fn shifts(rows: &[(f32, bool)]) -> Vec<Option<f32>> {
    let mut shift = 0.0;
    rows.iter().enumerate().map(|(i, (y, public))| {
        if *public { return Some(shift); }
        if let Some(next) = rows.get(i + 1) { shift += next.0 - y; }
        None
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn public_bubbles_close_up() {
        assert_eq!(shifts(&[(0.0, true), (1.0, false), (3.0, true), (4.0, false), (4.5, false), (5.0, true)]), [Some(0.0), None, Some(2.0), None, None, Some(3.0)]);
        assert_eq!(shifts(&[(0.0, false)]), [None]);
        assert!(shifts(&[]).is_empty());
    }
}
