//! Brings the public texture into the stream window. Knows nothing about roles. Main thread only.
//! Graphics card, else main memory, else the still picture. In doubt the still picture: without a valid fresh picture (start, none,
//! error, no new one for more than a second) the window paints it by itself.
use crate::gpu_path::{self, PRESENT, RELEASE};
use crate::memory_path::MemoryPath;
use crate::raw::ms;
use crate::stream_window::{Path, StreamWindow};
use game::*;
use il2::prelude::*;
use std::sync::atomic::{AtomicI32, Ordering::SeqCst};
use std::time::{Duration, Instant};

/// Goes on through the whole process, so that no event still waiting for the render thread is taken for one of a later output.
static EPOCHS: AtomicI32 = AtomicI32::new(0);
fn next_epoch() -> i32 { let e = EPOCHS.fetch_add(1, SeqCst) + 1; gpu_path::EPOCH.store(e, SeqCst); e }

pub struct StreamOutput {
    window: Option<StreamWindow>, window_retry: i64, window_losses: u32, path: Path, epoch: i32,
    own: Gc<RenderTexture>, own_size: (i32, i32), size: (i32, i32), memory: MemoryPath, memory_failed: bool,
    gpu: bool, gpu_off: bool, gpu_retry: i64, gpu_failures: u32, flip: bool, paused: bool, reason: String, told: String, closed: bool,
}
impl StreamOutput {
    pub fn new(paused: bool) -> StreamOutput {
        let api = SystemInfo::graphicsDeviceType();
        let gpu = api == GraphicsDeviceType::Direct3D11;
        let mut o = StreamOutput {
            window: None, window_retry: 0, window_losses: 0, path: Path::Still, epoch: EPOCHS.fetch_add(1000, SeqCst) + 1000, own: Gc::default(), own_size: (0, 0), size: (0, 0), memory: MemoryPath::default(), memory_failed: false,
            gpu, gpu_off: false, gpu_retry: 0, gpu_failures: 0, flip: SystemInfo::graphicsUVStartsAtTop(), paused, reason: if gpu { "start".into() } else { format!("graphics API {} instead of Direct3D11", api.0) }, told: String::new(), closed: false,
        };
        info!("[Output] start: API {}, process 32 bit, GPU path {}, memory path possible", if gpu { "Direct3D11".into() } else { api.0.to_string() }, if gpu { "possible" } else { "off" });
        o.create_window(1280, 720);
        o
    }
    pub fn path(&self) -> Path { self.path }
    pub fn reason(&self) -> &str { &self.reason }
    pub fn showing_still(&self) -> bool { self.window.as_ref().map_or(true, |w| w.showing_still()) }
    pub fn set_paused(&mut self, on: bool) { self.paused = on; if let Some(w) = &self.window { w.set_paused(on); } }
    pub fn show_briefly(&self) { if let Some(w) = self.window.as_ref().filter(|w| w.alive()) { w.show_briefly(5000); info!("[Output] stream window shown for 5 s"); } }

    /// Once per frame, when the texture is complete.
    pub fn present(&mut self, rt: RenderTexture) {
        self.flush();
        if !self.ensure_window() { return self.enter(Path::Still, "no stream window"); }
        if !rt.alive() { return self.invalid("no valid frame"); }
        let (w, h) = (rt.width(), rt.height());
        if w < 16 || h < 16 || w > 16384 || h > 16384 { return self.invalid(&format!("invalid frame size {w}x{h}")); }
        self.told.clear();
        if self.path == Path::Gpu { if let Some((code, text)) = gpu_path::failure() { self.gpu_failed(code, &text, "render thread"); } }
        let want = self.choose();
        if want != self.path { let r = self.reason.clone(); self.enter(want, &r); }
        if (w, h) != self.size { self.size = (w, h); if let Some(win) = &self.window { win.set_size(w, h); } }
        match self.path {
            Path::Gpu => if let Err(e) = guard(|| self.present_gpu(rt, w, h)) { self.gpu_failed(0x8000_4005_u32 as i32, &format!("main thread: {e}"), "main thread"); },
            Path::Memory => if let Some(win) = &self.window {
                let m = &mut self.memory;
                if let Err(e) = guard(|| m.tick(rt, w, h, win)) {
                    self.memory_failed = true;
                    warning!("[Output] memory path failed: {e}");
                    self.reason = format!("memory path failed: {e}");
                    let r = self.reason.clone();
                    self.enter(Path::Still, &r);
                }
            },
            Path::Still => {}
        }
    }
    /// No valid picture: the still one.
    pub fn invalid(&mut self, why: &str) {
        if self.path != Path::Still {
            self.path = Path::Still;
            self.epoch = next_epoch();
            if let Some(w) = &self.window { w.set_path(Path::Still); }
        }
        if self.reason != why { self.reason = why.into(); }
        if self.told != why { self.told = why.into(); info!("[Output] still image: {why}"); }
    }
    pub fn shutdown(&mut self) {
        if core::mem::replace(&mut self.closed, true) { return; }
        self.enter(Path::Still, "shut down");
        gpu_path::issue(RELEASE, self.epoch);
        let t = Instant::now();
        while gpu_path::RELEASED.load(SeqCst) != gpu_path::epoch_id(self.epoch) && t.elapsed() < Duration::from_millis(500) { std::thread::sleep(Duration::from_millis(1)); }
        self.flush();
        if let Some(mut w) = self.window.take() { w.close(Duration::from_secs(1)); }
        *gpu_path::TARGET.lock().unwrap() = None;
        self.free_own();
        self.memory.free();
        info!("[Output] shut down");
    }

