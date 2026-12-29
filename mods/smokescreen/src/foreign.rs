//! Mods in .NET without a fixed reference: `Foreign.cs` in the loader looks up their members, here only numbers travel.
//! A mod that has moved to Rust has no such members. It hides its objects itself (`common::stream`) and may put a
//! `Func<string, bool>` under the AppDomain key "<Namespace>.Ask", which gets the same questions as "Type.Method".
use il2::prelude::*;
use il2::thunk;

pub fn loaded(assembly: &str) -> bool { thunk!("call|UnknownsSmokescreen.Foreign|Loaded" => bool, Str::new(assembly) => Str) }
pub fn has_type(name: &str) -> bool { thunk!("call|UnknownsSmokescreen.Foreign|HasType" => bool, Str::new(name) => Str) }
/// Does the mod answer questions itself (moved to Rust, hides its objects itself)?
pub fn answers(namespace: &str) -> bool { thunk!("call|UnknownsSmokescreen.Foreign|Answers" => bool, Str::new(namespace) => Str) }
/// Number of a static field, None when it is missing.
pub fn field(kind: &str, name: &str) -> Option<i32> { let i = thunk!("call|UnknownsSmokescreen.Foreign|Field" => i32, Str::new(kind) => Str, Str::new(name) => Str); (i >= 0).then_some(i) }
/// The game objects and components in the values of these fields: an object, a component, a list, the values of a dictionary, or an
/// effect object with such fields. Pointers of the game.
pub fn values(fields: &[i32]) -> Vec<Obj> {
    let mut v: Vec<Obj> = Vec::with_capacity(256);
    loop {
        let n = thunk!("call|UnknownsSmokescreen.Foreign|Values" => i32, fields.as_ptr() as i32 => i32, fields.len() as i32 => i32, v.as_mut_ptr() as i32 => i32, v.capacity() as i32 => i32) as usize;
        if n <= v.capacity() { unsafe { v.set_len(n) }; return v; }
        v.reserve(n);
    }
}

/// A static question of another mod without arguments: "am I the ...?"
pub struct Ask { kind: &'static str, method: &'static str, at: MainCell<Cell<i32>> }
impl Ask {
    pub const fn new(kind: &'static str, method: &'static str) -> Self { Ask { kind, method, at: MainCell::new(Cell::new(i32::MIN)) } }
    fn at(&self) -> i32 {
        if self.at.get() == i32::MIN { self.at.set(thunk!("call|UnknownsSmokescreen.Foreign|Ask" => i32, Str::new(self.kind) => Str, Str::new(self.method) => Str)); }
        self.at.get()
    }
    pub fn name(&self) -> String { format!("{}.{}", self.kind.split_once('.').map_or(self.kind, |k| k.1), self.method) }
    /// Unknown's Collection in this DLL answers without a way through .NET.
    fn ours(&self) -> Option<&'static str> { self.kind.strip_prefix("UnknownsCollection.").filter(|_| common::collection::here()) }
    pub fn known(&self) -> bool { self.ours().is_some() || self.at() >= 0 }
    /// Unknown, or it throws: as if the local player had the role.
    pub fn yes(&self) -> bool { if let Some(kind) = self.ours() { return common::collection::ask(kind, self.method); } let i = self.at(); i < 0 || thunk!("call|UnknownsSmokescreen.Foreign|Answer" => bool, i => i32) }
}
/// Is Forgotten Fixes there? Asked once.
pub fn forgotten_fixes() -> bool {
    static KNOWN: MainCell<Cell<Option<bool>>> = MainCell::new(Cell::new(None));
    KNOWN.get().unwrap_or_else(|| { let there = loaded("UsefulTORStuff"); KNOWN.set(Some(there)); there })
}
