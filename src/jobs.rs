//! launchd's jobs, chosen and adjusted from iOS' own lists (HakiOS' tools mkjobs.py and jobs.py, whose comments have the reasons).
use crate::{apfs::Files, plist::{self, Dict, Value}, stop::{R, other}};
use std::collections::{BTreeMap, HashSet};

/// started at boot; the rest only when a program asks for one of their services
const NAMED: &str = "com.apple.notifyd com.apple.cfprefsd.xpc.daemon com.apple.cfprefsd.xpc.daemon.system com.apple.logd com.apple.syslogd \
com.apple.distnoted.xpc.daemon com.apple.diagnosticd com.apple.fseventsd com.apple.containermanagerd com.apple.containermanagerd.system \
com.apple.runningboardd com.apple.backboardd com.apple.mobile.usermanagerd com.apple.mobilegestalt.xpc com.apple.lsd com.apple.powerd \
com.apple.analyticsd com.apple.logd_helper com.apple.iconservices.iconservicesagent com.apple.pluginkit.pkd com.apple.SpringBoard \
com.apple.wifid com.apple.mobile.lockdown";
/// words in the names of those that stay out: they drive hardware that is not there, or start and crash for ever
const OUT: &[&str] = &["watchdog", "CommCenter", "wifi", "WiFi", "BTServer", "softwareupdate", "backupd", "biometrickitd", "pearld", "obliterat", "storage_mounter",
    "com.apple.fud", "sepd", "seputil", "camerad", "cameraispd", "restore", "jetsamproperties", "usb", "syncdefaultsd", "osanalytics", "PerfPowerServices", "axassetsd",
    "spaceattributiond", "imagent"];
/// back in, as Apple has them but for the events of its hardware
const BACK: &str = "nfcd PerfPowerServices PerfPowerServicesExtended ScreenTimeAgent spaceattributiond healthcontentd livetranscriptionui accessibility.axassetsd \
accessibility.axremoted spotlightknowledged sysmond syncdefaultsd imagent BTServer.le BTServer.pbap BTServer.map BTServer.avrcp";
const DAEMONS: &str = "System/Library/LaunchDaemons";
const ANGELS: &str = "System/Library/LaunchAngels";
pub const LIST: &str = "System/Library/xpc/launchd.plist";

pub struct Jobs {
    /// the system volume's files: (path, contents), and launchd's list of them
    pub files: BTreeMap<String, Vec<u8>>,
    pub list: Vec<u8>,
    /// the list the small image shows over that one
    pub shown: Vec<u8>,
}

fn console(job: &mut Dict) {
    job.insert("StandardErrorPath".into(), "/dev/console".into());
    job.insert("StandardOutPath".into(), "/dev/console".into());
}
/// (fairplayd ends as soon as it starts: not every ten seconds)
fn quiet(label: &str, job: &mut Dict) {
    if label.starts_with("com.apple.fairplayd.") {
        job.insert("KeepAlive".into(), Value::Bool(false));
        job.insert("ThrottleInterval".into(), Value::Int(600));
    }
}

