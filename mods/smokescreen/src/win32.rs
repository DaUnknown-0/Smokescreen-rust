//! The few functions of Windows the stream window needs. Handles are plain numbers.
#![allow(non_snake_case, clippy::upper_case_acronyms)]
pub type H = usize;
#[repr(C)] #[derive(Clone, Copy, Default, Debug)] pub struct RECT { pub left: i32, pub top: i32, pub right: i32, pub bottom: i32 }
#[repr(C)] #[derive(Clone, Copy, Default, Debug)] pub struct POINT { pub x: i32, pub y: i32 }
#[repr(C)] #[derive(Clone, Copy, Default)] pub struct MSG { pub hwnd: H, pub message: u32, pub w: usize, pub l: isize, pub time: u32, pub at: POINT, pub private: u32 }
#[repr(C)] pub struct PAINTSTRUCT { pub dc: H, pub erase: i32, pub rect: RECT, pub restore: i32, pub update: i32, pub reserved: [u8; 32] }
#[repr(C)] pub struct MINMAXINFO { pub reserved: POINT, pub max_size: POINT, pub max_position: POINT, pub min_track: POINT, pub max_track: POINT }
#[repr(C)] pub struct WNDCLASSEXW {
    pub size: u32, pub style: u32, pub proc: unsafe extern "system" fn(H, u32, usize, isize) -> isize, pub class_extra: i32, pub window_extra: i32,
    pub instance: H, pub icon: H, pub cursor: H, pub background: H, pub menu: usize, pub name: *const u16, pub small_icon: H,
}
#[repr(C)] pub struct MONITORINFO { pub size: u32, pub monitor: RECT, pub work: RECT, pub flags: u32 }
#[repr(C)] #[derive(Default)] pub struct BITMAPINFOHEADER {
    pub size: u32, pub width: i32, pub height: i32, pub planes: u16, pub bits: u16, pub compression: u32, pub image: u32, pub x: i32, pub y: i32, pub used: u32, pub important: u32,
}

