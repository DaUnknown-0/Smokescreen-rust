//! Against an OBS of our own on a free port: the real one of this computer is never touched. The cases are the ones the C# mod was tested
//! with against a real OBS.
use super::*;
use std::io::{Read, Write};
use std::net::TcpListener;

const W: (f64, f64) = (1920.0, 1080.0);
fn target() -> Target { Target { title: "Smokescreen Stream".into(), class: "SmokescreenStreamWindow".into(), exe: "Among Us.exe".into(), game: (1920, 1080), screen: (1920, 1080), window_open: || true } }
const REAL: &str = "Among Us:UnityWndClass:Among Us.exe";
const OURS: &str = "Smokescreen Stream:SmokescreenStreamWindow:Among Us.exe";

#[derive(Default)]
struct Fake { inputs: Vec<(String, String, Json)>, scenes: Vec<(String, Vec<Json>)>, scene: String, next: i64, refuse: Vec<String> }
fn transform_of(x: f64, y: f64, scale: f64, source: (f64, f64)) -> Json {
    obj! { "positionX" => x, "positionY" => y, "scaleX" => scale, "scaleY" => scale, "alignment" => 5, "rotation" => 0, "boundsType" => "OBS_BOUNDS_NONE", "boundsWidth" => 0, "boundsHeight" => 0,
        "sourceWidth" => source.0, "sourceHeight" => source.1, "width" => source.0 * scale, "height" => source.1 * scale, "cropLeft" => 0, "cropRight" => 0, "cropTop" => 0, "cropBottom" => 0 }
}
impl Fake {
    fn new(scene: &str) -> Fake { Fake { scene: scene.into(), scenes: vec![(scene.into(), vec![])], next: 1, ..Fake::default() } }
    fn input(mut self, name: &str, kind: &str, settings: Json) -> Fake { self.inputs.push((name.into(), kind.into(), settings)); self }
    fn scene(mut self, name: &str) -> Fake { self.scenes.push((name.into(), vec![])); self }
    fn put(mut self, scene: &str, source: &str, enabled: bool, t: Json) -> Fake { self.insert(scene, source, enabled, t); self }
    fn insert(&mut self, scene: &str, source: &str, enabled: bool, t: Json) -> i64 {
        let id = self.next;
        self.next += 1;
        let kind = self.inputs.iter().find(|i| i.0 == source).map(|i| i.1.clone());
        let group = kind.is_none() && self.scenes.iter().any(|s| s.0 == source);
        self.items(scene).push(obj! { "sourceName" => source, "inputKind" => kind, "sceneItemId" => id, "sceneItemEnabled" => enabled, "isGroup" => group, "sceneItemTransform" => t });
        id
    }
    fn items(&mut self, scene: &str) -> &mut Vec<Json> { &mut self.scenes.iter_mut().find(|s| s.0 == scene).unwrap().1 }
    fn item(&mut self, d: &Json) -> &mut Json { let id = d["sceneItemId"].int(); self.items(d["sceneName"].str()).iter_mut().find(|i| i["sceneItemId"].int() == id).unwrap() }
    fn answer(&mut self, kind: &str, d: &Json) -> Option<Json> {
        let scene = d["sceneName"].str();
        Some(match kind {
            "GetInputKindList" => obj! { "inputKinds" => ["window_capture", "game_capture", "monitor_capture"].map(Json::from).to_vec() },
            "GetCurrentProgramScene" => obj! { "currentProgramSceneName" => &*self.scene },
            "GetInputList" => obj! { "inputs" => self.inputs.iter().map(|i| obj! { "inputName" => &*i.0, "unversionedInputKind" => &*i.1 }).collect::<Vec<_>>() },
            "GetInputSettings" => obj! { "inputSettings" => self.inputs.iter().find(|i| i.0 == d["inputName"].str())?.2.clone() },
            "SetInputSettings" => { let s = &mut self.inputs.iter_mut().find(|i| i.0 == d["inputName"].str())?.2; for (k, v) in d["inputSettings"].map() { s.set(k, v.clone()); } obj! {} }
            "GetVideoSettings" => obj! { "baseWidth" => W.0, "baseHeight" => W.1 },
            "GetSceneList" => obj! { "scenes" => self.scenes.iter().map(|s| obj! { "sceneName" => &*s.0 }).collect::<Vec<_>>() },
            "GetSceneItemList" | "GetGroupSceneItemList" => obj! { "sceneItems" => self.items(scene).iter().enumerate().map(|(n, i)| { let mut i = i.clone(); i.set("sceneItemIndex", n as i32); i }).collect::<Vec<_>>() },
            "CreateSceneItem" => { if self.refuse.iter().any(|r| r == d["sourceName"].str()) { return None; } obj! { "sceneItemId" => self.insert(scene, d["sourceName"].str(), true, transform_of(0.0, 0.0, 1.0, (0.0, 0.0))) } }
            "CreateInput" => {
                self.inputs.push((d["inputName"].str().into(), d["inputKind"].str().into(), d["inputSettings"].clone()));
                obj! { "sceneItemId" => self.insert(scene, d["inputName"].str(), true, transform_of(0.0, 0.0, 1.0, (0.0, 0.0))) }
            }
            "SetSceneItemTransform" => { let mut t = d["sceneItemTransform"].clone(); t.set("sourceWidth", 1920); t.set("sourceHeight", 1080); self.item(d).set("sceneItemTransform", t); obj! {} }
            "GetSceneItemTransform" => obj! { "sceneItemTransform" => self.item(d)["sceneItemTransform"].clone() },
            "SetSceneItemEnabled" => { let on = d["sceneItemEnabled"].bool(); self.item(d).set("sceneItemEnabled", on); obj! {} }
            "SetSceneItemIndex" => { let id = d["sceneItemId"].int(); let l = self.items(scene); let at = l.iter().position(|i| i["sceneItemId"].int() == id)?; let i = l.remove(at); let to = (d["sceneItemIndex"].int() as usize).min(l.len()); l.insert(to, i); obj! {} }
            other => panic!("{other}"),
        })
    }
    fn order(&mut self, scene: &str) -> Vec<(String, bool)> { self.items(scene).iter().map(|i| (i["sourceName"].str().into(), i["sceneItemEnabled"].bool())).collect() }
}

