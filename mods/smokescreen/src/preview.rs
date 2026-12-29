//! The small picture in the menu: what stands in the stream window right now. Copied from exactly the texture the output got in this frame,
//! at most ten times per second and only while the menu is open.
use crate::menu;
use crate::raw::ms;
use game::*;
use il2::prelude::*;

const WIDTH: i32 = 640; // twice as wide as in the menu, that smoothes
static SMALL: MainCell<Held<RenderTexture>> = MainCell::new(Held::new(RenderTexture::NULL));
static NEXT: MainCell<Cell<i64>> = MainCell::new(Cell::new(0));

/// Height divided by width
pub fn ratio() -> f32 { (Screen::height() as f32 / Screen::width().max(1) as f32).clamp(0.3, 0.8) }
/// The picture, once there is one
pub fn picture() -> Option<RenderTexture> { SMALL.get().live() }

pub fn take(rt: RenderTexture) {
    let now = ms();
    if !menu::is_open() || now < NEXT.get() { return; }
    NEXT.set(now + 100);
    let h = ((WIDTH as f32 * ratio()) as i32).max(16);
    let mut small = SMALL.get();
    if !small.alive() || small.height() != h || !small.IsCreated() {
        release();
        NEXT.set(now + 100);
        // Without alpha: it would be mixed with what lies below
        small = RenderTexture::new_Int32_Int32_Int32_RenderTextureFormat(WIDTH, h, 0, RenderTextureFormat::RGB111110Float);
        small.set_name("SmokescreenPreview");
        small.set_hideFlags(HideFlags::HideAndDontSave);
        small.Create();
        SMALL.set(small);
    }
    let before = RenderTexture::active();
    Graphics::Blit(rt, small);
    RenderTexture::set_active(before);
}
pub fn release() {
    let t = SMALL.replace(RenderTexture::NULL);
    if t.alive() { t.Release(); UObject::Destroy(t); }
    NEXT.set(0);
}
