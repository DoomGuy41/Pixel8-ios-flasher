//! The small image /hakios, which lies in memory while iOS runs: our programs, launchd's list, the phone's firmware, and what is one
//! user's own (language, time zone, keys).
use crate::{apfs::{DIR, Files, LNK, REG, What, kind}, jobs, keys, kit::{self, Pack}, mkapfs::{Body, Content, Item}, plist::{self, Dict, Value}, stop::{R, fail, other}};
use std::collections::BTreeMap;

pub const BUILD: &str = "23G90";

fn applications(root: &Files) -> R<Vec<String>> {
    let mut names = std::collections::BTreeSet::new();
    for base in ["Applications", "private/var/staged_system_apps"] {
        for app in root.names(base).filter(|a| a.ends_with(".app")) {
            let path = format!("{base}/{app}/Info.plist");
            if root.file(&path).is_none() {
                continue;
            }
            let info = plist::read(&root.read(&path)?)?;
            let hidden = info.get("SBAppTags").is_some_and(|t| t.list().iter().any(|t| t.text() == Some("hidden")));
            if let Some(name) = info.say("CFBundleExecutable").filter(|n| !hidden && !n.is_empty() && !n.contains(' ')) {
                names.insert(name.to_string());
            }
        }
    }
    if names.is_empty() { fail("no applications in this iOS") } else { Ok(names.into_iter().collect()) }
}

/// What is the same for every user of this iOS and phone model.
pub fn build(root: &Files, jobs: &jobs::Jobs, firmware: &Pack, var_template: &[u8]) -> R<Pack> {
    let mut t: Pack = kit::below("tree/").map(|(k, v)| (k.to_string(), v.clone())).collect();
    let version = plist::read(&root.read("System/Library/CoreServices/SystemVersion.plist")?)?;
    let (number, build) = (version.say("ProductVersion").unwrap_or("?"), version.say("ProductBuildVersion").unwrap_or("?"));
    if build != BUILD {
        return fail(format!("iOS {number} ({build}): only 26.6.2 ({BUILD}) works"));
    }
    let mut put = |path: String, data: Vec<u8>| t.insert(path, Some(data));
    for name in root.names("System/Library/xpc") {
        let path = format!("System/Library/xpc/{name}");
        if root.file(&path).is_some() {
            put(format!("xpc/{name}"), root.read(&path)?);
        }
    }
    put("xpc/launchd.plist".into(), jobs.shown.clone());
    let media = "System/Library/Frameworks/MediaToolbox.framework/D83";
    for name in root.names(media).filter(|n| n.ends_with(".plist")) {
        put(format!("media/D83/{name}"), root.read(&format!("{media}/{name}"))?);
    }
    put("etc/motd".into(), format!("Darwin with iOS {number} {build} user space, HakiOS\n").into_bytes());
    let conf = String::from_utf8_lossy(kit::get("tree/etc/inject.conf")?).into_owned();
    let (apps, mut text) = (applications(root)?.join(" "), String::new());
    for line in conf.lines() {
        let mut w: Vec<&str> = line.split_whitespace().filter(|&w| w != "@apps").collect();
        if line.split_whitespace().any(|w| w == "@apps") {
            w.push(&apps);
        }
        text += &(w.join(" ") + "\n");
    }
    if text.len() >= 4096 {
        return fail("inject.conf is longer than the kernel takes");
    }
    put("etc/inject.conf".into(), text.into_bytes());
    put("etc/var-apfs.tmpl".into(), var_template.to_vec());
    for (name, data) in firmware {
        put(format!("fw/{name}"), data.clone().unwrap_or_default());
    }
    t.insert("LaunchDaemons".into(), None);
    Ok(t)
}

/// The biggest empty data volume of the kit that fits so many blocks.
pub fn empty_var(room: u64) -> R<&'static [u8]> {
    let best = kit::below("var/").filter_map(|(k, v)| Some((k.parse::<u64>().ok()?, v.as_deref()?))).filter(|(n, _)| *n <= room).max_by_key(|(n, _)| *n);
    best.map(|b| b.1).ok_or_else(|| other("this phone's storage is too small"))
}

