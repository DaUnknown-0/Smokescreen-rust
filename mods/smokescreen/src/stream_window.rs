//! The stream window: an ordinary top level window on a thread of its own, captured by OBS. It never takes the focus, lies exactly
//! behind the picture area of the game and follows it until the user drags it somewhere else. Its content comes from
//!   the graphics card: the render thread blits into the window (gpu_path.rs), painting then draws nothing;
//!   main memory: a picture handed over by the main thread;
//!   the still picture: a neutral text. Always when there is no fresh valid picture.
use crate::raw::ms;
use crate::win32::*;
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicI64, AtomicUsize, Ordering::SeqCst};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

pub const CLASS: &str = "SmokescreenStreamWindow";
pub const TITLE: &str = "Smokescreen Stream";
pub const PAUSED_TEXT: &str = "Stream paused";
pub const WAIT_TEXT: &str = "One moment";
/// So long a picture counts as fresh. After that the window shows the still picture.
pub const STALE_MS: i64 = 1000;
const STALE: i64 = i64::MIN / 2;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(i32)]
pub enum Path { Still = 0, Gpu = 1, Memory = 2 }

const APP: u32 = 0x8000;
const SIZE: u32 = APP + 1;
const REPAINT: u32 = APP + 2;
const CLOSE: u32 = APP + 3;
const SHOW: u32 = APP + 5;
const WATCHDOG: usize = 1;
const SHOW_OVER: usize = 2;

/// What the other threads see of the window.
pub struct Shared {
    hwnd: AtomicUsize, closing: AtomicBool, path: AtomicI32, last_frame: AtomicI64, still: AtomicBool, paused: AtomicBool, want: [AtomicI32; 2],
    /// Pixels (BGRA, bottom row first), width, height
    picture: Mutex<(Vec<u8>, i32, i32)>,
    log: Mutex<Vec<String>>,
}
impl Shared {
    pub fn handle(&self) -> H { self.hwnd.load(SeqCst) }
    fn post(&self, m: u32, w: usize) { let h = self.handle(); if h != 0 { unsafe { PostMessageW(h, m, w, 0); } } }
    /// From the render thread after a picture arrived.
    pub fn mark_frame(&self) { self.last_frame.store(ms(), SeqCst) }
    pub fn repaint(&self) { self.post(REPAINT, 0) }
    pub fn log(&self, s: String) { self.log.lock().unwrap().push(s) }
    fn path(&self) -> i32 { self.path.load(SeqCst) }
    fn fresh(&self) -> bool { self.path() != Path::Still as i32 && ms() - self.last_frame.load(SeqCst) < STALE_MS }
}

pub struct StreamWindow { pub shared: Arc<Shared>, thread: Option<std::thread::JoinHandle<()>> }
impl StreamWindow {
    pub fn new(w: i32, h: i32) -> Result<StreamWindow, String> {
        let shared = Arc::new(Shared {
            hwnd: AtomicUsize::new(0), closing: AtomicBool::new(false), path: AtomicI32::new(0), last_frame: AtomicI64::new(STALE), still: AtomicBool::new(true), paused: AtomicBool::new(false),
            want: [AtomicI32::new(w.max(160)), AtomicI32::new(h.max(90))], picture: Mutex::new((Vec::new(), 0, 0)), log: Mutex::new(Vec::new()),
        });
        let (ready, answer) = mpsc::channel();
        let s = shared.clone();
        let thread = std::thread::Builder::new().name("SmokescreenStreamWindow".into()).spawn(move || run(s, ready)).map_err(|e| e.to_string())?;
        match answer.recv_timeout(Duration::from_secs(5)) {
            Ok(Ok(())) => Ok(StreamWindow { shared, thread: Some(thread) }),
            Ok(Err(e)) => Err(e),
            Err(_) => { shared.closing.store(true, SeqCst); Err("window thread does not respond".into()) }
        }
    }
    pub fn alive(&self) -> bool { let h = self.shared.handle(); h != 0 && self.thread.as_ref().is_some_and(|t| !t.is_finished()) && unsafe { IsWindow(h) } != 0 }
    pub fn showing_still(&self) -> bool { self.shared.still.load(SeqCst) }
    pub fn take_log(&self) -> Vec<String> { core::mem::take(&mut self.shared.log.lock().unwrap()) }
    pub fn set_path(&self, p: Path) {
        let old = self.shared.path.swap(p as i32, SeqCst);
        if p == Path::Still { self.shared.last_frame.store(STALE, SeqCst); }
        if p == Path::Still || old != p as i32 { self.shared.repaint(); }
    }
    pub fn set_paused(&self, on: bool) { if self.shared.paused.swap(on, SeqCst) != on { self.shared.repaint(); } }
    pub fn set_size(&self, w: i32, h: i32) { self.shared.want[0].store(w, SeqCst); self.shared.want[1].store(h, SeqCst); self.shared.post(SIZE, 0); }
    /// Hands over a picture and gets the buffer of the one before back.
    pub fn submit(&self, pixels: Vec<u8>, w: i32, h: i32) -> Vec<u8> {
        let old = core::mem::replace(&mut *self.shared.picture.lock().unwrap(), (pixels, w, h)).0;
        self.shared.mark_frame();
        self.shared.repaint();
        old
    }
    /// In front of the game for a moment, without the focus, then behind it again.
    pub fn show_briefly(&self, ms: i32) { self.shared.post(SHOW, ms.clamp(500, 60000) as usize) }
    pub fn close(&mut self, wait: Duration) {
        self.shared.closing.store(true, SeqCst);
        self.shared.post(CLOSE, 0);
        let Some(t) = self.thread.take() else { return };
        let until = std::time::Instant::now() + wait;
        while !t.is_finished() && std::time::Instant::now() < until { std::thread::sleep(Duration::from_millis(2)); }
    }
}

