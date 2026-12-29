//! Log lines of the mask. The same warning is not written in every frame.
use il2::prelude::*;
pub fn info(s: &str) { info!("[Maske] {s}"); }
pub fn warn(s: &str) {
    static LAST: MainCell<RefCell<(String, u32)>> = MainCell::new(RefCell::new((String::new(), 0)));
    let mut last = LAST.borrow_mut();
    if last.0 != s { *last = (s.to_string(), 0); } else {
        last.1 += 1;
        if last.1 % 600 == 0 { warning!("[Maske] {s} (x{})", last.1); }
        return;
    }
    warning!("[Maske] {s}");
}
