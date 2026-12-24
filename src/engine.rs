//! The installation's files, step by step. A step that is done is not done again: its result is in the work folder. Nothing here writes to
//! the phone: that is fastboot.rs.
use crate::{aea, apfs::Files, bootimg, firmware, identity, jobs, keys, kit, languages, mkapfs, plist, small, source::{self, Source}, stop::{At, Progress, R, Stop, other}, sysimage, userdata, zip::Zip};
use std::{cell::OnceCell, collections::BTreeMap, fs, path::{Path, PathBuf}, time::{SystemTime, UNIX_EPOCH}};

pub const IOS_URL: &str = "https://updates.cdn-apple.com/2026SummerFCS/dbf69af4-cc4b-4533-894c-6991b6306d65/iPhone16,1_26.6.2_23G90_Restore.ipsw";
const MODEL: &str = "iPhone16,1";
pub const SYSTEM_BLOCKS: u64 = 2900229; // of userdata, before /private/var (and the table's copy after it)
pub const ROOM: u64 = 27 << 30; // what the work folder holds at most, and a little more
/// userdata of the 128 GB model, in blocks of 4 KB
pub const BLOCKS: u64 = 28675605;
const CACHE: &str = "cache";

/// the steps, in order
pub const STEPS: [&str; 10] = ["parts", "ios", "devicetree", "app", "firmware", "system files", "libraries", CACHE, "system", "boot"];