/// One connection: greeting, password, requests until the client goes.
fn serve(l: TcpListener, password: &'static str, mut obs: Fake) -> std::thread::JoinHandle<Fake> {
    std::thread::spawn(move || {
        let (mut s, _) = l.accept().unwrap();
        let mut head = Vec::new();
        let mut one = [0];
        while !head.ends_with(b"\r\n\r\n") { s.read_exact(&mut one).unwrap(); head.push(one[0]); }
        let head = String::from_utf8(head).unwrap();
        assert!(head.starts_with("GET / HTTP/1.1") && head.contains("Sec-WebSocket-Protocol: obswebsocket.json"));
        s.write_all(b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\n\r\n").unwrap();
        // Every message in two parts, with a ping in between
        fn send(s: &mut std::net::TcpStream, op: i32, d: Json) {
            let t = obj! { "op" => op, "d" => d }.write(false);
            let (a, b) = t.as_bytes().split_at(t.len() / 2);
            for (first, part) in [(1u8, a), (0x89, b"hi"), (0x80, b)] {
                let mut f = vec![first];
                if part.len() < 126 { f.push(part.len() as u8); } else { f.push(126); f.extend((part.len() as u16).to_be_bytes()); }
                f.extend(part);
                s.write_all(&f).unwrap();
            }
        }
        /// None: the client said goodbye
        fn receive(s: &mut std::net::TcpStream) -> Option<Json> {
            loop {
                let mut h = [0; 2];
                s.read_exact(&mut h).ok()?;
                assert!(h[1] & 0x80 != 0, "a client masks");
                let mut n = (h[1] & 127) as usize;
                if n == 126 { let mut b = [0; 2]; s.read_exact(&mut b).unwrap(); n = u16::from_be_bytes(b) as usize; }
                let mut mask = [0; 4];
                s.read_exact(&mut mask).unwrap();
                let mut b = vec![0; n];
                s.read_exact(&mut b).unwrap();
                for (i, x) in b.iter_mut().enumerate() { *x ^= mask[i & 3]; }
                match h[0] & 15 { 8 => return None, 10 => assert_eq!(b, b"hi"), _ => return Some(Json::parse(&String::from_utf8(b).unwrap()).unwrap()) }
            }
        }
        send(&mut s, 0, if password.is_empty() { obj! { "rpcVersion" => 1 } } else { obj! { "authentication" => obj! { "salt" => "s", "challenge" => "c" } } });
        let identify = receive(&mut s).unwrap();
        let right = if password.is_empty() { String::new() } else { crate::obs_client::base64(&kit::sha256(format!("{}c", crate::obs_client::base64(&kit::sha256(format!("{password}s").as_bytes()))).as_bytes())) };
        if identify["d"]["authentication"].str() != right { s.write_all(&[0x88, 2, 0x0F, 0xA9]).unwrap(); let _ = s.read(&mut one); return obs; }
        send(&mut s, 2, obj! { "negotiatedRpcVersion" => 1 });
        while let Some(m) = receive(&mut s) {
            let d = &m["d"];
            let r = obs.answer(d["requestType"].str(), &d["requestData"]);
            let status = if r.is_some() { obj! { "result" => true, "code" => 100 } } else { obj! { "result" => false, "code" => 600, "comment" => "No source was found." } };
            send(&mut s, 5, obj! { "eventType" => "between" });
            send(&mut s, 7, obj! { "requestId" => d["requestId"].str(), "requestStatus" => status, "responseData" => r });
        }
        obs
    })
}
fn click(obs: Fake, target: Target, fill: bool) -> (Result<Report, Error>, Fake) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let server = serve(l, "geheim", obs);
    let stop = AtomicBool::new(false);
    let r = Client::connect(port, "geheim", &stop).and_then(|mut c| { c.never_stop(); add(&mut c, &target, fill) });
    (r, server.join().unwrap())
}
fn bounds(t: &Json) -> (f64, f64, f64, f64) { (t["positionX"].num(), t["positionY"].num(), t["boundsWidth"].num(), t["boundsHeight"].num()) }

