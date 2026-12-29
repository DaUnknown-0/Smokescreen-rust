//! Main path, on the graphics card. Everything that touches the D3D11 context runs on Unity's render thread, in the callback of
//! GL.IssuePluginEvent (there Unity does not use the immediate context). Per picture: CopyResource into a GDI compatible texture,
//! IDXGISurface1::GetDC, BitBlt into the stream window, ReleaseDC.
//! No swap chain of our own: the blt model drops every Present as soon as the window is covered (it always is, behind the game), and what
//! the flip model presents a BitBlt capture does not see. GDI writes into the redirection surface of the window: BitBlt, PrintWindow and
//! Windows.Graphics.Capture see it, also when it is covered.
//! Slots of the vtables as in d3d11.h and dxgi.h.
use crate::stream_window::Shared;
use crate::win32::*;
use core::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicI64, Ordering::SeqCst};
use std::sync::{Arc, Mutex};

type Com = *mut c_void;
pub const PRESENT: i32 = 1;
pub const RELEASE: i32 = 2;
pub const E_FORMAT: i32 = 0xA005_0003_u32 as i32;
const E_FAIL: i32 = 0x8000_4005_u32 as i32;
pub const DEVICE_LOST: [i32; 3] = [0x887A_0005_u32 as i32, 0x887A_0007_u32 as i32, 0x887A_0006_u32 as i32];
const MASK: i32 = 0x0FFF_FFFF;

#[repr(C)] #[derive(Clone, Copy, Default, Debug)]
struct Desc { width: u32, height: u32, mips: u32, array: u32, format: u32, samples: u32, quality: u32, usage: u32, bind: u32, cpu: u32, misc: u32 }

/// Written by the main thread
pub static EPOCH: AtomicI32 = AtomicI32::new(0);
pub static TARGET: Mutex<Option<Arc<Shared>>> = Mutex::new(None);
static SOURCES: Mutex<Vec<usize>> = Mutex::new(Vec::new());
/// Written by the render thread
static PRESENTED: AtomicI64 = AtomicI64::new(0);
pub static RELEASED: AtomicI32 = AtomicI32::new(-1);
static FAILED: AtomicBool = AtomicBool::new(false);
static FAILURE: Mutex<Option<(i32, String)>> = Mutex::new(None);
static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());
static RENDER: Mutex<Render> = Mutex::new(Render { source: Ptr::NULL, device: Ptr::NULL, context: Ptr::NULL, texture: Ptr::NULL, surface: Ptr::NULL, size: (0, 0), told: false });

pub fn failure() -> Option<(i32, String)> { if FAILED.load(SeqCst) { FAILURE.lock().unwrap().clone() } else { None } }
pub fn reset_failure() { *FAILURE.lock().unwrap() = None; FAILED.store(false, SeqCst); }
pub fn take_log() -> Vec<String> { core::mem::take(&mut LOG.lock().unwrap()) }
fn log(s: String) { LOG.lock().unwrap().push(s) }

il2::icall! { fn plugin_event(callback: usize, id: i32) = "UnityEngine.GL::GLIssuePluginEvent" }
pub fn issue(kind: i32, epoch: i32) { plugin_event(on_render as extern "system" fn(i32) as usize, kind << 28 | epoch & MASK) }
pub fn epoch_id(epoch: i32) -> i32 { epoch & MASK }
/// Main thread: a new source texture. The render thread takes a reference and lets the old one go.
pub fn set_source(texture: usize) { unsafe { add_ref(texture as Com) }; SOURCES.lock().unwrap().push(texture) }

unsafe fn slot<F: Copy>(o: Com, i: usize) -> F { core::mem::transmute_copy(&*(*(o as *const *const usize)).add(i)) }
unsafe fn add_ref(o: Com) { slot::<unsafe extern "system" fn(Com) -> u32>(o, 1)(o); }
/// A reference that is given back.
struct Ptr(Com);
impl Ptr { const NULL: Ptr = Ptr(core::ptr::null_mut()); fn is_null(&self) -> bool { self.0.is_null() } }
impl Drop for Ptr { fn drop(&mut self) { if !self.0.is_null() { unsafe { slot::<unsafe extern "system" fn(Com) -> u32>(self.0, 2)(self.0) }; } } }
unsafe impl Send for Ptr {}

type Failure = (i32, String);
fn check(hr: i32, what: &str) -> Result<(), Failure> { if hr < 0 { Err((hr, format!("{what} (0x{hr:08X})"))) } else { Ok(()) } }

struct Render { source: Ptr, device: Ptr, context: Ptr, texture: Ptr, surface: Ptr, size: (u32, u32), told: bool }