pub struct Job {
    pub work: PathBuf,
    /// the folder of this phone's keys
    pub phone: PathBuf,
    /// files, or https addresses
    pub ios: String,
    pub factory: String,
    pub blocks: u64,
    pub zone: String,
    /// one of languages::IOS, and the region
    pub language: (String, String),
    /// for tests: a kit of one's own, not the published one
    pub kit: Option<PathBuf>,
    /// for tests: the image's identifier and the time in it, not new ones
    pub fixed: Option<(String, u64)>,
}
pub type Report<'a> = &'a (dyn Fn(&'static str, Option<f64>) -> R<()> + Sync);

struct Engine<'a> {
    job: &'a Job,
    report: Report<'a>,
    done: BTreeMap<String, String>,
    ipsw: OnceCell<Zip>,
}

/// Makes userdata.simg and boot.img.
pub fn run(job: &Job, report: Report) -> R<(PathBuf, PathBuf)> {
    let work = std::path::absolute(&job.work)?;
    if work.as_os_str().len() > 120 {
        return Err(Stop::new("e_path"));
    }
    fs::create_dir_all(&work).at(&work)?;
    let list = work.join("done.json");
    let done: BTreeMap<String, String> = fs::read(&list).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    if !done.contains_key("system") {
        let (have, free) = (size(&work), free(&work)?);
        if free + have < ROOM {
            return Err(Stop::new("e_room").with("need", ROOM.saturating_sub(have) >> 30).with("free", free >> 30));
        }
    }
    let mut e = Engine { job, report, done, ipsw: OnceCell::new() };
    e.steps()?;
    Ok((e.at("userdata.simg"), e.at("boot.img")))
}

impl Engine<'_> {
    fn at(&self, name: &str) -> PathBuf {
        self.job.work.join(name)
    }
    fn has(&self, step: &str, key: &str, results: &[&str]) -> bool {
        self.done.get(step).is_some_and(|k| k == key) && results.iter().all(|r| self.at(r).exists())
    }
    /// make() unless its results are there from an earlier run with the same key
    fn step(&mut self, name: &'static str, key: &str, results: &[&str], make: impl FnOnce(&Self, Progress) -> R<()>) -> R<()> {
        if self.has(name, key, results) {
            return (self.report)(name, Some(1.0));
        }
        self.done.remove(name);
        (self.report)(name, Some(0.0))?;
        let report = self.report;
        make(self, &|done, total| report(name, (total > 0).then(|| done as f64 / total as f64)))?;
        self.done.insert(name.into(), key.into());
        let (new, list) = (self.at("done.json.new"), self.at("done.json"));
        fs::write(&new, serde_json::to_vec(&self.done).unwrap()).at(&new)?;
        fs::rename(&new, &list).at(&list)?;
        report(name, Some(1.0))
    }

    fn ipsw(&self) -> R<&Zip> {
        if self.ipsw.get().is_none() {
            let _ = self.ipsw.set(source::of("iOS", Source::open(&self.job.ios).and_then(Zip::open))?);
        }
        Ok(self.ipsw.get().unwrap())
    }
    /// a part of the IPSW, by its name in the manifest
    fn image(&self, key: &str, out: &str, progress: Progress) -> R<()> {
        let path = self.at("BuildManifest.plist");
        let m = plist::read(&fs::read(&path).at(&path)?)?;
        let part = m.get("BuildIdentities").and_then(|l| l.list().first()).and_then(|b| b.get("Manifest")?.get(key)?.get("Info")?.say("Path"));
        let (name, z) = (part.ok_or_else(|| other(format!("no {key} in the IPSW")))?, self.ipsw()?);
        source::of("iOS", if name.ends_with(".aea") { aea::decrypt(z, name, &self.at(out), progress) } else {
            z.get(name).and_then(|d| fs::write(self.at(out), d).at(&self.at(out)))
        })
    }

    fn steps(&mut self) -> R<()> {
        let job = self.job;
        // the kit: asked for each time, so what is made is always the latest
        (self.report)("parts", Some(0.0))?;
        kit::bring(&job.work, job.kit.as_deref(), &|done, total| (self.report)("parts", Some(done as f64 / total as f64 * 0.99)))?;
        (self.report)("parts", Some(1.0))?;
        // iOS: what is needed of the IPSW, nothing else
        self.step("ios", &job.ios, &["BuildManifest.plist"], |e, _| {
            let data = e.ipsw()?.get("BuildManifest.plist")?;
            let m = plist::read(&data)?;
            let build = m.say("ProductBuildVersion").unwrap_or("?");
            let models: Vec<&str> = m.get("SupportedProductTypes").map_or(&[][..], |l| l.list()).iter().filter_map(|v| v.text()).collect();
            if build != small::BUILD || !models.contains(&MODEL) {
                return Err(Stop::new("e_ipsw").with("version", m.say("ProductVersion").unwrap_or("?")).with("build", build).with("models", models.join(", ")));
            }
            fs::write(e.at("BuildManifest.plist"), data).at(&e.at("BuildManifest.plist"))
        })?;
        self.step("devicetree", "", &["devicetree.im4p"], |e, p| e.image("DeviceTree", "devicetree.im4p", p))?;
        self.step("app", "", &["app.dmg"], |e, p| e.image("Cryptex1,AppOS", "app.dmg", p))?;
        self.step("firmware", &format!("{} {}", job.factory, kit::mark(&["scripts/cam/"])), &["fw.pack"], |e, progress| {
            let image = e.at("vendor.img");
            source::of("Google", (|| {
                firmware::vendor(Source::open(&job.factory)?, &image, progress)?;
                progress(0, 0)?;
                kit::save(&firmware::phone(Source::file(&image)?)?, &e.at("fw.pack"))
            })())?;
            fs::remove_file(&image).at(&image)
        })?;
        // (a new kernel or UEFI alone: the boot image, in seconds)
        let key = format!("{} {}", job.blocks, kit::mark(&["tree/", "var/", "scripts/", "boot/stage0", "boot/flashboot.apfs"]));
        let system = ["userdata.simg", "small.pack", "var.skel"];
        let cache = ["dyld", "rest.json", "rest.bin"];
        if !self.has("system", &key, &system) {
            self.step("system files", "", &["root.dmg"], |e, p| e.image("OS", "root.dmg", p))?;
            if !self.has(CACHE, "", &cache) {
                self.step("libraries", "", &["os.dmg"], |e, p| e.image("Cryptex1,SystemOS", "os.dmg", p))?;
            }
            self.step(CACHE, "", &cache, |e, p| e.cache(p))?;
        }
        self.step("system", &key, &system, |e, p| e.system(p))?;
        self.step("boot", &format!("{key} {} {} {}-{}", kit::version(), job.zone, job.language.0, job.language.1), &["boot.img"], |e, _| e.boot())
    }

    fn cache(&self, progress: Progress) -> R<()> {
        let (image, out) = (self.at("os.dmg"), self.at("dyld"));
        if out.exists() {
            fs::remove_dir_all(&out).at(&out)?;
        }
        let os = crate::apfs::open(&image)?;
        sysimage::cache(&os, &out, progress)?;
        os.keep(&self.at("rest.bin"), &self.at("rest.json"), sysimage::CACHE)?;
        drop(os); // (Windows deletes no file that is open)
        fs::remove_file(&image).at(&image) // 5 GB, and nothing of it is needed any more
    }

    fn system(&self, progress: Progress) -> R<()> {
        progress(0, 0)?;
        let (root, app) = (crate::apfs::open(&self.at("root.dmg"))?, crate::apfs::open(&self.at("app.dmg"))?);
        let os = Files::kept(&self.at("rest.bin"), &self.at("rest.json"))?;
        let jobs = jobs::make(&root, &os, &app, kit::get("scripts/demo.plist")?)?;
        let small = small::build(&root, &jobs, &kit::load(&self.at("fw.pack"))?, small::empty_var(self.job.blocks.saturating_sub(SYSTEM_BLOCKS))?)?;
        kit::save(&small, &self.at("small.pack"))?;
        fs::write(self.at("var.skel"), small::skeleton(&root)?)?;
        let id = self.job.fixed.as_ref().map(|f| &f.0[..]);
        userdata::build(&self.at("userdata.simg"), self.job.blocks, kit::get("boot/flashboot.apfs")?, |out| sysimage::write(&root, &os, &app, &jobs, &self.at("dyld"), id, out, progress))
    }

    /// seconds, so another language or time zone does not mean another hour
    fn boot(&self) -> R<()> {
        let mut tree = kit::load(&self.at("small.pack"))?;
        let keys = keys::of_phone(&self.job.phone)?;
        let skeleton = fs::read_to_string(self.at("var.skel"))?;
        small::personal(&mut tree, &skeleton, &self.job.zone, &languages::settings(&self.job.language.0, &self.job.language.1), &keys)?;
        let mut image = vec![];
        mkapfs::write(&small::tree(tree)?, "hakios", "root26-darwin.apfs", 1683900000, None, &mut image, &|_, _| Ok(()))?;
        let identity = identity::make(&fs::read(self.at("devicetree.im4p"))?)?;
        let now = self.job.fixed.as_ref().map_or_else(|| SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()), |f| f.1);
        let cmdline = format!("{} epoch={now} identity={:016x}", String::from_utf8_lossy(kit::get("boot/cmdline")?).trim(), keys.seed);
        let payload = bootimg::payload(&[("kernel", kit::get("boot/kernel")?), ("ramdisk", &image), ("identity", &identity)], &cmdline, kit::get("boot/flashboot.apfs")?.len());
        let out = self.at("boot.img");
        fs::write(&out, bootimg::boot_image(kit::get("boot/bootshim.bin")?, kit::get("boot/uefi.fd")?, &payload)?).at(&out)
    }
}

