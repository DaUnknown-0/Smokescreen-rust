//! Targets in other mods. A rule that cannot work tightly right now because its target is missing makes the picture invalid.
use crate::log;
use il2::prelude::*;

static GAP: MainCell<Cell<bool>> = MainCell::new(Cell::new(false));
static NOTED: MainCell<RefCell<(usize, Vec<String>)>> = MainCell::new(RefCell::new((0, Vec::new())));

/// Ends the pass: the stream shows its still picture.
#[cold]
pub fn gap(why: &str) -> ! { GAP.set(true); panic!("{why}") }
/// Was the error that has just been caught a gap?
pub fn was_gap() -> bool { GAP.replace(false) }
/// Counts a target; a missing one is logged once.
pub fn note(target: &str, present: bool) {
    let mut n = NOTED.borrow_mut();
    n.0 += 1;
    if present || n.1.iter().any(|t| t == target) { return; }
    n.1.push(target.to_string());
    log::warn(&format!("Selbstprüfung: Ziel fehlt: {target} (betroffene Lage wird ungültig gemeldet)"));
}
/// Once at the first frame, when all plugins are loaded.
pub fn run() {
    if let Err(e) = guard(crate::collection::resolve) { return log::warn(&format!("Selbstprüfung: {e}")); }
    let n = NOTED.borrow();
    log::info(&format!("Selbstprüfung: {} Ziele geprüft, {} fehlen{}", n.0, n.1.len(), if n.1.is_empty() { ".".into() } else { format!(": {}", n.1.join(", ")) }));
}
