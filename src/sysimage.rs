//! The system volume from the IPSW's three images, without unpacking anything; and iOS' shared cache made ready for it.
use crate::{aea::mac, apfs::{Data, Files, LNK, REG, What, kind}, jobs::{self, Jobs}, kit, mkapfs::{self, Body, Content, Item, Out}, pac, plist::{self, Dict, Value}, small::{self, Bytes},
    stop::{At, Progress, R, fail, other}};
use std::{collections::{BTreeMap, HashMap}, path::{Path, PathBuf}, sync::Arc};

pub const CACHE: &str = "System/Library/Caches/com.apple.dyld/";
const DATA_AT: u64 = 16384; // the block the files' data starts at: past the checkpoints of a volume of any size here

/// A file of iOS; a program is rewritten as it is read (pac.rs).
struct Theirs(Arc<Data>);
impl Content for Theirs {
    fn size(&self) -> u64 {
        self.0.size
    }
    fn read(&self) -> R<Vec<u8>> {
        let mut data = self.0.read()?;
        pac::program(&mut data)?;
        Ok(data)
    }
}
struct OnDisk(PathBuf, u64);
impl Content for OnDisk {
    fn size(&self) -> u64 {
        self.1
    }
    fn read(&self) -> R<Vec<u8>> {
        std::fs::read(&self.0).at(&self.0)
    }
}

enum Thing {
    Dir,
    Link(String),
    File(u32, Arc<Data>),
    Ours(u32, Vec<u8>),
    Cache(PathBuf),
}