/// Resolution of the screen the game is on, (0, 0) if unknown.
pub fn game_screen() -> (i32, i32) {
    let game = game_window();
    let mut i = MONITORINFO { size: core::mem::size_of::<MONITORINFO>() as u32, monitor: RECT::default(), work: RECT::default(), flags: 0 };
    if game == 0 || unsafe { GetMonitorInfoW(MonitorFromWindow(game, 2), &mut i) } == 0 { return (0, 0); }
    (i.monitor.right - i.monitor.left, i.monitor.bottom - i.monitor.top)
}
pub fn game_window() -> H {
    unsafe extern "system" fn look(h: H, found: isize) -> i32 {
        let (mut pid, mut name) = (0, [0u16; 64]);
        GetWindowThreadProcessId(h, &mut pid);
        if pid != GetCurrentProcessId() { return 1; }
        let n = GetClassNameW(h, name.as_mut_ptr(), 64).max(0) as usize;
        if !name[..n].iter().copied().eq("UnityWndClass".encode_utf16()) { return 1; }
        *(found as *mut H) = h;
        0
    }
    let mut h: H = 0;
    unsafe { EnumWindows(look, &mut h as *mut H as isize); }
    h
}

// ---- the thread of the window --------------------------------------------------------------------------------------------------

struct Own { s: Arc<Shared>, placed: Cell<bool>, minimized: Cell<bool>, refused: Cell<(i32, i32)>, brush: H }

fn run(s: Arc<Shared>, ready: mpsc::Sender<Result<(), String>>) {
    #[cfg(test)] test_desktop();
    unsafe {
        let own = Own { s, placed: Cell::new(false), minimized: Cell::new(false), refused: Cell::new((0, 0)), brush: CreateSolidBrush(rgb(0x20, 0x24, 0x28)) };
        match create(&own) {
            Ok(()) => {
                let _ = ready.send(Ok(()));
                if own.s.closing.load(SeqCst) { own.s.post(CLOSE, 0); }
                let mut m = MSG::default();
                while GetMessageW(&mut m, 0, 0, 0) > 0 { TranslateMessage(&m); DispatchMessageW(&m); }
            }
            Err(e) => { own.s.log(format!("stream window: {e}")); let _ = ready.send(Err(e)); }
        }
        let h = own.s.hwnd.swap(0, SeqCst);
        if h != 0 && IsWindow(h) != 0 { DestroyWindow(h); }
        DeleteObject(own.brush);
    }
}
unsafe fn create(own: &Own) -> Result<(), String> {
    let (instance, class, title) = (GetModuleHandleW(core::ptr::null()), wide(CLASS), wide(TITLE));
    let c = WNDCLASSEXW {
        size: core::mem::size_of::<WNDCLASSEXW>() as u32, style: 3, proc: window_proc, class_extra: 0, window_extra: 0, instance, icon: 0, cursor: LoadCursorW(0, 32512), background: 0, menu: 0, name: class.as_ptr(), small_icon: 0,
    };
    if RegisterClassExW(&c) == 0 { let e = GetLastError(); if e != 1410 { return Err(format!("RegisterClassExW error {e}")); } }
    let game = game_window();
    let mut at = POINT::default();
    if game != 0 && IsIconic(game) == 0 { ClientToScreen(game, &mut at); }
    let (w, height) = (own.s.want[0].load(SeqCst), own.s.want[1].load(SeqCst));
    // Without a frame the window is exactly as big as the picture and sticks out nowhere behind the game. Layered: GDI draws into an
    // ordinary window only where a screen is, a layered one always has its whole surface. NOACTIVATE | LAYERED, POPUP.
    let h = CreateWindowExW(0x0800_0000 | 0x0008_0000, class.as_ptr(), title.as_ptr(), 0x8000_0000, at.x, at.y, w, height, 0, 0, instance, own as *const Own as *const _);
    if h == 0 { return Err(format!("CreateWindowExW error {}", GetLastError())); }
    own.s.hwnd.store(h, SeqCst);
    if SetLayeredWindowAttributes(h, 0, 255, 2) == 0 { return Err(format!("SetLayeredWindowAttributes error {}", GetLastError())); } // it stays invisible otherwise
    SetPropW(h, wide("NonRudeHWND").as_ptr(), 1); // as big as the screen Windows would take it for a full screen program and remove the task bar
    own.place_behind(h, game);
    ShowWindow(h, 4); // SHOWNOACTIVATE
    own.place_behind(h, game);
    if SetTimer(h, WATCHDOG, 200, 0) == 0 { own.s.log("stream window: SetTimer failed, still image watchdog missing".into()); }
    own.s.log(format!("stream window created: HWND=0x{h:X}, client {w}x{height}, behind game window 0x{game:X}"));
    Ok(())
}
unsafe extern "system" fn window_proc(h: H, m: u32, w: usize, l: isize) -> isize {
    if m == 0x0081 { SetWindowLongW(h, -21, *(l as *const i32)); } // NCCREATE: `own` is the first field of CREATESTRUCT
    let own = GetWindowLongW(h, -21) as usize as *const Own;
    if own.is_null() { return DefWindowProcW(h, m, w, l); }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (*own).message(h, m, w, l))).ok().flatten().unwrap_or_else(|| DefWindowProcW(h, m, w, l))
}

