//! Public texts, built the way The Other Roles builds them for an ordinary Crewmate (PlayerControlPatch.updatePlayerInfo,
//! HudManagerUpdatePatch.setNameTags, Helpers.getRoleString, IntroCutscene).
use crate::{own_tasks, reads};
use game::*;
use il2::prelude::*;
use std::collections::HashMap;
use std::rc::Rc;

pub const CREW: &str = "Crewmate";
pub const CREW_INTRO: &str = "Find the Impostors";
/// `Helpers.cs(Color.white, "Crewmate: Find the Impostors")`
const CREW_LINE: &str = "<color=#FFFFFFFF>Crewmate: Find the Impostors</color>";

/// Without `<...>`
pub fn no_markup(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(a) = rest.find('<') {
        let Some(b) = rest[a..].find('>') else { break };
        out.push_str(&rest[..a]);
        rest = &rest[a + b + 1..];
    }
    out + rest
}

/// The name without colour and without what only a role sees: heart of the Lovers, § of the Lawyer, $ of the former Thief, brackets
/// of the Medic shield, (G)/(M)/(J) of the Mafia. The public mark (L)/(D) for light and dark stays. TOR builds the name in a meeting
/// in this order: Mafia letter, heart, §, $, then the shade, last the brackets around everything. So it comes off from the outside in.
pub fn plain(text: &str) -> String {
    let mut s = no_markup(text);
    if s.len() >= 2 && s.starts_with('[') && s.ends_with(']') { s = s[1..s.len() - 1].to_string(); }
    let shade = [" (L)", " (D)"].into_iter().find(|t| s.ends_with(t)).unwrap_or("");
    s.truncate(s.len() - shade.len());
    while let Some(t) = [" ♥", " §", " $", " (G)", " (M)", " (J)"].into_iter().find(|t| s.ends_with(t)) { s.truncate(s.len() - t.len()); }
    s + shade
}
/// The same, remembered by its letters: The Other Roles makes the string anew in every frame.
pub fn plain_of(s: Str) -> Rc<str> {
    static KNOWN: MainCell<RefCell<Option<HashMap<Box<[u16]>, Rc<str>>>>> = MainCell::new(RefCell::new(None));
    let mut known = KNOWN.borrow_mut();
    let known = known.get_or_insert_with(HashMap::new);
    if let Some(t) = known.get(s.units()) { return t.clone(); }
    if known.len() > 512 { known.clear(); }
    let t: Rc<str> = plain(&s.to_string()).into();
    known.insert(s.units().into(), t.clone());
    t
}

fn tasks(p: PlayerControl) -> (i32, i32) {
    let list = common::now::data(p).map(|d| d.Tasks().copy()).unwrap_or_default();
    let (mut done, mut total) = (0, 0);
    for t in list.iter().filter(|t| !t.is_null()) { total += 1; done += t.Complete() as i32; }
    // Taken away (Copycat without tasks, dead neutral roles): what was given counts
    if total > 0 { (done, total) } else { own_tasks::count() }
}
fn task_info((done, total): (i32, i32)) -> String { if total > 0 { format!("<color=#FAD934FF>({done}/{total})</color>") } else { String::new() } }
/// A text that only changes with a number.
struct Kept(MainCell<RefCell<((i32, i32), Rc<str>)>>);
impl Kept {
    fn get(&self, n: (i32, i32), make: impl FnOnce() -> String) -> Rc<str> { let mut k = self.0.borrow_mut(); if k.0 != n || k.1.is_empty() { *k = (n, make().into()); } k.1.clone() }
}
macro_rules! kept { ($n:ident) => { thread_local! { static $n: Kept = Kept(MainCell::new(RefCell::new(((-1, -1), "".into())))); } } }
pub fn crew_meeting_info(p: PlayerControl) -> Rc<str> { kept!(TEXT); let n = tasks(p); TEXT.with(|k| k.get(n, || format!("{CREW} {}", task_info(n)).trim().to_string())) }
pub fn crew_tab(p: PlayerControl) -> Rc<str> { kept!(TEXT); let n = tasks(p); TEXT.with(|k| k.get(n, || format!("Tasks {}", task_info(n)))) }

static C_BUILDER: il2::meta::ClassRef = il2::meta::ClassRef::new("mscorlib.dll\0", "System.Text\0", "StringBuilder\0");
/// What a method of the game writes into its StringBuilder.
pub fn written(f: impl FnOnce(Obj)) -> String {
    static NEW: il2::meta::Method = il2::meta::Method::named(&C_BUILDER, ".ctor\0", 0);
    let b = Obj(unsafe { il2::api::object_new(C_BUILDER.get()) });
    unsafe { let m = NEW.get(); core::mem::transmute::<_, unsafe extern "C-unwind" fn(Obj, *const il2::api::MethodInfo)>((*m).ptr)(b, m) }
    f(b);
    b.show()
}
fn no_lines(s: &str) -> &str { s.trim_matches(['\r', '\n']) }