/// {path: what is there}
fn tree(root: &Files, os: &Files, app: &Files, jobs: &Jobs, cache: &Path, id: Option<&str>) -> R<BTreeMap<String, Thing>> {
    fn put(t: &mut BTreeMap<String, Thing>, path: &str, what: Thing) {
        let mut above = path;
        while let Some((p, _)) = above.rsplit_once('/') {
            if t.contains_key(p) {
                break;
            }
            t.insert(p.into(), Thing::Dir);
            above = p;
        }
        t.insert(path.into(), what);
    }
    let mut t = BTreeMap::new();
    let cache_dir = format!("System/Cryptexes/OS/{}", CACHE.trim_end_matches('/'));
    for d in ["dev", "hakios", "private/var", "private/preboot", "private/etc", "private/tmp", "System/Library", "sbin", "usr/lib", &cache_dir] {
        put(&mut t, d, Thing::Dir);
    }
    const STAGED: &str = "private/var/staged_system_apps/"; // Apple's applications that are put in place at the first start
    let (mut files, mut links, mut languages, mut here) = (BTreeMap::new(), vec![], vec![], HashMap::new());
    root.walk(&mut |path, _, node| {
        here.insert(path.to_string(), node.mode);
        if let What::Link(to) = &node.what {
            links.push((path.to_string(), to.clone()));
            return Ok(());
        }
        let place = match path.strip_prefix(STAGED) {
            Some(p) => format!("Applications/{p}"),
            None if path.starts_with("private/var/") => return Ok(()),
            None => path.to_string(),
        };
        match &node.what {
            What::File(d) if !place.starts_with("Applications/Setup.app/") => drop(files.insert(place, (node.mode, d.clone()))),
            What::Other if kind(node.mode) == crate::apfs::DIR && place.ends_with(".lproj") => languages.push(place),
            _ => {}
        }
        Ok(())
    })?;
    let under_link = |path: &str| {
        let mut p = path;
        while let Some((above, _)) = p.rsplit_once('/') {
            if here.get(above).is_some_and(|&m| kind(m) == LNK) {
                return true;
            }
            p = above;
        }
        false
    };
    os.walk(&mut |path, _, node| {
        if let What::File(d) = &node.what && !path.starts_with(CACHE) {
            files.insert(format!("System/Cryptexes/OS/{path}"), (node.mode, d.clone()));
            if !here.contains_key(path) && !under_link(path) && [&b"\xcf\xfa\xed\xfe"[..], b"\xca\xfe\xba\xbe"].contains(&&d.head(4)?[..]) {
                files.insert(path.to_string(), (node.mode, d.clone()));
            }
        }
        Ok(())
    })?;
    app.walk(&mut |path, _, node| {
        if let What::File(d) = &node.what {
            files.insert(format!("System/Cryptexes/App/{path}"), (node.mode, d.clone()));
        }
        Ok(())
    })?;
    files.iter().for_each(|(path, (mode, d))| put(&mut t, path, Thing::File(*mode, d.clone())));
    for path in languages {
        if !t.contains_key(&path) && path.rsplit_once('/').is_some_and(|p| t.contains_key(p.0)) {
            t.insert(path, Thing::Dir);
        }
    }
    let read = |t: &BTreeMap<String, Thing>, path: &str| match t.get(path) {
        Some(Thing::File(_, d)) => plist::read(&d.read()?),
        _ => fail(format!("this iOS has no {path}")),
    };
    // AV1 out of the lists of what plays: the Pixel 8 has no such decoder in iOS' reach
    let lists: Vec<String> = t.keys().filter(|p| p.starts_with("System/Library/Frameworks/MediaToolbox.framework/") && p.ends_with("/MediaValidator.plist") && p.matches('/').count() == 5).cloned().collect();
    for path in lists {
        let mut rules = read(&t, &path)?;
        let d = rules.dict_mut().ok_or_else(|| other(format!("{path} cannot be read")))?;
        let av1 = |v: &Value| [Some("av01"), Some("dav1")].contains(&v.text());
        let mut had = false;
        if let Some(p) = d.get_mut("VideoCodecProfiles").and_then(|p| p.dict_mut()) {
            had = ["av01", "dav1"].iter().filter(|c| p.remove(**c).is_some()).count() > 0;
        }
        if let Some(Value::List(v)) = d.get_mut("vide") && (had || v.iter().any(av1)) {
            v.retain(|c| !av1(c));
            had = true;
        }
        if had {
            t.insert(path, Thing::Ours(0o644, plist::binary(&rules)));
        }
    }
    let id = match id {
        Some(id) => id.to_uppercase(),
        None => {
            let mut b: [u8; 16] = crate::keys::random()?;
            (b[6], b[8]) = (b[6] & 15 | 0x40, b[8] & 63 | 0x80);
            let h: String = b.iter().map(|b| format!("{b:02X}")).collect();
            format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])
        }
    };
    put(&mut t, "System/Library/CoreServices/HakiosImageID", Thing::Ours(0o644, format!("{id}\n").into_bytes()));
    let launchd = t.remove("sbin/launchd").ok_or_else(|| other("this iOS has no launchd"))?;
    t.insert("sbin/launchd.darwin".into(), launchd);
    t.insert("sbin/launchd".into(), Thing::Ours(0o755, kit::get("boot/stage0")?.to_vec()));
    for (path, to) in links {
        if !t.contains_key(&path) && !path.starts_with("System/Library/LaunchDaemons") {
            put(&mut t, &path, Thing::Link(to));
        }
    }
    for (path, to) in [("System/Library/Audio/Plug-Ins/HAL/HakiosAudio.driver", "/hakios/lib/HakiosAudio.driver"), ("System/Library/Extensions/HakiosMetal.bundle", "/hakios/lib/HakiosMetal.bundle")] {
        if !t.contains_key(path) {
            put(&mut t, path, Thing::Link(to.into()));
        }
    }
    // launchd's jobs are ours
    for gone in ["System/Library/NanoLaunchDaemons", "System/Library/LaunchAngels", "System/Library/LaunchDaemons", jobs::LIST] {
        t.retain(|p, _| !p.strip_prefix(gone).is_some_and(|r| r.is_empty() || r.starts_with('/')));
    }
    jobs.files.iter().for_each(|(path, data)| put(&mut t, path, Thing::Ours(0o644, data.clone())));
    put(&mut t, jobs::LIST, Thing::Ours(0o644, jobs.list.clone()));
    // a first wallpaper drawn for any screen
    let path = "Library/Wallpaper/DefaultWallpapers~iphone.plist";
    let mut walls = read(&t, path)?;
    let stripe = Dict::from([("wallpaperIdentifier".into(), Value::Int(7370)), ("collectionIdentifier".into(), "2939274C-F444-4AA8-806E-6E3FAFBA79B1".into())]);
    walls.dict_mut().ok_or_else(|| other("no wallpapers"))?.insert("default".into(), Value::Dict(stripe));
    t.insert(path.into(), Thing::Ours(0o644, plist::xml(&walls)?));
    for e in std::fs::read_dir(cache).at(cache)? {
        let p = e.at(cache)?.path();
        put(&mut t, &format!("{cache_dir}/{}", p.file_name().unwrap().to_string_lossy()), Thing::Cache(p));
    }
    let plain = CACHE.trim_end_matches('/');
    if !t.contains_key(plain) {
        put(&mut t, plain, Thing::Link(format!("../../Cryptexes/OS/{plain}")));
    }
    Ok(t)
}