impl Own {
    /// None: Windows does what it usually does.
    unsafe fn message(&self, h: H, m: u32, w: usize, l: isize) -> Option<isize> {
        match m {
            0x0021 => return Some(3), // MOUSEACTIVATE: never the focus
            0x0014 => return Some(1), // ERASEBKGND
            0x0084 => return Some(2), // NCHITTEST: no frame, so it can be dragged everywhere
            0x0216 => self.placed.set(true), // MOVING
            0x000F => { self.paint(h); return Some(0); }
            0x0112 if w & 0xFFF0 == 0xF020 => return Some(0), // MINIMIZE: OBS does not list minimized windows
            0x0010 => { if self.s.closing.load(SeqCst) { DestroyWindow(h); } return Some(0); } // CLOSE: not by accident
            CLOSE => { DestroyWindow(h); return Some(0); }
            0x0002 => { self.s.hwnd.store(0, SeqCst); PostQuitMessage(0); return Some(0); }
            0x0232 => self.fit(h), // EXITSIZEMOVE
            0x0024 => { let i = &mut *(l as *mut MINMAXINFO); i.max_track.x = i.max_track.x.max(8192); i.max_track.y = i.max_track.y.max(8192); return Some(0); }
            SIZE => { self.follow(h); self.fit(h); return Some(0); }
            REPAINT => { InvalidateRect(h, core::ptr::null(), 0); return Some(0); }
            SHOW => {
                self.placed.set(false); // the button also brings a window back that was dragged away
                self.follow(h);
                SetWindowPos(h, 0, 0, 0, 0, 0, NO_MOVE | NO_SIZE | NO_ACTIVATE | NO_OWNER_ORDER);
                SetTimer(h, SHOW_OVER, w as u32, 0);
                return Some(0);
            }
            0x0113 if w == SHOW_OVER => { KillTimer(h, SHOW_OVER); self.place_behind(h, game_window()); return Some(0); }
            0x0113 => {
                self.follow(h);
                self.fit(h);
                let (fresh, still) = (self.s.fresh(), self.s.still.load(SeqCst));
                if !fresh && !still { InvalidateRect(h, core::ptr::null(), 0); }
                if fresh && still && self.s.path() == Path::Gpu as i32 { self.s.still.store(false, SeqCst); }
                return Some(0);
            }
            _ => {}
        }
        None
    }
    /// Directly behind the game. Is that topmost (exclusive full screen), then at the very back, so this window does not become topmost.
    unsafe fn place_behind(&self, h: H, game: H) {
        let after = if game != 0 && GetWindowLongW(game, -20) & 8 == 0 { game } else { 1 };
        if SetWindowPos(h, after, 0, 0, 0, 0, NO_ACTIVATE | NO_OWNER_ORDER | NO_MOVE | NO_SIZE) == 0 { self.s.log(format!("stream window: SetWindowPos error {}", GetLastError())); }
    }
    /// Follows the picture area of the game. With the game minimized it lies at the very back instead of above the other windows.
    unsafe fn follow(&self, h: H) {
        if self.placed.get() { return; }
        let game = game_window();
        if game == 0 { return; }
        let minimized = IsIconic(game) != 0;
        if self.minimized.replace(minimized) != minimized { self.place_behind(h, if minimized { 0 } else { game }); }
        let (mut to, mut r) = (POINT::default(), RECT::default());
        if minimized || ClientToScreen(game, &mut to) == 0 || GetWindowRect(h, &mut r) == 0 || r.left == to.x && r.top == to.y { return; }
        SetWindowPos(h, 0, to.x, to.y, 0, 0, NO_SIZE | NO_ORDER | NO_ACTIVATE);
    }
    /// The size of the game, if Windows has changed it (another screen or scaling).
    unsafe fn fit(&self, h: H) {
        let want = (self.s.want[0].load(SeqCst), self.s.want[1].load(SeqCst));
        let mut r = RECT::default();
        if GetClientRect(h, &mut r) != 0 && (r.right, r.bottom) == want || want == self.refused.get() { return; }
        SetWindowPos(h, 0, 0, 0, want.0, want.1, NO_MOVE | NO_ORDER | NO_ACTIVATE);
        let ok = GetClientRect(h, &mut r) == 0 || (r.right, r.bottom) == want;
        if !ok { self.s.log(format!("stream window: size {}x{} refused by Windows, got {}x{} (frame is scaled)", want.0, want.1, r.right, r.bottom)); }
        self.refused.set(if ok { (0, 0) } else { want });
    }
    unsafe fn paint(&self, h: H) {
        let mut p: PAINTSTRUCT = core::mem::zeroed();
        let dc = BeginPaint(h, &mut p);
        if dc != 0 {
            let mut r = RECT::default();
            GetClientRect(h, &mut r);
            // Graphics card: the render thread draws. After a change of size the new surface is black until the next picture.
            let drawn = self.s.fresh() && (self.s.path() == Path::Gpu as i32 || self.s.path() == Path::Memory as i32 && self.draw_memory(dc, r));
            if !drawn { self.draw_still(dc, r); }
            self.s.still.store(!drawn, SeqCst);
        }
        EndPaint(h, &p);
    }
    unsafe fn draw_memory(&self, dc: H, r: RECT) -> bool {
        let p = self.s.picture.lock().unwrap();
        if p.1 <= 0 || p.2 <= 0 || p.0.len() < (p.1 * p.2 * 4) as usize { return false; }
        let i = BITMAPINFOHEADER { size: core::mem::size_of::<BITMAPINFOHEADER>() as u32, width: p.1, height: p.2, planes: 1, bits: 32, ..Default::default() };
        SetStretchBltMode(dc, HALFTONE);
        SetBrushOrgEx(dc, 0, 0, core::ptr::null_mut());
        StretchDIBits(dc, 0, 0, r.right, r.bottom, 0, 0, p.1, p.2, p.0.as_ptr(), &i, 0, SRCCOPY) > 0
    }
    unsafe fn draw_still(&self, dc: H, mut r: RECT) {
        FillRect(dc, &r, self.brush);
        let font = CreateFontW(-((r.bottom - r.top) / 14).max(14), 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, 5, 0, wide("Segoe UI").as_ptr());
        let old = SelectObject(dc, font);
        SetBkMode(dc, 1);
        SetTextColor(dc, rgb(0x9A, 0xA3, 0xAD));
        DrawTextW(dc, wide(if self.s.paused.load(SeqCst) { PAUSED_TEXT } else { WAIT_TEXT }).as_ptr(), -1, &mut r, 0x1 | 0x4 | 0x20);
        SelectObject(dc, old);
        DeleteObject(font);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pixel(h: H) -> u32 { test_pixel(h, 2, 45) }
    fn wait(mut f: impl FnMut() -> bool) -> bool { for _ in 0..200 { if f() { return true; } std::thread::sleep(Duration::from_millis(10)); } false }
    #[test]
    fn shows_only_fresh_pictures() {
        test_desktop();
        let mut w = StreamWindow::new(320, 180).unwrap();
        let h = w.shared.handle();
        assert!(w.alive() && w.showing_still());
        let grey = rgb(0x20, 0x24, 0x28);
        assert!(wait(|| pixel(h) == grey), "still picture");
        // A picture before the path is open is not shown
        w.submit(vec![0, 0, 255, 255].repeat(32 * 18), 32, 18);
        w.set_path(Path::Still);
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(pixel(h), grey);
        w.set_path(Path::Memory);
        w.submit(vec![0, 0, 255, 255].repeat(32 * 18), 32, 18);
        assert!(wait(|| pixel(h) == rgb(255, 0, 0) && !w.showing_still()), "red picture");
        assert!(wait(|| pixel(h) == grey && w.showing_still()), "no new picture for a second");
        // The size follows
        w.set_size(400, 200);
        assert!(wait(|| { let mut r = RECT::default(); unsafe { GetClientRect(h, &mut r); } (r.right, r.bottom) == (400, 200) }));
        w.close(Duration::from_secs(2));
        assert!(!w.alive() && unsafe { IsWindow(h) } == 0);
    }
}