#[link(name = "user32")]
extern "system" {
    pub fn RegisterClassExW(c: *const WNDCLASSEXW) -> u16;
    pub fn CreateWindowExW(ex: u32, class: *const u16, title: *const u16, style: u32, x: i32, y: i32, w: i32, h: i32, parent: H, menu: H, instance: H, param: *const core::ffi::c_void) -> H;
    pub fn DefWindowProcW(h: H, m: u32, w: usize, l: isize) -> isize;
    pub fn GetMessageW(m: *mut MSG, h: H, min: u32, max: u32) -> i32;
    pub fn TranslateMessage(m: *const MSG) -> i32;
    pub fn DispatchMessageW(m: *const MSG) -> isize;
    pub fn PostQuitMessage(code: i32);
    pub fn PostMessageW(h: H, m: u32, w: usize, l: isize) -> i32;
    pub fn DestroyWindow(h: H) -> i32;
    pub fn IsWindow(h: H) -> i32;
    pub fn IsIconic(h: H) -> i32;
    pub fn ShowWindow(h: H, cmd: i32) -> i32;
    pub fn SetWindowPos(h: H, after: H, x: i32, y: i32, w: i32, height: i32, flags: u32) -> i32;
    pub fn GetClientRect(h: H, r: *mut RECT) -> i32;
    pub fn GetWindowRect(h: H, r: *mut RECT) -> i32;
    pub fn ClientToScreen(h: H, p: *mut POINT) -> i32;
    pub fn SetLayeredWindowAttributes(h: H, key: u32, alpha: u8, flags: u32) -> i32;
    pub fn SetPropW(h: H, name: *const u16, value: H) -> i32;
    pub fn SetTimer(h: H, id: usize, ms: u32, f: usize) -> usize;
    pub fn KillTimer(h: H, id: usize) -> i32;
    pub fn InvalidateRect(h: H, r: *const RECT, erase: i32) -> i32;
    pub fn BeginPaint(h: H, p: *mut PAINTSTRUCT) -> H;
    pub fn EndPaint(h: H, p: *const PAINTSTRUCT) -> i32;
    pub fn LoadCursorW(instance: H, name: usize) -> H;
    pub fn FillRect(dc: H, r: *const RECT, brush: H) -> i32;
    pub fn DrawTextW(dc: H, text: *const u16, n: i32, r: *mut RECT, format: u32) -> i32;
    pub fn GetWindowThreadProcessId(h: H, pid: *mut u32) -> u32;
    pub fn EnumWindows(f: unsafe extern "system" fn(H, isize) -> i32, param: isize) -> i32;
    pub fn GetClassNameW(h: H, name: *mut u16, max: i32) -> i32;
    pub fn MonitorFromWindow(h: H, flags: u32) -> H;
    pub fn GetMonitorInfoW(monitor: H, info: *mut MONITORINFO) -> i32;
    pub fn GetWindowLongW(h: H, index: i32) -> i32;
    pub fn SetWindowLongW(h: H, index: i32, v: i32) -> i32;
    pub fn GetDC(h: H) -> H;
    pub fn ReleaseDC(h: H, dc: H) -> i32;
}
#[link(name = "gdi32")]
extern "system" {
    pub fn BitBlt(to: H, x: i32, y: i32, w: i32, h: i32, from: H, sx: i32, sy: i32, rop: u32) -> i32;
    pub fn StretchBlt(to: H, x: i32, y: i32, w: i32, h: i32, from: H, sx: i32, sy: i32, sw: i32, sh: i32, rop: u32) -> i32;
    pub fn CreateSolidBrush(color: u32) -> H;
    pub fn DeleteObject(o: H) -> i32;
    pub fn SelectObject(dc: H, o: H) -> H;
    pub fn SetBkMode(dc: H, mode: i32) -> i32;
    pub fn SetTextColor(dc: H, color: u32) -> u32;
    pub fn CreateFontW(h: i32, w: i32, esc: i32, orient: i32, weight: i32, italic: u32, underline: u32, strike: u32, charset: u32, out: u32, clip: u32, quality: u32, pitch: u32, face: *const u16) -> H;
    pub fn SetStretchBltMode(dc: H, mode: i32) -> i32;
    pub fn SetBrushOrgEx(dc: H, x: i32, y: i32, old: *mut POINT) -> i32;
    pub fn StretchDIBits(dc: H, x: i32, y: i32, w: i32, h: i32, sx: i32, sy: i32, sw: i32, sh: i32, bits: *const u8, info: *const BITMAPINFOHEADER, usage: u32, rop: u32) -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    pub fn GetModuleHandleW(name: *const u16) -> H;
    pub fn GetCurrentProcessId() -> u32;
    pub fn GetLastError() -> u32;
}
pub const SRCCOPY: u32 = 0x00CC_0020;
pub const HALFTONE: i32 = 4;
pub const NO_SIZE: u32 = 0x1;
pub const NO_MOVE: u32 = 0x2;
pub const NO_ORDER: u32 = 0x4;
pub const NO_ACTIVATE: u32 = 0x10;
pub const NO_OWNER_ORDER: u32 = 0x200;
pub fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }
pub const fn rgb(r: u32, g: u32, b: u32) -> u32 { r | g << 8 | b << 16 }

/// Tests put their windows on a desktop nobody sees. Called first in every thread with a window.
#[cfg(test)]
pub fn test_desktop() {
    #[link(name = "user32")] extern "system" { fn CreateDesktopW(name: *const u16, device: usize, mode: usize, flags: u32, access: u32, security: usize) -> H; fn SetThreadDesktop(d: H) -> i32; }
    static DESKTOP: std::sync::OnceLock<H> = std::sync::OnceLock::new();
    let d = *DESKTOP.get_or_init(|| unsafe { CreateDesktopW(wide("SmokescreenTests").as_ptr(), 0, 0, 0, 0x1000_0000, 0) });
    assert!(d != 0 && unsafe { SetThreadDesktop(d) } != 0, "test desktop");
}
/// Colour of one point the way a window capture sees it. Reading from `GetDC` would give the visible screen here: Windows gives a window
/// on a hidden desktop its own surface late.
#[cfg(test)]
pub fn test_pixel(h: H, x: i32, y: i32) -> u32 {
    #[link(name = "user32")] extern "system" { fn PrintWindow(h: H, dc: H, flags: u32) -> i32; }
    #[link(name = "gdi32")] extern "system" { fn CreateCompatibleDC(dc: H) -> H; fn CreateCompatibleBitmap(dc: H, w: i32, h: i32) -> H; fn DeleteDC(dc: H) -> i32; fn GetPixel(dc: H, x: i32, y: i32) -> u32; }
    unsafe {
        let screen = GetDC(0);
        let (dc, picture) = (CreateCompatibleDC(screen), CreateCompatibleBitmap(screen, 400, 200));
        let old = SelectObject(dc, picture);
        PrintWindow(h, dc, 2);
        let c = GetPixel(dc, x, y);
        SelectObject(dc, old);
        DeleteDC(dc);
        DeleteObject(picture);
        ReleaseDC(0, screen);
        c
    }
}