#[test]
fn empty_scene_then_again() {
    let (r, obs) = click(Fake::new("Main"), target(), false);
    let r = r.unwrap();
    assert_eq!((r.state, &*r.head, r.can_fill), (State::Done, "Done: \"Smokescreen Stream\" is in the OBS scene \"Main\".", false));
    assert_eq!(r.lines, ["Outside of rounds the stream stays grey until you close this menu."]);
    assert_eq!(obs.inputs[0].2, obj! { "window" => OURS, "priority" => 1, "method" => 0, "client_area" => true, "cursor" => false });
    // Again: no second one
    let (r, mut obs) = click(obs, target(), false);
    assert_eq!(r.unwrap().state, State::Done);
    assert_eq!(obs.order("Main"), [("Smokescreen Stream".into(), true)]);
    assert_eq!(bounds(&obs.items("Main")[0]["sceneItemTransform"]), (0.0, 0.0, 1920.0, 1080.0));
}
#[test]
fn takes_the_place_of_the_real_game() {
    let obs = Fake::new("Stream").scene("Alt")
        .input("Hintergrund", "image_source", obj! {}).input("Among Us", "game_capture", obj! { "capture_mode" => "window", "window" => REAL, "capture_audio" => true }).input("Kamera", "dshow_input", obj! {})
        .put("Stream", "Hintergrund", true, transform_of(0.0, 0.0, 1.0, W)).put("Stream", "Among Us", true, transform_of(100.0, 50.0, 0.5, W)).put("Stream", "Kamera", true, transform_of(0.0, 0.0, 0.2, W))
        .put("Alt", "Among Us", true, transform_of(0.0, 0.0, 1.0, W));
    let (r, mut obs) = click(obs, target(), false);
    let r = r.unwrap();
    assert_eq!(r.lines, ["It does not fill the scene. The button below changes that.", "Hidden there, because it shows the real game: \"Among Us\".",
        "CAREFUL: other scenes still show the real game: \"Alt\". Open each one in OBS and click here again.", "Outside of rounds the stream stays grey until you close this menu."]);
    assert!(r.can_fill);
    assert_eq!(obs.order("Stream"), [("Hintergrund".into(), true), ("Among Us".into(), false), ("Smokescreen Stream".into(), true), ("Kamera".into(), true)]);
    assert_eq!(bounds(&obs.items("Stream")[2]["sceneItemTransform"]), (100.0, 50.0, 960.0, 540.0));
    assert!(obs.inputs.last().unwrap().2["capture_audio"].bool());
    // The second button
    let (r, mut obs) = click(obs, target(), true);
    assert!(!r.unwrap().can_fill);
    assert_eq!(bounds(&obs.items("Stream")[2]["sceneItemTransform"]), (0.0, 0.0, 1920.0, 1080.0));
}
#[test]
fn groups_screens_and_captures_of_everything() {
    let obs = Fake::new("Voll").scene("Gruppe").input("Spielaufnahme", "game_capture", obj! { "capture_mode" => "any_fullscreen" }).input("Monitor", "monitor_capture", obj! {})
        .put("Gruppe", "Spielaufnahme", true, transform_of(0.0, 0.0, 1.0, W)).put("Voll", "Monitor", true, transform_of(0.0, 0.0, 1.0, W)).put("Voll", "Gruppe", true, transform_of(0.0, 0.0, 1.0, W));
    let (r, mut obs) = click(obs, Target { window_open: || false, ..target() }, false);
    assert_eq!(r.unwrap().lines, ["Hidden there, because it shows the real game: \"Spielaufnahme\".", "CAREFUL: \"Monitor\" shows your whole screen. Hide it while you play.", "The picture appears once the stream window is on (Activation below)."]);
    assert_eq!(obs.order("Gruppe"), [("Spielaufnahme".into(), false)]);
    // Above the picture that fills the canvas
    assert_eq!(obs.order("Voll")[2].0, "Smokescreen Stream");
}
#[test]
fn repairs_a_source_made_by_hand_and_passes_over_deleted_ones() {
    let by_hand = || Fake::new("Hand").input("Von Hand", "window_capture", obj! { "window" => OURS, "priority" => 2 });
    let (r, obs) = click(by_hand().put("Hand", "Von Hand", false, transform_of(0.0, 0.0, 0.5, W)), target(), false);
    let r = r.unwrap();
    assert!(r.can_fill && r.head.contains("\"Von Hand\""));
    assert_eq!(obs.inputs[0].2["priority"].int(), 1);
    assert!(obs.scenes[0].1[0]["sceneItemEnabled"].bool());
    // The source is there, but in no scene; and OBS may refuse it
    let (_, mut obs) = click(by_hand(), target(), false);
    assert_eq!(obs.order("Hand"), [("Von Hand".into(), true)]);
    let mut refused = by_hand().input("Smokescreen Stream", "image_source", obj! {});
    refused.refuse.push("Von Hand".into());
    let (_, mut obs) = click(refused, target(), false);
    assert_eq!(obs.order("Hand"), [("Smokescreen Stream 2".into(), true)]);
}
#[test]
fn the_size_of_an_old_source() {
    let at = |t: Json, game| bounds(&place(Some(&t), &Target { game, ..target() }, W));
    // Clicked while the game still had its small window, and the other way round
    assert_eq!(at(transform_of(0.0, 0.0, 1.5, (1280.0, 720.0)), (800, 450)), (0.0, 0.0, 1920.0, 1080.0));
    assert_eq!(at(transform_of(0.0, 0.0, 0.75, (1280.0, 720.0)), (2560, 1440)), (0.0, 0.0, 1920.0, 1080.0));
    assert_eq!(at(transform_of(0.0, 0.0, 0.75, (800.0, 450.0)), (2560, 1440)), (0.0, 0.0, 1920.0, 1080.0));
    // A small place stays small
    assert_eq!(at(transform_of(5.0, 6.0, 0.5, (1280.0, 720.0)), (1280, 720)), (5.0, 6.0, 640.0, 360.0));
    // OBS knows no size: in the corner the whole canvas, elsewhere the size of the game
    assert_eq!(at(transform_of(0.0, 0.0, 0.5, (0.0, 0.0)), (1280, 720)), (0.0, 0.0, 1920.0, 1080.0));
    assert_eq!(at(transform_of(9.0, 0.0, 0.5, (0.0, 0.0)), (1280, 720)), (9.0, 0.0, 640.0, 360.0));
    // A box stays the box it is
    let mut t = transform_of(10.0, 0.0, 1.0, W);
    for (k, v) in [("boundsType", Json::from("OBS_BOUNDS_STRETCH")), ("boundsWidth", 1500.into()), ("boundsHeight", 900.into()), ("boundsAlignment", 3.into()), ("cropLeft", 7.into())] { t.set(k, v); }
    let p = place(Some(&t), &target(), W);
    assert_eq!((bounds(&p), p["boundsType"].str(), p["boundsAlignment"].int(), p["cropLeft"].int()), ((10.0, 0.0, 1500.0, 900.0), "OBS_BOUNDS_STRETCH", 3, 7));
}
#[test]
fn small_things() {
    assert_eq!(Target { title: "a:b#c".into(), ..target() }.window(), "a#3Ab#22c:SmokescreenStreamWindow:Among Us.exe");
    assert_eq!(quote(&["a", "b", "a"]), "\"a\", \"b\"");
    assert!(fills(&Json::Null, W) && !fills(&transform_of(0.0, 0.0, 0.98, W), W) && fills(&transform_of(0.0, 0.0, 0.995, W), W));
    let browser = Item { kind: "browser_source".into(), index: 4, enabled: true, transform: transform_of(0.0, 0.0, 1.0, W), ..Item::default() };
    assert_eq!(above_background([browser].iter(), W), 0);
}
#[test]
fn a_wrong_password_and_a_click_on_stop() {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let server = serve(l, "geheim", Fake::new("Main"));
    let stop = AtomicBool::new(false);
    assert_eq!(Client::connect(port, "falsch", &stop).map(|_| ()), Err(Error::Auth));
    server.join().unwrap();
    // A server that says nothing: the click on "Stop waiting for OBS" ends it at once
    let silent = TcpListener::bind("127.0.0.1:0").unwrap();
    stop.store(true, SeqCst);
    assert_eq!(Client::connect(silent.local_addr().unwrap().port(), "", &stop).map(|_| ()), Err(Error::Cancelled));
}