    fn choose(&self) -> Path { if self.gpu && !self.gpu_off && ms() >= self.gpu_retry { Path::Gpu } else if !self.memory_failed { Path::Memory } else { Path::Still } }
    fn enter(&mut self, p: Path, why: &str) {
        if p == self.path { return; }
        let old = core::mem::replace(&mut self.path, p);
        self.epoch = next_epoch();
        if let Some(w) = &self.window { w.set_path(p); }
        if p == Path::Gpu { gpu_path::reset_failure(); }
        if old == Path::Gpu { gpu_path::issue(RELEASE, self.epoch); self.own_size = (0, 0); }
        match p { Path::Gpu => info!("[Output] path: GPU"), Path::Memory => warning!("[Output] path: memory (reason: {why})"), Path::Still => warning!("[Output] path: still image (reason: {why})") }
    }
    fn gpu_failed(&mut self, code: i32, text: &str, whose: &str) {
        self.gpu_failures += 1;
        self.gpu_off = gone_for_good(code, self.gpu_failures);
        if !self.gpu_off { self.gpu_retry = ms() + 5000; }
        self.reason = format!("GPU path failed: {text}{}", if self.gpu_off { "" } else { " (retry in 5 s)" });
        warning!("[Output] {} [{whose}, failure {}]", self.reason, self.gpu_failures);
        let (p, r) = (self.choose(), self.reason.clone());
        self.enter(p, &r);
    }
    fn free_own(&mut self) { if self.own.alive() { self.own.Release(); UObject::Destroy(*self.own); } self.own = Gc::default(); }
    fn present_gpu(&mut self, rt: RenderTexture, w: i32, h: i32) {
        if !self.own.alive() || self.own_size != (w, h) || !self.own.IsCreated() {
            self.free_own();
            let t = RenderTexture::new_Int32_Int32_Int32_RenderTextureFormat(w, h, 0, RenderTextureFormat::BGRA32);
            t.set_hideFlags(HideFlags::HideAndDontSave);
            self.own = t.into();
            if !t.Create() { panic!("RenderTexture.Create failed"); }
            let native = t.GetNativeTexturePtr(); // waits for the render thread once, only here
            if native == 0 { panic!("GetNativeTexturePtr returned null"); }
            gpu_path::set_source(native);
            self.own_size = (w, h);
            info!("[Output] own copy {w}x{h} created");
        }
        // An own copy with a fixed life and format (BGRA, which GDI knows). Unity stores render textures bottom first on D3D; copied upside
        // down it lies top first like a picture of GDI.
        let before = RenderTexture::active();
        if self.flip { Graphics::Blit_Texture_RenderTexture_Vector2_Vector2(rt, *self.own, Vector2 { x: 1.0, y: -1.0 }, Vector2 { x: 0.0, y: 1.0 }) } else { Graphics::Blit(rt, *self.own) }
        RenderTexture::set_active(before);
        gpu_path::issue(PRESENT, self.epoch);
    }
    fn ensure_window(&mut self) -> bool {
        if self.window.as_ref().is_some_and(|w| w.alive()) { return true; }
        if self.window.is_some() {
            self.window_losses += 1;
            warning!("[Output] stream window lost ({}), creating a new one", self.window_losses);
            self.enter(Path::Still, "stream window lost");
            gpu_path::issue(RELEASE, self.epoch);
            self.own_size = (0, 0);
            self.window = None;
            self.size = (0, 0);
            self.window_retry = ms() + 1000;
        }
        if ms() < self.window_retry || self.window_losses > 5 { return false; }
        self.create_window(1280, 720);
        self.window.is_some()
    }
    fn create_window(&mut self, w: i32, h: i32) {
        match StreamWindow::new(w, h) {
            Ok(win) => {
                win.set_paused(self.paused);
                *gpu_path::TARGET.lock().unwrap() = Some(win.shared.clone());
                win.set_path(self.path);
                self.window = Some(win);
                self.flush();
            }
            Err(e) => {
                warning!("[Output] stream window not created: {e}");
                self.window_retry = ms() + 5000;
                self.window_losses += 1;
            }
        }
    }
    fn flush(&self) {
        if let Some(w) = &self.window { for s in w.take_log() { info!("[Output] {s}"); } }
        for s in gpu_path::take_log() { info!("[Output] {s}"); }
    }
}
/// A format or a device that will not come back, or the third failure
fn gone_for_good(code: i32, failures: u32) -> bool { code == gpu_path::E_FORMAT || gpu_path::DEVICE_LOST.contains(&code) || failures >= 3 }

#[cfg(test)]
mod tests {
    #[test]
    fn when_the_graphics_path_is_given_up() {
        for (code, n, off) in [(0x8000_4005_u32, 1, false), (0x8000_4005, 3, true), (0x887A_0005, 1, true), (0x887A_0007, 1, true), (0xA005_0003, 1, true), (0x887A_0001, 2, false)] { assert_eq!(super::gone_for_good(code as i32, n), off, "{code:X}"); }
    }
}
