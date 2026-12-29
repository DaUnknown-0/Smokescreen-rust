//! Private sounds. The stream window carries only the picture, the recording software takes the sound from the game itself. What only the
//! owner of a role hears would give the role away, so while the stream window runs the game does not play it, for the player neither.
//! Sounds everybody hears (bomb, fail, draft, click) stay.
use crate::{controller, settings::settings};
use game::*;
use il2::prelude::*;

/// From the callers of SoundEffectsManager.play in The Other Roles, in small letters.
const PRIVATE: [&str; 28] = ["engineerrepair", "shiftershift", "morphlingsample", "morphlingmorph", "medicshield", "hackerhack", "trackertrackplayer", "trackertrackcorpses", "vampirebite", "garlic",
    "tricksterplacebox", "portaluse", "jackalsidekick", "ligherlight", "lighterlight", "erasererase", "cleanerclean", "warlockcurse", "securityguardplacecam", "arsonistdouse", "vultureeat", "mediumask",
    "pursuerblank", "witchspell", "trappertrap", "timemastershield", "deputyhandcuff", "tricksteruseboxvent"];
fn is_private(path: &str) -> bool {
    let name = path.rsplit(['/', '\\']).next().unwrap_or("").to_ascii_lowercase();
    PRIVATE.contains(&name.strip_suffix(".ogg").unwrap_or(&name))
}
pub fn muted() -> bool { controller::ACTIVE.get() && settings().mute_private_sounds.get() }
fn block(path: Str) -> bool { muted() && !path.is_null() && is_private(&path.to_string()) }

patch_tor! { PLAY = tor::SoundEffectsManager::M_play, (path: Str, volume: f32, again: bool, music: bool) -> (source: AudioSource); prefix { if !block(path) { return Run; } source = AudioSource::NULL; Skip } }
patch_tor! { AT = tor::SoundEffectsManager::M_playAtPosition, (path: Str); prefix { if block(path) { Skip } else { Run } } }

il2::on_test! {
    // rolesound <name>: plays it as a button of a role does; the answer says whether something sounds
    "rolesound" => |a| { let s = tor::SoundEffectsManager::play(a.first().copied().unwrap_or("engineerRepair"), 0.8, false, false); format!("muted {} plays {}", muted(), s.alive() && s.isPlaying()) };
}

#[cfg(test)]
mod tests {
    #[test]
    fn names() {
        for (path, want) in [("hackerHack", true), ("HACKERHACK.OGG", true), ("sounds/vampireBite.ogg", true), (r"a\b\garlic", true), ("bombDefused", false), ("fail", false), ("", false), ("garlic/", false)] { assert_eq!(super::is_private(path), want, "{path}"); }
    }
}
