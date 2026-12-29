//! Port and password of the WebSocket server of OBS, from the settings file OBS itself keeps on this computer. Read only when the player
//! clicks. The password goes to 127.0.0.1 only, is stored nowhere and never written to the log.
use crate::win32::H;
use kit::json::Json;
use std::path::{Path, PathBuf};

#[derive(Debug, PartialEq)]
pub struct Connection { pub enabled: bool, pub port: u16, pub password: String }

#[repr(C)] struct Entry { size: u32, usage: u32, pid: u32, heap: usize, module: u32, threads: u32, parent: u32, priority: i32, flags: u32, exe: [u16; 260] }
#[link(name = "kernel32")]
extern "system" {
    fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> H;
    fn Process32FirstW(snapshot: H, e: *mut Entry) -> i32;
    fn Process32NextW(snapshot: H, e: *mut Entry) -> i32;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> H;
    fn CloseHandle(h: H) -> i32;
    fn QueryFullProcessImageNameW(h: H, flags: u32, name: *mut u16, n: *mut u32) -> i32;
}
fn text(b: &[u16]) -> String { String::from_utf16_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())]) }

/// Full paths of all running OBS programs (empty where Windows does not tell the path).
pub fn running() -> Vec<String> {
    const NAMES: [&str; 3] = ["obs64.exe", "obs32.exe", "obs.exe"];
    let mut found = Vec::new();
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(2, 0);
        if snapshot == usize::MAX { return Vec::new(); }
        let mut e: Entry = core::mem::zeroed();
        e.size = size_of::<Entry>() as u32;
        let mut more = Process32FirstW(snapshot, &mut e) != 0;
        while more {
            let name = text(&e.exe);
            if let Some(i) = NAMES.iter().position(|n| name.eq_ignore_ascii_case(n)) {
                let h = OpenProcess(0x1000, 0, e.pid); // PROCESS_QUERY_LIMITED_INFORMATION: OBS is a 64 bit program, the game is not
                let (mut b, mut n) = ([0u16; 1024], 1024);
                let known = h != 0 && QueryFullProcessImageNameW(h, 0, b.as_mut_ptr(), &mut n) != 0;
                if h != 0 { CloseHandle(h); }
                found.push((i, if known { text(&b) } else { String::new() }));
            }
            more = Process32NextW(snapshot, &mut e) != 0;
        }
        CloseHandle(snapshot);
    }
    found.sort_by_key(|f| f.0);
    found.into_iter().map(|f| f.1).collect()
}

/// The settings folders that belong to an OBS on this computer: portable copies that are running, then the installed one.
fn folders(running: &[String], app_data: &str) -> Vec<PathBuf> {
    // <OBS>\bin\64bit\obs64.exe, portable settings lie in <OBS>\config\obs-studio
    let portable = running.iter().filter_map(|exe| Path::new(exe).ancestors().nth(3)).filter(|r| !r.as_os_str().is_empty()).map(|r| r.join("config").join("obs-studio"));
    portable.chain([Path::new(app_data).join("obs-studio")]).collect()
}
pub fn read(running: &[String]) -> Vec<Connection> { folders(running, &std::env::var("APPDATA").unwrap_or_default()).iter().filter_map(|f| in_folder(f)).collect() }
/// None: no such file, locked, or written halfway. The next try reads it again.
fn in_folder(folder: &Path) -> Option<Connection> {
    let text = |p: &Path| std::fs::read(p).ok().map(|b| String::from_utf8_lossy(&b).trim_start_matches('\u{feff}').to_string());
    let json = folder.join("plugin_config").join("obs-websocket").join("config.json");
    if json.exists() { from_json(&text(&json)?) } else { from_ini(&text(&folder.join("global.ini"))?) }
}
const PORT: u16 = 4455;
fn from_json(text: &str) -> Option<Connection> {
    let j = Json::parse(text).ok()?;
    let auth = j["auth_required"].is_null() || j["auth_required"].bool();
    let port = if j["server_port"].is_null() { PORT } else { j["server_port"].int().try_into().ok()? };
    Some(Connection { enabled: j["server_enabled"].bool(), port, password: if auth { j["server_password"].str().into() } else { String::new() } })
}
/// OBS 28 to 30: section [OBSWebSocket] in global.ini
fn from_ini(text: &str) -> Option<Connection> {
    let (mut inside, mut any, mut auth) = (false, false, true);
    let mut c = Connection { enabled: false, port: PORT, password: String::new() };
    for line in text.split('\n').map(str::trim) {
        if line.starts_with('[') { inside = line == "[OBSWebSocket]"; continue; }
        let Some((key, value)) = line.split_once('=').filter(|(k, _)| inside && !k.is_empty()) else { continue };
        any = true;
        match key {
            "ServerEnabled" => c.enabled = value == "true",
            "ServerPort" => if let Ok(p) = value.trim().parse() { c.port = p; },
            "AuthRequired" => auth = value == "true",
            "ServerPassword" => c.password = value.into(),
            _ => {}
        }
    }
    if !auth { c.password.clear(); }
    any.then_some(c)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn c(enabled: bool, port: u16, password: &str) -> Option<Connection> { Some(Connection { enabled, port, password: password.into() }) }
    #[test]
    fn the_files_of_obs() {
        assert_eq!(from_json(r#"{"alerts_enabled":false,"auth_required":true,"server_enabled":true,"server_password":"geheim","server_port":4460}"#), c(true, 4460, "geheim"));
        assert_eq!(from_json(r#"{"auth_required":false,"server_enabled":true,"server_password":"geheim"}"#), c(true, 4455, ""));
        assert_eq!(from_json("{}"), c(false, 4455, ""));
        assert_eq!(from_json("{\"server_en"), None);
        assert_eq!(from_ini("[General]\r\nServerPort=1\r\n[OBSWebSocket]\r\nServerEnabled=true\r\nServerPort=4457\r\nServerPassword=a=b\r\n[Other]\r\nServerEnabled=false\r\n"), c(true, 4457, "a=b"));
        assert_eq!(from_ini("[OBSWebSocket]\nServerEnabled=true\nAuthRequired=false\nServerPassword=x"), c(true, 4455, ""));
        assert_eq!(from_ini("[General]\nServerEnabled=true"), None);
    }
    #[test]
    fn portable_copies_come_first() {
        let list = folders(&[r"D:\OBS\bin\64bit\obs64.exe".into(), String::new()], r"D:\daten");
        assert_eq!(list, [PathBuf::from(r"D:\OBS\config\obs-studio"), PathBuf::from(r"D:\daten\obs-studio")]);
        // The new file wins over the old one, in a folder of its own
        let folder = std::env::temp_dir().join(format!("smokescreen-obs-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("plugin_config/obs-websocket")).unwrap();
        std::fs::write(folder.join("global.ini"), "\u{feff}[OBSWebSocket]\nServerEnabled=true\nServerPort=4457").unwrap();
        assert_eq!(in_folder(&folder), c(true, 4457, ""));
        std::fs::write(folder.join("plugin_config/obs-websocket/config.json"), r#"{"server_enabled":true,"server_port":4460}"#).unwrap();
        assert_eq!(in_folder(&folder), c(true, 4460, ""));
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(in_folder(&folder), None);
    }
}
