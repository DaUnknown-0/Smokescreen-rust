//! Sight. Impostors (and roles with their sight, the Lighter, the Lawyer) see farther than a Crewmate, most of all with the lights out.
//! Public is the smaller of the real radius and the one of the crew: more darkness is always safe.
//! Cone of a torch: in the wolf night (Unknown's Collection) every Crewmate carries one with its own radius, the wolf and the Impostors
//! do not. Otherwise only the Lighter has a cone. Public is always what a Crewmate has.
//!
//! How the game draws it: LightSource.lightChild (layer Shadow) has a material with _LightRadius; the ShadowCamera draws light and walls
//! into ShadowTexture; the ShadowQuad in front of the main camera lays that over the world. In public the ShadowCamera draws once more
//! into an own texture, which the quad gets for the pass. The real ShadowTexture is never written.
use crate::foreign::Ask;
use crate::pass;
use crate::raw::{self, ms, Prop, MAIN_TEX};
use crate::self_check;
use crate::tor_now::Tor;
use game::*;
use il2::prelude::*;
use il2::thunk;

static RADIUS: Prop = Prop::new("_LightRadius");
static CONE_SIZE: Prop = Prop::new("_FlashlightSize");
const NIGHT_CONE: f32 = 0.3; // Werewolf.ConeWidth
/// A rule has hidden another light of the local player: the shadow has to be drawn anew at the same radius too.
pub static FORCE_SHADOW: MainCell<Cell<bool>> = MainCell::new(Cell::new(false));
static CREW: MainCell<Cell<f32>> = MainCell::new(Cell::new(0.0));
pub fn crew_radius() -> f32 { CREW.get() }

struct Shadow { cutaway: Material, radius: f32, cone: bool, cone_size: f32 }
#[derive(Default)]
struct State { collab: Gc<ShadowCollab>, next_look: i64, own: Gc<RenderTexture>, size: (i32, i32) }
static PENDING: MainCell<RefCell<Option<Shadow>>> = MainCell::new(RefCell::new(None));
static S: MainCell<RefCell<Option<State>>> = MainCell::new(RefCell::new(None));
fn state<R>(f: impl FnOnce(&mut State) -> R) -> R { f(S.borrow_mut().get_or_insert_with(State::default)) }
pub fn reset() { PENDING.replace(None); state(|s| s.collab = Gc::default()); }

/// Wolf night: every Crewmate walks with a torch.
fn wolf_night() -> bool {
    static ACTIVE: Ask = Ask::new("UnknownsCollection.Werewolf", "WolfDarkActive");
    static TORCH: MainCell<Cell<Option<bool>>> = MainCell::new(Cell::new(None));
    let torch = TORCH.get().unwrap_or_else(|| {
        let there = ACTIVE.known() || crate::foreign::has_type("UnknownsCollection.Werewolf");
        let t = there && (common::collection::here() || thunk!("call|UnknownsSmokescreen.Foreign|FindTorch" => bool));
        if there { self_check::note("UC Werewolf.WolfDarkActive()", ACTIVE.known()); self_check::note("UC Werewolf.TorchRadius()", t); }
        TORCH.set(Some(t));
        t
    });
    if !ACTIVE.known() || !ACTIVE.yes() { return false; }
    if !torch { self_check::gap("UC Werewolf.TorchRadius()"); }
    true
}
fn crew_radius_now(ship: ShipStatus, tor: &Tor) -> f32 {
    if !tor.trickster.alive() || tor.lights_out_timer <= 0.0 { return tor::ShipStatusPatch::GetNeutralLightRadius(ship, false); }
    let (min, max) = (ship.MinLightRadius(), ship.MaxLightRadius());
    (min + (max - min) * (1.0 - lights_out(tor.lights_out_duration, tor.lights_out_timer))) * GameOptionsManager::Instance().currentNormalGameOptions().CrewLightMod()
}
/// How far the Trickster's darkness is in: half a second in, half a second out.
fn lights_out(duration: f32, timer: f32) -> f32 {
    if duration - timer < 0.5 { ((duration - timer) * 2.0).clamp(0.0, 1.0) } else if timer < 0.5 { (timer * 2.0).clamp(0.0, 1.0) } else { 1.0 }
}

