//! What the public pass asks of the same objects in every frame: texts, and children with their names.
use crate::raw::{self, key, Map};
use game::*;
use il2::prelude::*;
use std::rc::Rc;

/// `text.text`
pub fn text(t: TMP_Text) -> Str { if t.m_IsTextBackingStringDirty() { t.text() } else { t.m_text() } }

#[derive(Clone)]
pub struct Kid { pub t: Gc<Transform>, pub name: Rc<str>, since: i32 }
struct Family { parent: Gc<Transform>, kids: Rc<Vec<Kid>>, checked: i32 }
static CACHE: MainCell<RefCell<Option<Map<Family>>>> = MainCell::new(RefCell::new(None));
pub fn clear() { *CACHE.borrow_mut() = None; }

/// The direct children of a living object as they are now. The name of a new child is read at once, in each of its first eight
/// frames (a copy often gets its name late), and then every eighth frame.
pub fn kids(t: Transform) -> Rc<Vec<Kid>> {
    let mut cache = CACHE.borrow_mut();
    let cache = cache.get_or_insert_with(Map::default);
    if cache.len() > 512 { cache.clear(); }
    let f = cache.entry(key(t)).or_insert_with(|| Family { parent: Gc::new(t), kids: Rc::new(Vec::new()), checked: -1 });
    let (frame, n) = (crate::runner::frame(), raw::child_count(*f.parent) as usize);
    let again = frame != f.checked;
    f.checked = frame;
    let kids = Rc::make_mut(&mut f.kids);
    for i in 0..n {
        let c = raw::child(t, i as i32);
        match kids.get_mut(i) {
            Some(k) if k.t.same(c) => if again && (frame - k.since < 8 || (frame - k.since) & 7 == 0) { let s = c.name(); if !s.is(&k.name) { k.name = s.to_string().into(); } },
            old => { let k = Kid { t: Gc::new(c), name: c.name().to_string().into(), since: frame }; match old { Some(o) => *o = k, None => kids.push(k) } }
        }
    }
    kids.truncate(n);
    f.kids.clone()
}
/// Names of the direct children of a template.
pub fn names_of(t: Transform) -> std::collections::HashSet<String> { (0..raw::child_count(t)).map(|i| raw::child(t, i).name().to_string()).collect() }
