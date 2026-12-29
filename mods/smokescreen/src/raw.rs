//! Engine calls of the public pass: plain calls into Unity, nothing on the heap and no wrapper in between.
use game::*;
use il2::icall;
use il2::prelude::*;

icall! { fn get_object(c: Component) -> GameObject = "UnityEngine.Component::get_gameObject" }
icall! { fn get_transform(c: Component) -> Transform = "UnityEngine.Component::get_transform" }
icall! { pub fn transform_of(o: GameObject) -> Transform = "UnityEngine.GameObject::get_transform" }
icall! { pub fn in_scene(o: GameObject) -> bool = "UnityEngine.GameObject::get_activeInHierarchy" }
icall! { pub fn is_on(o: GameObject) -> bool = "UnityEngine.GameObject::get_activeSelf" }
icall! { fn is_live(b: Behaviour) -> bool = "UnityEngine.Behaviour::get_isActiveAndEnabled" }
icall! { pub fn child_count(t: Transform) -> i32 = "UnityEngine.Transform::get_childCount" }
icall! { pub fn child(t: Transform, i: i32) -> Transform = "UnityEngine.Transform::GetChild" }
icall! { fn get_scale(t: Transform, out: *mut Vector3) = "UnityEngine.Transform::get_localScale_Injected" }
icall! { fn put_position(t: Transform, v: *mut Vector3) = "UnityEngine.Transform::set_position_Injected" }
icall! { fn put_local(t: Transform, v: *mut Vector3) = "UnityEngine.Transform::set_localPosition_Injected" }
icall! { fn put_scale(t: Transform, v: *mut Vector3) = "UnityEngine.Transform::set_localScale_Injected" }
icall! { pub fn enabled(r: Renderer) -> bool = "UnityEngine.Renderer::get_enabled" }
icall! { pub fn set_enabled(r: Renderer, on: bool) = "UnityEngine.Renderer::set_enabled" }
icall! { pub fn off(r: Renderer) -> bool = "UnityEngine.Renderer::get_forceRenderingOff" }
icall! { pub fn set_off(r: Renderer, off: bool) = "UnityEngine.Renderer::set_forceRenderingOff" }
icall! { pub fn has(m: Material, id: i32) -> bool = "UnityEngine.Material::HasProperty" }
icall! { pub fn number(m: Material, id: i32) -> f32 = "UnityEngine.Material::GetFloatImpl" }
icall! { pub fn set_number(m: Material, id: i32, v: f32) = "UnityEngine.Material::SetFloatImpl" }
icall! { fn get_color(m: Material, id: i32, out: *mut Color) = "UnityEngine.Material::GetColorImpl_Injected" }
icall! { fn put_color(m: Material, id: i32, v: *mut Color) = "UnityEngine.Material::SetColorImpl_Injected" }
icall! { fn get_tint(r: SpriteRenderer, out: *mut Color) = "UnityEngine.SpriteRenderer::get_color_Injected" }
icall! { fn put_tint(r: SpriteRenderer, v: *mut Color) = "UnityEngine.SpriteRenderer::set_color_Injected" }

pub fn color(m: Material, id: i32) -> Color { let mut c = Color::CLEAR; get_color(m, id, &mut c); c }
pub fn set_color(m: Material, id: i32, mut v: Color) { put_color(m, id, &mut v) }
pub fn tint(r: SpriteRenderer) -> Color { let mut c = Color::CLEAR; get_tint(r, &mut c); c }
pub fn set_tint(r: SpriteRenderer, mut v: Color) { put_tint(r, &mut v) }
pub fn position(t: Transform) -> Vector3 { engine::position(Obj(t.0)) }
pub fn local_position(t: Transform) -> Vector3 { engine::local_position(Obj(t.0)) }
pub fn scale(t: Transform) -> Vector3 { let mut v = Vector3::ZERO; get_scale(t, &mut v); v }
pub fn set_position(t: Transform, mut v: Vector3) { put_position(t, &mut v) }
pub fn set_local_position(t: Transform, mut v: Vector3) { put_local(t, &mut v) }
pub fn set_scale(t: Transform, mut v: Vector3) { put_scale(t, &mut v) }

/// Short names for what every rule asks of a component. The object must be alive.
pub trait Part: Is<Component> {
    #[inline]
    fn object(self) -> GameObject { get_object(Component(self.ptr())) }
    #[inline]
    fn tr(self) -> Transform { get_transform(Component(self.ptr())) }
    /// activeInHierarchy
    #[inline]
    fn shown(self) -> bool { in_scene(self.object()) }
    /// activeSelf
    #[inline]
    fn on(self) -> bool { is_on(self.object()) }
}
impl<T: Is<Component>> Part for T {}
/// isActiveAndEnabled
pub fn live(b: impl Is<Behaviour>) -> bool { is_live(b.up()) }

/// Milliseconds since the mod was loaded.
pub fn ms() -> i64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_millis() as i64
}

/// Shader property ids, asked once.
pub struct Prop(&'static str, MainCell<Cell<i32>>);
impl Prop {
    pub const fn new(name: &'static str) -> Self { Prop(name, MainCell::new(Cell::new(0))) }
    #[inline]
    pub fn id(&self) -> i32 { if self.1.get() == 0 { self.1.set(Shader::PropertyToID(self.0)); } self.1.get() }
}
pub static MAIN_TEX: Prop = Prop::new("_MainTex");
pub static COLOR: Prop = Prop::new("_Color");
pub static OUTLINE: Prop = Prop::new("_Outline");
pub static ADD_COLOR: Prop = Prop::new("_AddColor");

/// Hash of an address: they are unique and spread well after one multiplication.
#[derive(Default, Clone, Copy)]
pub struct Address(u64);
impl core::hash::Hasher for Address {
    fn finish(&self) -> u64 { self.0 }
    fn write(&mut self, bytes: &[u8]) { for b in bytes { self.0 = (self.0 ^ *b as u64).wrapping_mul(0x100_0000_01b3); } }
    fn write_usize(&mut self, v: usize) { self.0 = (v as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15); self.0 ^= self.0 >> 32; }
}
pub type Hash = core::hash::BuildHasherDefault<Address>;
pub type Map<V> = std::collections::HashMap<usize, V, Hash>;
pub type Set = std::collections::HashSet<usize, Hash>;
#[inline]
pub fn key(o: impl Ref) -> usize { o.ptr() as usize }

/// The collector stands still while bare pointers lie in lists on the Rust heap (within one end of frame).
pub struct NoGc(());
impl NoGc { pub fn new() -> NoGc { gc(true); NoGc(()) } }
impl Drop for NoGc { fn drop(&mut self) { gc(false); } }
fn gc(stop: bool) {
    use std::sync::OnceLock;
    static F: OnceLock<[usize; 2]> = OnceLock::new();
    extern "system" { fn GetModuleHandleA(name: *const u8) -> usize; fn GetProcAddress(module: usize, name: *const u8) -> usize; }
    let f = F.get_or_init(|| unsafe { let m = GetModuleHandleA(c"GameAssembly.dll".as_ptr() as _); [GetProcAddress(m, c"il2cpp_gc_enable".as_ptr() as _), GetProcAddress(m, c"il2cpp_gc_disable".as_ptr() as _)] });
    let f = f[stop as usize];
    if f == 0 { panic!("il2cpp_gc_disable is missing"); }
    unsafe { core::mem::transmute::<usize, unsafe extern "C" fn()>(f)() }
}
