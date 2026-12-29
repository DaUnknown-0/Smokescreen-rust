//! The settings file, and what older versions left in it.
use game::KeyCode;
use il2::host::{path, Dir, Setting};
use il2::prelude::*;
use std::cell::OnceCell;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Activation { StreamerMode, Always, Off }
impl Activation {
    fn of(i: i32) -> Activation { match i { 0 => Activation::StreamerMode, 1 => Activation::Always, _ => Activation::Off } }
    pub fn next(self) -> Activation { Activation::of((self as i32 + 1) % 3) }
}
pub fn activation() -> Activation { Activation::of(thunk!("call|UnknownsSmokescreen.SmokescreenPlugin|Activation" => i32)) }
pub fn set_activation(a: Activation) { thunk!("call|UnknownsSmokescreen.SmokescreenPlugin|SetActivation" => (), a as i32 => i32) }
pub fn key_name(k: KeyCode) -> String { thunk!("call|UnknownsSmokescreen.SmokescreenPlugin|KeyName" => Str, k.0 => i32).to_string() }

pub struct Settings { pub menu_key: Setting<KeyCode>, pub pause_key: Setting<KeyCode>, pub status_line: Setting<bool>, pub mute_private_sounds: Setting<bool> }
static ALL: MainCell<OnceCell<Settings>> = MainCell::new(OnceCell::new());
pub fn settings() -> &'static Settings { ALL.get_or_init(bind) }

/// The order is the one of the file.
fn bind() -> Settings {
    // Read before binding: BepInEx saves the file with the first entry and drops the comments of entries that are not bound yet.
    let file = path(Dir::Config).join("com.daunknown.smokescreen.cfg");
    let text = if file.exists() { std::fs::read(&file).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_else(|e| { warning!("Config check failed: {e}"); String::new() }) } else { String::new() };
    let known = has_key(&text, "General", "Activation");
    let old = thunk!("call|UnknownsSmokescreen.SmokescreenPlugin|BindActivation" => Str, known => bool).to_string();
    if !known { info!("Config: Activation set to {:?} (from {old}).", activation()); }
    let menu_key = Setting::bind("General", "MenuKey", KeyCode::F3, "Opens the Smokescreen settings menu (also reachable through the game's options menu).");
    let pause_key = Setting::bind("General", "PauseKey", KeyCode::F5, "Pauses the stream window: it shows the still image until the key is pressed again.");
    if has_old_pause_key(&text) { pause_key.set(KeyCode::F5); info!("Config: PauseKey moved from F7 to F5."); }
    Settings {
        menu_key, pause_key,
        status_line: Setting::bind("General", "StatusOverlay", true, "Shows a small status line in the game window (never in the stream window)."),
        mute_private_sounds: Setting::bind("Audio", "NeutralRoleSounds", true, "While the stream window runs, sounds that only you would hear are not played, for you either: private ability sounds of \
The Other Roles (hack, bite, shield, track ...) and private sounds of other mods that ask Smokescreen first (for example the \
Unknown's mods). The recording software takes the sound from the game itself, so they would give your role away."),
    }
}

/// Section, key, value and the default noted above it, for every entry.
fn entries(text: &str) -> impl Iterator<Item = (&str, &str, &str, Option<&str>)> {
    let (mut section, mut standard) = ("", None);
    text.lines().map(str::trim).filter_map(move |line| {
        if let Some(d) = line.strip_prefix("# Default value:") { standard = Some(d.trim()); return None; }
        if line.is_empty() || line.starts_with('#') { return None; }
        if let Some(s) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) { section = s.trim(); return None; }
        let (key, value) = line.split_once('=').unwrap_or_default();
        Some((section, key.trim(), value.trim(), standard.take()))
    })
}
fn has_key(text: &str, section: &str, key: &str) -> bool { entries(text).any(|e| (e.0, e.1) == (section, key)) }
/// Up to 1.0.1 the pause key was F7 by default, which is also the key of another tool. BepInEx writes the default above every value, so an
/// F7 the player picked later is told apart.
fn has_old_pause_key(text: &str) -> bool { entries(text).find(|e| (e.0, e.1) == ("General", "PauseKey")).is_some_and(|e| e.2 == "F7" && e.3 == Some("F7")) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_older_versions_left() {
        let file = |key: &str, standard: &str| format!("## Settings file\r\n\r\n[Audio]\r\nPauseKey = F7\r\n\r\n[General]\r\n\r\n## Pauses the stream\r\n# Setting type: KeyCode\r\n# Default value: {standard}\r\n# Acceptable values: None, F7\r\nPauseKey = {key}\r\n\r\nEnabled = false\r\n");
        assert!(has_old_pause_key(&file("F7", "F7")));
        assert!(!has_old_pause_key(&file("F7", "F5")), "picked by the player");
        assert!(!has_old_pause_key(&file("F8", "F7")));
        assert!(!has_old_pause_key("[General]\nPauseKey = F7"));
        assert!(!has_old_pause_key(""));
        // A default belongs to the next entry only
        assert!(!has_old_pause_key("[General]\n# Default value: F7\nMenuKey = F3\nPauseKey = F7"));
        assert!(has_key(&file("F7", "F7"), "General", "Enabled") && !has_key(&file("F7", "F7"), "General", "Activation"));
        assert!(!has_key("[Mask]\nActivation = Off\n#Activation = Off", "General", "Activation") && has_key("[General]\nActivation=Off", "General", "Activation"));
        assert_eq!([0, 1, 2].map(|i| Activation::of(i).next()), [Activation::Always, Activation::Off, Activation::StreamerMode]);
    }
}
