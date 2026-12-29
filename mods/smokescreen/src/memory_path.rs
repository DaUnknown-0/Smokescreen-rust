//! Second path, through main memory and independent of the graphics API: the main thread shrinks the picture (at most 960x540), reads it
//! back at most 15 times a second and hands it to the window. Reading back waits for the graphics card, hence small and seldom.
use crate::raw::ms;
use crate::stream_window::StreamWindow;
use game::*;
use il2::prelude::*;

const INTERVAL: i64 = 66;
#[derive(Default)]
pub struct MemoryPath { small: Gc<RenderTexture>, cpu: Gc<Texture2D>, buffer: Vec<u8>, next: i64, size: (i32, i32) }

fn fit(w: i32, h: i32) -> (i32, i32) { let k = (960.0 / w as f32).min(540.0 / h as f32).min(1.0); (((w as f32 * k) as i32).max(16), ((h as f32 * k) as i32).max(16)) }
/// RGBA to BGRA, alpha full. The rows stay bottom first, as Windows expects them.
fn convert(from: &[u32], to: &mut Vec<u8>) {
    to.clear();
    to.reserve_exact(from.len() * 4);
    for p in from { to.extend_from_slice(&(0xFF00_0000 | (p & 0xFF) << 16 | p & 0xFF00 | p >> 16 & 0xFF).to_le_bytes()); }
}

impl MemoryPath {
    pub fn tick(&mut self, source: RenderTexture, w: i32, h: i32, window: &StreamWindow) {
        if ms() < self.next { return; }
        self.next = ms() + INTERVAL;
        let size = fit(w, h);
        if !self.small.alive() || !self.cpu.alive() || size != self.size { self.build(size); }
        if !self.small.IsCreated() && !self.small.Create() { panic!("RenderTexture.Create failed"); }
        let before = RenderTexture::active();
        let read = guard(|| {
            Graphics::Blit(source, *self.small);
            RenderTexture::set_active(*self.small);
            self.cpu.ReadPixels_Rect_Int32_Int32_Boolean(Rect::new(0.0, 0.0, size.0 as f32, size.1 as f32), 0, 0, false);
        });
        RenderTexture::set_active(before);
        if let Err(e) = read { panic!("{e}"); }
        let n = (size.0 * size.1) as usize;
        let (data, bytes) = (self.cpu.GetWritableImageData(0) as *const u32, self.cpu.GetRawImageDataSize() as usize);
        if data.is_null() || bytes < n * 4 { panic!("pixel memory invalid ({bytes} < {})", n * 4); }
        convert(unsafe { core::slice::from_raw_parts(data, n) }, &mut self.buffer);
        self.buffer = window.submit(core::mem::take(&mut self.buffer), size.0, size.1);
    }
    fn build(&mut self, size: (i32, i32)) {
        self.free();
        let t = RenderTexture::new_Int32_Int32_Int32_RenderTextureFormat(size.0, size.1, 0, RenderTextureFormat::ARGB32);
        t.set_hideFlags(HideFlags::HideAndDontSave);
        self.small = t.into();
        let c = Texture2D::new_Int32_Int32_TextureFormat_Boolean(size.0, size.1, TextureFormat::RGBA32, false);
        c.set_hideFlags(HideFlags::HideAndDontSave);
        self.cpu = c.into();
        self.size = size;
    }
    pub fn free(&mut self) {
        if self.small.alive() { self.small.Release(); UObject::Destroy(*self.small); }
        if self.cpu.alive() { UObject::Destroy(*self.cpu); }
        self.small = Gc::default();
        self.cpu = Gc::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn colours_and_size() {
        let mut v = vec![9; 3];
        convert(&[0x11223344, 0x00FF0001], &mut v);
        assert_eq!(v, [0x22, 0x33, 0x44, 0xFF, 0xFF, 0x00, 0x01, 0xFF]);
        assert_eq!([fit(1920, 1080), fit(800, 600), fit(640, 360), fit(4000, 20)], [(960, 540), (720, 540), (640, 360), (960, 16)]);
    }
}
