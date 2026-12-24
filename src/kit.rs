//! What we compiled for the phone, the kit: the kernel with its drivers, UEFI, the small image's programs and libraries. It is published
//! beside the port's sources and fetched from there, so a new kernel needs no new program.
use crate::{aea::sha256, num::*, source::{self, Source}, stop::{At, Progress, R, Stop, fail, other}};
use std::{collections::BTreeMap, path::Path, sync::RwLock};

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

/// Where the current one is: a branch of the port's own repository. compile/publish.py puts it there.
const PLACE: &str = "https://raw.githubusercontent.com/DoomGuy41/HAKIOS-Pixel8/prebuilt/";
/// What this program knows how to put together. publish.py counts it up when that changes.
const FORMAT: u64 = 1;

static KIT: RwLock<Option<&'static Pack>> = RwLock::new(None);

/// Fetches the current kit into `folder`, unless it is there, and uses it from then on. `own`: a file to use instead.
pub fn bring(folder: &Path, own: Option<&Path>, progress: Progress) -> R<()> {
    if let Some(f) = own {
        return start(&std::fs::read(f).at(f)?);
    }
    let path = folder.join("kit.bin");
    let have = std::fs::read(&path).ok();
    let list = match source::fetch(&format!("{PLACE}kit.json")) {
        Ok(l) => l,
        // (no connection: the one from last time will do, if it is whole)
        Err(e) => return have.and_then(|h| start(&h).ok()).ok_or(e),
    };
    let list: serde_json::Value = serde_json::from_slice(&list).map_err(other)?;
    if list["format"].as_u64() != Some(FORMAT) {
        return Err(Stop::new("e_update"));
    }
    let (Some(file), Some(sum)) = (list["file"].as_str(), list["sha256"].as_str()) else { return fail("kit.json is damaged") };
    let right = |b: &[u8]| sha256(b).iter().map(|b| format!("{b:02x}")).collect::<String>() == sum;
    if let Some(h) = have.filter(|h| right(h)) {
        return start(&h);
    }
    let s = Source::open(&format!("{PLACE}{file}"))?;
    if s.size > 1 << 30 {
        return fail("kit.json is damaged");
    }
    let (mut stream, mut data) = (s.stream(0, s.size)?, vec![0; s.size as usize]);
    let mut done = 0;
    for c in data.chunks_mut(1 << 18) {
        stream.fill(c)?;
        done += c.len() as u64;
        progress(done, s.size)?;
    }
    if !right(&data) {
        return fail(format!("{file} arrived damaged"));
    }
    std::fs::write(&path, &data).at(&path)?;
    start(&data)
}
fn start(packed: &[u8]) -> R<()> {
    let new = crate::codec::inflate(packed).ok().and_then(|b| unpack(&b)).ok_or_else(|| other("the kit is damaged"))?;
    let mut now = KIT.write().unwrap();
    if now.is_none_or(|k| k.get("version") != new.get("version")) {
        *now = Some(Box::leak(Box::new(new))); // (used until the program ends)
    }
    Ok(())
}
fn all() -> &'static Pack {
    static NONE: Pack = Pack::new();
    KIT.read().unwrap().unwrap_or(&NONE)
}
pub fn get(name: &str) -> R<&'static [u8]> {
    all().get(name).and_then(|d| d.as_deref()).ok_or_else(|| other(format!("the kit has no {name}")))
}
/// what is below a directory, without its name
pub fn below(dir: &str) -> impl Iterator<Item = (&'static str, &'static Option<Vec<u8>>)> {
    let dir = dir.to_string();
    all().iter().filter_map(move |(k, v)| k.strip_prefix(&dir).map(|k| (k, v)))
}
pub fn version() -> &'static str {
    get("version").ok().and_then(|v| std::str::from_utf8(v).ok()).unwrap_or("").trim()
}
/// a name for the state of these files (a name that ends in /: of all below it): a step that uses them is done again when they change
pub fn mark(names: &[&str]) -> String {
    let mut p = Pack::new();
    for (k, v) in all().iter().filter(|(k, _)| names.iter().any(|n| k == n || n.ends_with('/') && k.starts_with(n))) {
        p.insert(k.clone(), v.clone());
    }
    sha256(&pack(&p)).iter().take(8).map(|b| format!("{b:02x}")).collect()
}
