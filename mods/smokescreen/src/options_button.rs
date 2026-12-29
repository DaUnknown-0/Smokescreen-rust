//! "Smokescreen..." in the options of the game (main menu, lobby, Esc menu), a copy of the switch for the Streamer Mode. It closes the
//! options and opens the settings menu. Placed when the options have finished opening (steady scale), directly below the row of tabs.
use crate::menu;
use game::*;
use il2::prelude::*;

const NORMAL: Color = Color::rgb(0.62, 0.66, 0.72);
const HOVER: Color = Color::rgb(0.45, 0.48, 0.53);
const NAME: &str = "SmokescreenMenuButton";

struct Pending { menu: Gc<OptionsMenuBehaviour>, button: Gc<GameObject>, background: Gc<SpriteRenderer>, anchor: Gc<Transform>, scale: f32 }
static PENDING: MainCell<RefCell<Vec<Pending>>> = MainCell::new(RefCell::new(Vec::new()));

pub fn layout() {
    let mut list = PENDING.borrow_mut();
    list.retain_mut(|p| {
        if !p.button.alive() || !p.menu.alive() || !p.anchor.alive() { return false; }
        if !p.menu.gameObject().activeInHierarchy() { return true; }
        let scale = p.menu.transform().lossyScale().y;
        let steady = scale > 0.001 && (scale - p.scale).abs() < scale * 0.001;
        p.scale = scale;
        if steady { if let Err(e) = guard(|| place(p)) { warning!("Options button: {e}"); } }
        !steady
    });
}
fn place(p: &Pending) {
    let (go, background, anchor) = (*p.button, *p.background, *p.anchor);
    let size = background.size();
    let height = size.y * 0.7;
    background.set_size(Vector2 { x: size.x, y: height });
    if let Some(c) = go.get::<BoxCollider2D>().live() { let s = c.size(); c.set_size(Vector2 { x: s.x, y: s.y * 0.7 }); }
    let tabs = p.menu.Tabs();
    let bottom = tabs.iter().map(|t| t.cast::<Component>()).filter(|t| t.alive() && t.gameObject().activeInHierarchy())
        .flat_map(|t| t.all_in_children::<SpriteRenderer>(false).iter().collect::<Vec<_>>()).filter(|r| r.enabled() && r.gameObject().activeInHierarchy()).map(|r| { let b = r.bounds(); b.center.y - b.extents.y }).fold(f32::MAX, f32::min);
    let mut at = anchor.localPosition();
    if bottom == f32::MAX { at.y += 3.3; } else {
        let world = anchor.position();
        at.y = go.transform().parent().InverseTransformPoint(Vector3 { x: world.x, y: bottom, z: world.z }).y - height * go.transform().localScale().y * 0.75;
    }
    go.transform().set_localPosition(at);
    go.SetActive(true);
}

patch! { START = OptionsMenuBehaviour::M_Start, (this: OptionsMenuBehaviour); postfix { if let Err(e) = guard(|| add(this)) { warning!("Options button: {e}"); } } }
fn add(this: OptionsMenuBehaviour) {
    let Some(anchor) = this.StreamerModeButton().live() else { return };
    let row = anchor.transform().parent();
    if row.Find(NAME).alive() { return; }
    let copy = instantiate(anchor, row);
    let go = copy.gameObject();
    go.set_name(NAME);
    for t in go.all_in_children::<TextTranslatorTMP>(true).iter() { UObject::Destroy(t); }
    let (text, background) = (copy.Text(), copy.Background());
    if let Some(r) = copy.Rollover().live() { UObject::Destroy(r); }
    UObject::Destroy(copy);
    text.set_text("Smokescreen...");
    background.set_color(NORMAL);
    text.set_color(Color::WHITE);
    PENDING.borrow_mut().push(Pending { menu: this.into(), button: go.into(), background: background.into(), anchor: anchor.transform().into(), scale: -1.0 });
    let press = go.get::<PassiveButton>();
    let click = Button_ButtonClickedEvent::new();
    let options = Gc::new(this);
    UnityEvent(click.0).AddListener(unity_action(move || { options.Close(); menu::show(); }));
    press.set_OnClick(click);
    let paint = |c: Color| { let (e, b) = (UnityEvent::new(), Gc::new(background)); e.AddListener(unity_action(move || if b.alive() { b.set_color(c) })); e };
    press.set_OnMouseOver(paint(HOVER));
    press.set_OnMouseOut(paint(NORMAL));
    go.SetActive(false);
}