/// iOS' own template of /private/var, with its owners and modes, and directories only a running iOS makes
pub fn skeleton(root: &Files) -> R<String> {
    const MORE: [(&str, u32, u32); 15] = [("db/uuidtext", 0o755, 272), ("db/diagnostics/timesync", 0o755, 272), ("containers", 0o755, 0), ("containers/Data", 0o755, 0), ("containers/Shared", 0o755, 0),
        ("containers/Bundle", 0o755, 0), ("mobile/Containers", 0o755, 501), ("mobile/Containers/Data", 0o755, 501), ("mobile/Containers/Shared", 0o755, 501), ("mobile/Library/Caches", 0o755, 501),
        ("mobile/Library/Preferences", 0o755, 501), ("mobile/Library/Logs", 0o755, 501), ("root/Library/Caches", 0o700, 0), ("root/Library/Preferences", 0o700, 0), ("root/Library/Logs", 0o700, 0)];
    let (mut dirs, mut links) = (BTreeMap::new(), String::new());
    root.walk(&mut |path, _, node| {
        if path.starts_with("private/var") && !path.starts_with("private/var/staged_system_apps") && !path.starts_with("private/var/MobileAsset/") {
            match (&node.what, kind(node.mode)) {
                (What::Link(to), _) => links += &format!("l\t{to}\t/{path}\n"),
                (_, DIR) => drop(dirs.insert(format!("/{path}"), (node.mode & 0o7777, node.uid, node.gid))),
                _ => {}
            }
        }
        Ok(())
    })?;
    for (path, mode, id) in MORE {
        dirs.entry(format!("/private/var/{path}")).or_insert((mode, id, id));
    }
    dirs.remove("/private/var");
    Ok(dirs.iter().map(|(p, (m, u, g))| format!("d\t{m:o}\t{u}\t{g}\t{p}\n")).collect::<String>() + &links + "l\t/usr/share/zoneinfo\t/private/var/db/timezone/zoneinfo\n")
}

/// What is one user's: their time zone, language and region, and keys.
pub fn personal(t: &mut Pack, skeleton: &str, zone: &str, language: &(Vec<String>, String), keys: &keys::Keys) -> R<()> {
    let mut out = String::new();
    for line in skeleton.lines() {
        out += &if line == "l\t/usr/share/zoneinfo\t/private/var/db/timezone/zoneinfo" {
            "l\t/usr/share/zoneinfo.default\t/private/var/db/timezone/zoneinfo".to_string()
        } else if line.starts_with("l\t/var/db/timezone/zoneinfo/") && line.ends_with("\t/private/var/db/timezone/localtime") {
            format!("l\t/var/db/timezone/zoneinfo/{zone}\t/private/var/db/timezone/localtime")
        } else {
            line.to_string()
        };
        out.push('\n');
    }
    let prefs = Value::Dict(Dict::from([("AppleLanguages".into(), Value::List(language.0.iter().map(|l| l.as_str().into()).collect())), ("AppleLocale".into(), language.1.as_str().into())]));
    let file = |mode: u32, id: u32, path: &str| format!("f\t{mode:o}\t{id}\t{id}\t/private/var/{path}\t/var/{path}\n");
    let dir = |mode: u32, id: u32, path: &str| format!("d\t{mode:o}\t{id}\t{id}\t/private/var/{path}\n");
    let m = "mobile/Library/Preferences";
    out += &(dir(0o755, 0, "root/Library/Preferences/ByHost") + &dir(0o755, 501, &format!("{m}/ByHost")));
    for n in ["assistant.support", "coremedia", "frontboard", "keyboard.preferences", "migration", "purplebuddy", "springboard", "VideoProcessing"] {
        out += &file(0o644, 501, &format!("{m}/com.apple.{n}.plist"));
    }
    out += &(dir(0o700, 501, "mobile/tmp") + &dir(0o1777, 0, "db/hakios-metal-cache"));
    out += &(file(0o600, 501, &format!("{m}/com.apple.imdsmsrecordstore.plist")) + &file(0o600, 501, &format!("{m}/ByHost/com.apple.imdsmsrecordstore..plist")));
    out += &(dir(0o700, 0, "keybags") + &file(0o600, 0, "keybags/persona.kb"));
    let ff = "preferences/FeatureFlags";
    out += &(dir(0o755, 0, ff) + &dir(0o755, 0, &format!("{ff}/Domain")));
    let flags = format!("var/{ff}/Domain/");
    t.keys().filter_map(|k| k.strip_prefix(&flags)).for_each(|n| out += &file(0o644, 0, &format!("{ff}/Domain/{n}")));
    out += &(file(0o644, 0, "hakios-store.conf") + &dir(0o755, 501, "mobile/Library/CoreDuet") + &dir(0o755, 501, "mobile/Library/CoreDuet/Knowledge"));
    for (home, id) in [("mobile", 501), ("root", 0)] {
        let path = format!("{home}/Library/Preferences/.GlobalPreferences.plist");
        t.insert(format!("var/{path}"), Some(plist::binary(&prefs)));
        out += &file(0o600, id, &path);
    }
    for line in out.lines().filter(|l| l.starts_with("f\t")) {
        let from = line.rsplit('\t').next().unwrap().trim_start_matches('/');
        if !matches!(t.get(from), Some(Some(_))) {
            return fail(format!("this program has no {from} in it"));
        }
    }
    t.insert("etc/var.skel".into(), Some(out.into_bytes()));
    t.insert("etc/ssh/authorized_keys".into(), Some(keys.authorized.clone()));
    t.insert("etc/ssh/dropbear_ed25519_host_key".into(), Some(keys.host.clone()));
    Ok(())
}