pub fn collect(me: PlayerControl, tor: &Tor) {
    PENDING.replace(None);
    let Some(ship) = ShipStatus::Instance().live() else { return };
    if tor.i_am_dead { return; }
    let Some(light) = me.lightSource().live() else { return };
    let real = light.viewDistance();
    let night = wolf_night();
    let crew = guard(|| if night { if common::collection::here() { common::collection::torch(ship) } else { thunk!("call|UnknownsSmokescreen.Foreign|Torch" => f32, ship => ShipStatus) } } else { crew_radius_now(ship, tor) }).ok().filter(|r| r.is_finite()).unwrap_or(real);
    CREW.set(crew);
    let cone = light.useFlashlight();
    let public_cone = night || cone && GameOptionsManager::Instance().currentGameOptions().GameMode() == GameModes::HideNSeek;
    let other_cone = cone != public_cone || night && (light.flashlightSize() - NIGHT_CONE).abs() > 0.01;
    if crew < real - 0.01 || FORCE_SHADOW.get() || other_cone { prepare(light, crew.min(real), public_cone, if night { NIGHT_CONE } else { light.flashlightSize() }); }
}
fn prepare(light: LightSource, radius: f32, cone: bool, width: f32) {
    let shown = light.lightChild().live().and_then(|c| c.get::<Renderer>().live()).and_then(|r| r.sharedMaterial().live());
    let cutaway = shown.unwrap_or_else(|| light.lightCutawayMaterial());
    if !cutaway.alive() || !raw::has(cutaway, RADIUS.id()) { panic!("Lichtmaterial ohne _LightRadius"); }
    if !state(|s| s.collab.alive()) {
        // Searched at most once a second; without it the picture is invalid
        if !state(|s| { let go = ms() >= s.next_look; if go { s.next_look = ms() + 1000; } go }) { panic!("kein Schattenaufbau"); }
        let c = UObject::find::<ShadowCollab>(false);
        if !c.alive() { panic!("kein Schattenaufbau"); }
        state(|s| s.collab = c.into());
    }
    PENDING.replace(Some(Shadow { cutaway, radius, cone, cone_size: cone_size(width, radius) }));
}
/// As LightSource.Update converts the width; the direction (_FlashlightAngle) it always writes.
fn cone_size(width: f32, radius: f32) -> f32 { (width * 2.0 * (radius + 0.249)).clamp(0.0, radius + 0.249) }

fn cone_keyword() -> &'static str {
    static NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    NAME.get_or_init(|| LightSource::FLASHLIGHT_KEYWORD().to_string())
}

/// After all rules, before the stack of cameras.
pub fn render() {
    let Some(p) = PENDING.take() else { return };
    let collab = state(|s| *s.collab);
    let (Some(cam), Some(quad)) = (collab.ShadowCamera().live(), collab.ShadowQuad().live()) else { panic!("Schattenkamera fehlt") };
    let Some(real) = cam.targetTexture().live() else { panic!("ShadowTexture fehlt") };
    let size = (real.width(), real.height());
    if !state(|s| s.own.alive() && s.size == size) {
        let old = state(|s| *s.own);
        if old.alive() { old.Release(); UObject::Destroy(old); }
        let t = RenderTexture::new_RenderTextureDescriptor(real.descriptor());
        t.set_name("SmokescreenPublicShadow");
        t.set_hideFlags(HideFlags::HideAndDontSave);
        t.set_filterMode(real.filterMode());
        t.set_wrapMode(real.wrapMode());
        t.Create();
        state(|s| { s.own = t.into(); s.size = size; });
    }
    let own = state(|s| *s.own);
    pass::float(p.cutaway, RADIUS.id(), p.radius);
    pass::keyword(p.cutaway, cone_keyword(), p.cone);
    if p.cone { pass::float(p.cutaway, CONE_SIZE.id(), p.cone_size); }
    cam.set_targetTexture(own);
    let drawn = guard(|| cam.Render());
    cam.set_targetTexture(real);
    if let Err(e) = drawn { panic!("{e}"); }
    let m = quad.sharedMaterial();
    if !m.alive() { panic!("ShadowQuad ohne Material"); }
    pass::texture(m, MAIN_TEX.id(), own);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn darkness_of_the_trickster() {
        for (timer, want) in [(10.0, 0.0), (9.75, 0.5), (9.0, 1.0), (5.0, 1.0), (0.25, 0.5)] { assert_eq!(lights_out(10.0, timer), want, "{timer}"); }
    }
    #[test]
    fn width_of_the_cone() { assert!((cone_size(0.3, 1.751) - 1.2).abs() < 1e-5); assert_eq!(cone_size(2.0, 0.751), 1.0); }
}