/// a folder's files, in bytes
pub fn size(folder: &Path) -> u64 {
    fs::read_dir(folder).into_iter().flatten().flatten().map(|e| match e.file_type() {
        Ok(t) if t.is_dir() => size(&e.path()),
        Ok(t) if t.is_file() => e.metadata().map_or(0, |m| m.len()),
        _ => 0,
    }).sum()
}
/// what the disk of a folder has free (the folder itself may not be there yet)
pub fn free(folder: &Path) -> R<u64> {
    let there = folder.ancestors().find(|p| p.is_dir()).unwrap_or(folder);
    fs4::available_space(there).at(there)
}

/// Deletes what is made in the work folder, by name (the names of the version in Python too): anything else in it stays, and the folder with it.
pub fn clean(work: &Path) {
    for name in ["kit.bin", "BuildManifest.plist", "devicetree.im4p", "app.dmg", "root.dmg", "os.dmg", "rest.bin", "rest.json", "dyld", "fw.pack", "small.pack", "var.skel", "vendor.img", "userdata.simg", "boot.img",
        "done.json", "done.json.new", "rest.pickle", "fw", "small", "made", "small.apfs", "small.manifest", "small.spool", "identity"] {
        let path = work.join(name);
        let _ = if path.symlink_metadata().is_ok_and(|m| m.is_dir()) { fs::remove_dir_all(&path) } else { fs::remove_file(&path) };
    }
    let _ = fs::remove_dir(work);
}