pub struct Bytes(pub Vec<u8>, pub bool);
impl Content for Bytes {
    fn size(&self) -> u64 {
        self.0.len() as u64
    }
    fn read(&self) -> R<Vec<u8>> {
        Ok(self.0.clone())
    }
    fn pack(&self) -> bool {
        self.1
    }
}

/// Puts an item in its place, with the directories above it.
pub fn insert(top: &mut Item, path: &str, item: Item) -> R<()> {
    let (above, name) = path.rsplit_once('/').unwrap_or(("", path));
    let mut at = top;
    for part in above.split('/').filter(|p| !p.is_empty()) {
        let Body::Dir(c) = &mut at.body else { return fail(format!("{path}: not in a directory")) };
        at = c.entry(part.into()).or_insert_with(directory);
    }
    let Body::Dir(c) = &mut at.body else { return fail(format!("{path}: not in a directory")) };
    match c.get_mut(name) {
        Some(old) if matches!((&old.body, &item.body), (Body::Dir(_), Body::Dir(_))) => old.mode = item.mode,
        _ => drop(c.insert(name.into(), item)),
    }
    Ok(())
}
pub fn directory() -> Item {
    Item { mode: DIR | 0o755, body: Body::Dir(BTreeMap::new()) }
}
pub fn link(to: &str) -> Item {
    Item { mode: LNK | 0o755, body: Body::Link(to.into()) }
}

/// The tree with its modes: programs can be run, keys are the system's alone.
pub fn tree(t: Pack) -> R<Item> {
    let mut top = directory();
    for (path, data) in t {
        let item = match data {
            None => directory(),
            Some(d) => {
                let mode = if path.starts_with("etc/ssh/") { 0o600 } else if d.starts_with(b"\xcf\xfa\xed\xfe") || path == "etc/rc" { 0o755 } else { 0o644 };
                let plain = path.starts_with("fw/");
                Item { mode: REG | mode, body: Body::File(Box::new(Bytes(d, !plain))) }
            }
        };
        insert(&mut top, &path, item)?;
    }
    insert(&mut top, "etc/ssh", Item { mode: DIR | 0o700, body: Body::Dir(BTreeMap::new()) })?;
    Ok(top)
}