extern "system" fn on_render(id: i32) {
    let _ = std::panic::catch_unwind(|| {
        let (kind, epoch) = (id >> 28 & 0xF, id & MASK);
        let mut r = RENDER.lock().unwrap_or_else(|e| e.into_inner());
        for p in SOURCES.lock().unwrap().drain(..) { r.source = Ptr(p as Com); }
        if kind == RELEASE {
            r.release_target();
            r.source = Ptr::NULL;
            RELEASED.store(epoch, SeqCst);
            return;
        }
        if kind != PRESENT || FAILED.load(SeqCst) || epoch != epoch_id(EPOCH.load(SeqCst)) || r.source.is_null() { return; }
        if let Err((code, text)) = unsafe { r.present(epoch) } {
            log(format!("GPU path failed: {text}"));
            *FAILURE.lock().unwrap() = Some((if code == 0 { E_FAIL } else { code }, text));
            FAILED.store(true, SeqCst);
            r.release_target();
        }
    });
}
impl Render {
    fn release_target(&mut self) { self.surface = Ptr::NULL; self.texture = Ptr::NULL; self.context = Ptr::NULL; self.device = Ptr::NULL; self.size = (0, 0); }
    unsafe fn present(&mut self, epoch: i32) -> Result<(), Failure> {
        let window = TARGET.lock().unwrap().clone();
        let hwnd = window.as_ref().map_or(0, |w| w.handle());
        let Some(window) = window.filter(|_| hwnd != 0 && IsWindow(hwnd) != 0) else { return Ok(()) }; // the main thread makes a new one
        let mut d = Desc::default();
        slot::<unsafe extern "system" fn(Com, *mut Desc)>(self.source.0, 10)(self.source.0, &mut d);
        // GDI only knows B8G8R8A8_UNORM; CopyResource wants the same family of formats.
        if !matches!(d.format, 87 | 90 | 91) || d.samples != 1 || d.array != 1 || d.mips != 1 || d.width == 0 || d.height == 0 {
            return Err((E_FORMAT, format!("source texture not copyable (format {}, {}x{}, MSAA {}, mips {}) (0x{E_FORMAT:08X})", d.format, d.width, d.height, d.samples, d.mips)));
        }
        let mut device = Ptr::NULL;
        slot::<unsafe extern "system" fn(Com, *mut Com)>(self.source.0, 3)(self.source.0, &mut device.0); // GetDevice
        if !self.texture.is_null() && device.0 != self.device.0 { self.release_target(); }
        if self.texture.is_null() || (d.width, d.height) != self.size { self.create(device, d.width, d.height)?; }
        slot::<unsafe extern "system" fn(Com, Com, Com)>(self.context.0, 47)(self.context.0, self.texture.0, self.source.0); // CopyResource

        let mut from: H = 0;
        let hr = slot::<unsafe extern "system" fn(Com, i32, *mut H) -> i32>(self.surface.0, 11)(self.surface.0, 0, &mut from); // GetDC(discard = false)
        if DEVICE_LOST.contains(&hr) {
            let why = slot::<unsafe extern "system" fn(Com) -> i32>(self.device.0, 39)(self.device.0);
            return Err((hr, format!("device lost, reason 0x{why:08X} (0x{hr:08X})")));
        }
        check(hr, "IDXGISurface1::GetDC")?;
        let mut drawn = false;
        let to = GetDC(hwnd);
        if to != 0 {
            let mut c = RECT::default();
            GetClientRect(hwnd, &mut c);
            let (w, h) = (self.size.0 as i32, self.size.1 as i32);
            if c.right == w && c.bottom == h && w > 0 && h > 0 { drawn = BitBlt(to, 0, 0, w, h, from, 0, 0, SRCCOPY) != 0; } else if c.right > 0 && c.bottom > 0 {
                SetStretchBltMode(to, HALFTONE);
                SetBrushOrgEx(to, 0, 0, core::ptr::null_mut());
                drawn = StretchBlt(to, 0, 0, c.right, c.bottom, from, 0, 0, w, h, SRCCOPY) != 0;
            }
            ReleaseDC(hwnd, to);
        }
        check(slot::<unsafe extern "system" fn(Com, *const RECT) -> i32>(self.surface.0, 12)(self.surface.0, core::ptr::null()), "IDXGISurface1::ReleaseDC")?;
        if !drawn { return Ok(()); }
        PRESENTED.fetch_add(1, SeqCst);
        window.mark_frame();
        // The change to the still picture came while this one was drawn: paint over it at once.
        if epoch != epoch_id(EPOCH.load(SeqCst)) { window.repaint(); }
        Ok(())
    }
    unsafe fn create(&mut self, device: Ptr, w: u32, h: u32) -> Result<(), Failure> {
        self.release_target();
        let dev = device.0;
        if !core::mem::replace(&mut self.told, true) {
            let (flags, level) = (slot::<unsafe extern "system" fn(Com) -> u32>(dev, 38)(dev), slot::<unsafe extern "system" fn(Com) -> u32>(dev, 37)(dev));
            log(format!("D3D11 device: flags 0x{flags:X}, feature level 0x{level:X}, BGRA {}", if flags & 0x20 != 0 { "yes" } else { "no" }));
        }
        let d = Desc { width: w, height: h, mips: 1, array: 1, format: 87, samples: 1, bind: 0x20, misc: 0x200, ..Default::default() }; // RENDER_TARGET, GDI_COMPATIBLE
        let (mut texture, mut surface, mut context) = (Ptr::NULL, Ptr::NULL, Ptr::NULL);
        check(slot::<unsafe extern "system" fn(Com, *const Desc, *const c_void, *mut Com) -> i32>(dev, 5)(dev, &d, core::ptr::null(), &mut texture.0), "CreateTexture2D (GDI compatible)")?;
        #[repr(C)] struct Guid(u32, u16, u16, [u8; 8]);
        let id = Guid(0x4AE6_3092, 0x6327, 0x4C1B, [0x80, 0xAE, 0xBF, 0xE1, 0x2E, 0xA3, 0x2B, 0x86]); // IDXGISurface1
        check(slot::<unsafe extern "system" fn(Com, *const Guid, *mut Com) -> i32>(texture.0, 0)(texture.0, &id, &mut surface.0), "QueryInterface IDXGISurface1")?;
        slot::<unsafe extern "system" fn(Com, *mut Com)>(dev, 40)(dev, &mut context.0); // GetImmediateContext
        (self.texture, self.surface, self.context, self.device, self.size) = (texture, surface, context, device, (w, h));
        log(format!("GDI compatible texture created: {w}x{h}"));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stream_window::{Path, StreamWindow};
    /// The whole way without Unity: an own device (WARP), a picture in a texture, the callback, and what a capture of the window reads.
    #[test]
    fn picture_reaches_the_window() {
        test_desktop();
        #[link(name = "d3d11")] extern "system" { fn D3D11CreateDevice(adapter: usize, driver: u32, software: usize, flags: u32, levels: usize, n: u32, sdk: u32, device: *mut Com, level: *mut u32, context: *mut Com) -> i32; }
        unsafe {
            let mut device = Ptr::NULL;
            assert!(D3D11CreateDevice(0, 5, 0, 0x20, 0, 0, 7, &mut device.0, core::ptr::null_mut(), core::ptr::null_mut()) >= 0);
            let d = Desc { width: 320, height: 180, mips: 1, array: 1, format: 87, samples: 1, bind: 0x20, ..Default::default() };
            let pixels = [30u8, 200, 90, 255].repeat(320 * 180);
            #[repr(C)] struct Data(*const u8, u32, u32);
            let mut texture = Ptr::NULL;
            assert!(slot::<unsafe extern "system" fn(Com, *const Desc, *const Data, *mut Com) -> i32>(device.0, 5)(device.0, &d, &Data(pixels.as_ptr(), 320 * 4, 0), &mut texture.0) >= 0);
            let mut w = StreamWindow::new(320, 180).unwrap();
            test_pixel(w.shared.handle(), 0, 0); // from now on it has its own surface
            *TARGET.lock().unwrap() = Some(w.shared.clone());
            EPOCH.store(77, SeqCst);
            set_source(texture.0 as usize);
            on_render(PRESENT << 28 | 76); // an event of an older epoch draws nothing
            assert_eq!(PRESENTED.load(SeqCst), 0);
            w.set_path(Path::Gpu);
            on_render(PRESENT << 28 | 77);
            assert_eq!((failure(), PRESENTED.load(SeqCst)), (None, 1));
            // The window may just have begun its last still picture and finish it over this one, the next frame puts that right.
            for _ in 0..20 {
                if test_pixel(w.shared.handle(), 100, 50) == rgb(90, 200, 30) { break; }
                std::thread::sleep(std::time::Duration::from_millis(16));
                on_render(PRESENT << 28 | 77);
            }
            assert_eq!(test_pixel(w.shared.handle(), 100, 50), rgb(90, 200, 30));
            assert_eq!(RENDER.lock().unwrap().size, (320, 180));
            on_render(RELEASE << 28 | 78);
            assert_eq!((RELEASED.load(SeqCst), RENDER.lock().unwrap().size), (78, (0, 0)));
            w.close(std::time::Duration::from_secs(2));
        }
    }
}
