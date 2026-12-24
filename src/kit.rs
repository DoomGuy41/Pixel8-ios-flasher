//! What we compiled for the phone (GitHub's `kit` job), inside this program: the kernel, UEFI, the small image's programs and drivers.
//! build.rs packs it, and refuses one made of other scripts than those this program was written after.
use crate::{num::*, stop::{At, R, other}};
use std::{collections::BTreeMap, path::Path, sync::OnceLock};

/// Files by path; None: a directory.
pub type Pack = BTreeMap<String, Option<Vec<u8>>>;

pub fn unpack(mut b: &[u8]) -> Option<Pack> {
    let mut out = Pack::new();
    while !b.is_empty() {
        let (n, size) = (le32(b.get(..12)?, 0) as usize, le64(b, 4));
        let name = String::from_utf8(b.get(12..12 + n)?.to_vec()).ok()?;
        let data = if size == u64::MAX { None } else { Some(b.get(12 + n..12 + n + size as usize)?.to_vec()) };
        b = &b[12 + n + data.as_ref().map_or(0, |d| d.len())..];
        out.insert(name, data);
    }
    Some(out)
}
pub fn pack(p: &Pack) -> Vec<u8> {
    let mut out = vec![];
    for (name, data) in p {
        out.extend((name.len() as u32).to_le_bytes());
        out.extend(data.as_ref().map_or(u64::MAX, |d| d.len() as u64).to_le_bytes());
        out.extend(name.as_bytes());
        out.extend(data.iter().flatten());
    }
    out
}
pub fn save(p: &Pack, path: &Path) -> R<()> {
    std::fs::write(path, pack(p)).at(path)
}
pub fn load(path: &Path) -> R<Pack> {
    unpack(&std::fs::read(path).at(path)?).ok_or_else(|| other(format!("{} is damaged", path.display())))
}

static PACKED: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/kit.bin"));
/// Was this program built with a kit? (without: a preview of the window, which installs nothing)
pub fn there() -> bool {
    !PACKED.is_empty()
}
fn all() -> &'static Pack {
    static KIT: OnceLock<Pack> = OnceLock::new();
    KIT.get_or_init(|| if there() { crate::codec::inflate(PACKED).ok().and_then(|b| unpack(&b)).expect("the program's own files are damaged") } else { Pack::new() })
}
pub fn get(name: &str) -> R<&'static [u8]> {
    all().get(name).and_then(|d| d.as_deref()).ok_or_else(|| other(format!("this program has no {name} in it")))
}
/// what is below a directory, without its name
pub fn below(dir: &str) -> impl Iterator<Item = (&'static str, &'static Option<Vec<u8>>)> {
    let dir = dir.to_string();
    all().iter().filter_map(move |(k, v)| k.strip_prefix(&dir).map(|k| (k, v)))
}
pub fn version() -> &'static str {
    get("version").ok().and_then(|v| std::str::from_utf8(v).ok()).unwrap_or("").trim()
}
