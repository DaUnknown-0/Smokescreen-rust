//! Unknown's Smokescreen: a second, public picture of the game for the stream.
use il2::prelude::*;

mod camera_screens;
mod chat_rules;
mod collection;
mod controller;
mod events;
mod foreign;
mod gpu_path;
mod halloween;
mod hud_rules;
mod log;
mod memory_path;
mod menu;
mod names;
mod nightfall;
mod obs_client;
mod obs_files;
mod obs_setup;
mod options_button;
mod own_look;
mod own_pet;
mod own_tasks;
mod pass;
mod patch_notes;
mod phase;
mod preview;
mod raw;
mod reads;
mod registry;
mod role_sounds;
mod rules;
mod runner;
mod self_check;
mod settings;
mod stream_output;
mod stream_window;
mod tor_now;
mod twins;
mod vision;
mod win32;

/// The patches that run. Of `common` only those that keep a click on the settings menu away from the buttons of the game under it; its
/// other parts are those of TOR - Forgotten Fixes and stay asleep.
const PARTS: [&str; 4] = ["smokescreen::", "common::modal::DOWN", "common::modal::UP", "common::modal::REPEAT"];

const VERSION: &str = include_str!("../version.txt").trim_ascii_end();

pub fn load() {
    let s = settings::settings();
    controller::start();
    il2::hook::only(&PARTS);
    il2::hook::install_all();
    info!("Unknown's Smokescreen v{VERSION} loaded. Activation: {:?}, menu key {}, pause key {}.", settings::activation(), settings::key_name(s.menu_key.get()), settings::key_name(s.pause_key.get()));
}

#[cfg(test)]
mod tests {
    #[test]
    fn parts() {
        use il2::hook::Entry;
        let names: Vec<&str> = il2::hook::all().filter_map(|e| match e { Entry::Game(p) => Some(p.name), Entry::Net(p) => Some(p.name), Entry::Frame(p) => Some(p.name), _ => None }).collect();
        for p in super::PARTS { assert!(names.iter().any(|n| n.starts_with(p)), "nothing starts with {p}: {names:?}"); }
    }
}