/// Everything is root's; set-user-id bits go.
#[allow(clippy::too_many_arguments)]
pub fn write(root: &Files, os: &Files, app: &Files, jobs: &Jobs, cache: &Path, id: Option<&str>, out: &mut dyn Out, progress: Progress) -> R<()> {
    let mut top = small::directory();
    for (path, what) in tree(root, os, app, jobs, cache, id)? {
        let file = |mode: u32, c: Box<dyn Content>| Item { mode: REG | mode & 0o1777, body: Body::File(c) };
        small::insert(&mut top, &path, match what {
            Thing::Dir => small::directory(),
            Thing::Link(to) => small::link(&to),
            Thing::File(mode, d) => file(mode, Box::new(Theirs(d))),
            Thing::Ours(mode, d) => file(mode, Box::new(Bytes(d, true))),
            Thing::Cache(p) => {
                let size = std::fs::metadata(&p).at(&p)?.len();
                file(0o644, Box::new(OnDisk(p, size)))
            }
        })?;
    }
    mkapfs::write(&top, "System", "system26-full.apfs", 1683900000, Some(DATA_AT), out, progress)?;
    Ok(())
}

/// The shared cache's files out of the image into `out`, rewritten there; and corecrypto's checksum of its own code made right (launchd
/// runs its self-test at boot, and stops if it fails).
pub fn cache(os: &Files, out: &Path, progress: Progress) -> R<()> {
    std::fs::create_dir_all(out).at(out)?;
    let mut files = vec![];
    os.walk(&mut |path, _, node| {
        if let (Some(name), What::File(d)) = (path.strip_prefix(CACHE), &node.what) && name.starts_with("dyld_shared_cache_arm64e") && ![".symbols", ".atlas", ".map"].iter().any(|e| name.ends_with(e)) {
            files.push((out.join(name), d.clone()));
        }
        Ok(())
    })?;
    let (total, mut done) = (files.iter().map(|f| f.1.size).sum::<u64>(), 0);
    for (path, d) in &files {
        std::fs::write(path, d.read()?).at(path)?;
        done += d.size;
        progress(done, 2 * total)?;
    }
    let paths: Vec<PathBuf> = files.into_iter().map(|f| f.0).collect();
    let mut c = pac::Cache::open(&paths)?;
    let sum = |c: &pac::Cache| c.corecrypto().map(|(text, stored)| (mac(&[0], &[text]), stored.to_vec())).ok_or_else(|| other("no corecrypto in this iOS' shared cache"));
    let (before, stored) = sum(&c)?;
    if before[..] != stored[..] {
        return fail("corecrypto's checksum is not worked out as in the version this was made for");
    }
    c.strip();
    progress(total + total / 2, 2 * total)?;
    let now = sum(&c)?.0;
    c.replace(&stored, &now)?;
    c.resign()?;
    progress(2 * total, 2 * total)
}