/// The list without the lines of roles (ImportantTextTask: role, modifier, Lovers, "Fake Tasks"), with the one of a Crewmate on top.
pub fn crew_task_list(p: PlayerControl, real: &str) -> String {
    guard(|| {
        let mut s = real.to_string();
        let mut ghost = false;
        for t in p.myTasks().copy() {
            let t = t.obj().cast::<ImportantTextTask>();
            if t.is_null() { continue; }
            let own = t.Text().to_string();
            ghost |= is_ghost_text(&own);
            let line = written(|b| t.AppendTaskText(b));
            if !line.is_empty() { s = s.replace(&line, ""); }
            if !own.is_empty() { s = s.replace(&format!("{own}\n"), "").replace(&own, ""); }
        }
        // Hint of the game's own role ("Engineer Hint / Can use the vents.") for what TOR runs as an Engineer. A Crewmate has none.
        if let Some(role) = common::now::data(p).and_then(|d| d.Role().live()) {
            let hint = written(|b| role.AppendTaskHint(b));
            if !hint.trim().is_empty() { s = s.replace(&hint, ""); }
        }
        own_tasks::read(p);
        if own_tasks::differs() { s = own_tasks::rebuild(&s); }
        let head = if ghost { format!("<color=#FF0000FF>{}</color>\n", ghost_texts().0) } else { String::new() };
        format!("{head}{CREW_LINE}\n{}", no_lines(&s))
    }).unwrap_or_else(|e| { crate::log::warn(&format!("Taskliste: {e}")); CREW_LINE.to_string() })
}

fn say(id: StringNames, other: &str) -> String {
    guard(|| no_markup(&TranslationController::Instance().GetString_StringNames_Array(id, nothing()).to_string())).unwrap_or_else(|_| other.to_string())
}
fn nothing() -> Arr<Obj> { static C: il2::meta::ClassRef = il2::meta::ClassRef::new("mscorlib.dll\0", "System\0", "Object\0"); Arr::values(C.get(), &[]) }
fn ghost_texts() -> &'static (String, String) {
    static T: std::sync::OnceLock<(String, String)> = std::sync::OnceLock::new();
    T.get_or_init(|| (say(StringNames::GhostDoTasks, "You're dead. Finish your tasks to win."), say(StringNames::GhostImpostor, "You're dead. You can still sabotage.")))
}
/// The head line of the dead, which the game puts first as an ImportantTextTask. TOR clears it away in a running round, also for a
/// Crewmate. So it is public exactly when it is in the real picture, and always with the sentence of the crew.
fn is_ghost_text(text: &str) -> bool {
    if text.is_empty() { return false; }
    let (crew, impostor) = ghost_texts();
    let t = no_markup(text);
    t == *crew || t == *impostor
}

/// "There is 1 Impostor among us"
pub fn impostor_line() -> Rc<str> {
    kept!(TEXT);
    let n = guard(|| GameOptionsManager::Instance().currentNormalGameOptions().NumImpostors()).unwrap_or(1);
    TEXT.with(|k| k.get((n, 0), || {
        let s = if n == 1 { say(StringNames::NumImpostorsS, "There is 1 Impostor among us") } else { say(StringNames::NumImpostorsP, &format!("There are {n} Impostors among us")) };
        s.replace("{0}", &n.to_string()).replace("[FF1919FF]", "").replace("[]", "")
    }))
}

/// Role Draft: the own line loses its role, all other lines stay (everybody sees them like this).
pub fn draft_feed(real: &str) -> String { real.split('\n').map(|l| if l.starts_with("You:") { "You:  Unknown Role" } else { l }).collect::<Vec<_>>().join("\n") }

/// `reads::text(t)` as a string
pub fn string(t: TMP_Text) -> String { reads::text(t).to_string() }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn markup_goes() {
        assert_eq!(no_markup("<color=#FF0000FF>Red</color> x"), "Red x");
        assert_eq!(no_markup("a < b"), "a < b");
        assert_eq!(no_markup("a <b"), "a <b");
        assert_eq!(no_markup("<<b>x>"), "x>");
        assert_eq!(no_markup("a\n<size=80%>b</size>"), "a\nb");
    }
    #[test]
    fn names_lose_what_a_role_sees() {
        for (real, public) in [
            ("Anna", "Anna"), ("", ""), ("<color=#FF1919FF>Anna</color>", "Anna"), ("Anna<color=#E839B2FF> ♥</color>", "Anna"),
            ("Anna ♥ §", "Anna"), ("Anna (G) ♥ § $", "Anna"), ("Anna (M)", "Anna"), ("Anna (J)", "Anna"),
            ("Anna (L)", "Anna (L)"), ("Anna ♥ (D)", "Anna (D)"), ("[Anna ♥ (L)]", "Anna (L)"), ("[Anna]", "Anna"),
            ("<color=#00FF00FF>[</color>Anna (G) (D)<color=#00FF00FF>]</color>", "Anna (D)"), ("[", "["), ("]", "]"), (" ♥", ""), ("Anna♥", "Anna♥"), ("Zoë ♥", "Zoë"),
        ] { assert_eq!(plain(real), public, "{real}"); }
    }
    #[test]
    fn feed_hides_the_own_pick() {
        assert_eq!(draft_feed("Welcome\nYou: <color=#fff>Jester</color>\nRed: Unknown Role"), "Welcome\nYou:  Unknown Role\nRed: Unknown Role");
        assert_eq!(draft_feed("Not You: x"), "Not You: x");
        assert_eq!(draft_feed(""), "");
    }
    #[test]
    fn counts() {
        assert_eq!(task_info((1, 4)), "<color=#FAD934FF>(1/4)</color>");
        assert_eq!(task_info((0, 0)), "");
        assert_eq!(no_lines("\r\n a \n\n"), " a ");
    }
}