pub fn make(root: &Files, os: &Files, app: &Files, demo: &[u8]) -> R<Jobs> {
    let load = |dir: &str, name: &str| -> R<Dict> {
        match plist::read(&root.read(&format!("{dir}/{name}"))?)? {
            Value::Dict(d) => Ok(d),
            _ => Err(other(format!("{name} is not a job"))),
        }
    };
    let program = |job: &Dict| -> String {
        let given = job.get("Program").and_then(|v| v.text()).filter(|t| !t.is_empty());
        given.or_else(|| job.get("ProgramArguments")?.list().first()?.text()).unwrap_or("").to_string()
    };
    let there = |p: &str| match p.strip_prefix("/System/Cryptexes/OS/") {
        Some(p) => os.file(p).is_some(),
        None => match p.strip_prefix("/System/Cryptexes/App/") {
            Some(p) => app.file(p).is_some(),
            None => p.starts_with('/') && root.file(p).is_some(),
        },
    };
    let named: HashSet<&str> = NAMED.split(' ').collect();
    let mut jobs: BTreeMap<String, Dict> = BTreeMap::new();
    for label in &named {
        let mut job = load(DAEMONS, &format!("{label}.plist"))?;
        console(&mut job);
        job.remove("_LimitLoadToDeviceTree");
        job.remove("_Conclave");
        if ["com.apple.backboardd", "com.apple.SpringBoard"].contains(label) {
            // (its camera and microphone lights are drawn by hardware the Pixel does not have)
            job.entry("EnvironmentVariables".into()).or_insert(Value::Dict(Dict::new())).dict_mut().ok_or_else(|| other("a bad job"))?.insert("CA_DISABLE_SECURE_INDICATOR".into(), "1".into());
        }
        quiet(label, &mut job);
        jobs.insert(format!("{label}.plist"), job);
    }
    for dir in [DAEMONS, ANGELS] {
        for name in root.names(dir) {
            let Some(label) = name.strip_suffix(".plist") else { continue };
            if named.contains(label) || OUT.iter().any(|w| label.contains(w)) {
                continue;
            }
            let mut job = load(dir, name)?;
            if job.get("MachServices").is_none_or(|m| m.dict().is_none_or(|d| d.is_empty())) || !there(&program(&job)) {
                continue;
            }
            for key in ["RunAtLoad", "KeepAlive", "StartInterval", "StartCalendarInterval", "WatchPaths", "QueueDirectories", "StartOnMount", "LaunchEvents", "_Conclave", "_LimitLoadToDeviceTree"] {
                job.remove(key);
            }
            console(&mut job);
            quiet(label, &mut job);
            jobs.insert(name.into(), job);
        }
    }
    jobs.remove("com.apple.ScreenTimeAgent.plist");
    let angels: HashSet<&str> = root.names(ANGELS).collect();
    let place = |name: &str| format!("{}/{name}", if angels.contains(name) { ANGELS } else { DAEMONS });
    let mut files: BTreeMap<String, Vec<u8>> = jobs.iter().map(|(n, j)| (place(n), plist::binary(&Value::Dict(j.clone())))).collect();
    files.insert(place("demo.plist"), demo.to_vec());
    let mut listed: Dict = jobs.into_iter().map(|(n, j)| (format!("/{}", place(&n)), Value::Dict(j))).collect();
    listed.insert(format!("/{}", place("demo.plist")), plist::read(demo)?);

    let apple = plist::read(&root.read(LIST)?)?;
    let mut whole = apple.dict().ok_or_else(|| other("launchd's list cannot be read"))?.clone();
    whole.insert("LaunchDaemons".into(), Value::Dict(listed.clone()));
    let list = plist::binary(&Value::Dict(whole.clone()));

    // the small image's list
    let theirs = apple.get("LaunchDaemons").and_then(|d| d.dict()).ok_or_else(|| other("launchd's list cannot be read"))?;
    for name in BACK.split(' ') {
        let label = format!("com.apple.{name}");
        let (path, job) = theirs.iter().filter(|(_, j)| j.say("Label") == Some(&label)).last().ok_or_else(|| other(format!("this iOS has no {label}")))?;
        let mut job = job.dict().unwrap().clone();
        console(&mut job);
        if let Some(e) = job.get_mut("LaunchEvents").and_then(|e| e.dict_mut()) {
            e.remove("com.apple.iokit.matching");
        }
        job.remove("_LimitLoadToDeviceTree");
        listed.insert(path.clone(), Value::Dict(job));
    }
    for (path, job) in &mut listed {
        let events = theirs.get(path).and_then(|j| j.get("LaunchEvents")).and_then(|e| e.dict()).map(|e| e.iter().filter(|(k, _)| *k != "com.apple.iokit.matching").map(|(k, v)| (k.clone(), v.clone())).collect::<Dict>());
        if let (Some(e), Some(job)) = (events.filter(|e| !e.is_empty()), job.dict_mut()) {
            job.insert("LaunchEvents".into(), Value::Dict(e));
        }
    }
    listed.retain(|_, j| j.say("Label") != Some("com.apple.driverkitd")); // (the kernel has no driver extensions: it would panic)
    whole.insert("LaunchDaemons".into(), Value::Dict(listed));
    Ok(Jobs { files, list, shown: plist::binary(&Value::Dict(whole)) })
}
