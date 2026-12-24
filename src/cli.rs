//! The same work from a terminal, for tests: nothing here talks to a phone.
use crate::{engine::{self, Job}, firmware, gui, kit, languages, source::Source, stop::{R, Stop, fail}};
use std::{path::{Path, PathBuf}, sync::Mutex, time::Instant};

const HELP: &str = "pixel8-ios-flasher                      the window
pixel8-ios-flasher images WORK [NAME=VALUE...]   userdata.simg and boot.img in the folder WORK
    keys=FOLDER kit=FILE ipsw=FILE factory=FILE blocks=N zone=Europe/Paris language=fr region=FR image-id=UUID epoch=N
pixel8-ios-flasher window PAGE en|fr FILE.png     a picture of one of the window's pages (0 to 6)
pixel8-ios-flasher firmware FACTORY FOLDER [KIT] the phone's firmware alone, from a factory image's file or address";

static PANIC: Mutex<String> = Mutex::new(String::new());
/// what the last failure this program did not foresee said
pub fn last_panic() -> String {
    PANIC.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

pub fn run(args: &[String]) -> i32 {
    std::panic::set_hook(Box::new(|p| {
        let text = p.to_string();
        eprintln!("{text}");
        *PANIC.lock().unwrap_or_else(|e| e.into_inner()) = text;
    }));
    let r = match args.first().map(|a| &a[..]) {
        None => gui::run(None),
        Some("window") if args.len() == 4 => gui::run(Some((args[1].parse().unwrap_or(0), &args[2], PathBuf::from(&args[3])))),
        Some("images") if args.len() > 1 => images(Path::new(&args[1]), &args[2..]),
        Some("firmware") if args.len() == 3 || args.len() == 4 => phone(&args[1], Path::new(&args[2]), args.get(3).map(Path::new)),
        _ => {
            println!("{HELP}");
            return 2;
        }
    };
    match r {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("{}", said(&e));
            if args.is_empty() { // (the window did not open: say so where it can be seen)
                rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error).set_title("iOS 26 – Pixel 8").set_description(said(&e)).show();
            }
            1
        }
    }
}
fn said(e: &Stop) -> String {
    format!("{}{}", e.key, e.values.iter().map(|(k, v)| format!(" {k}: {v}")).collect::<String>())
}

fn images(work: &Path, options: &[String]) -> R<()> {
    let get = |name: &str, usual: &str| options.iter().find_map(|o| o.strip_prefix(name)?.strip_prefix('=')).unwrap_or(usual).to_string();
    let epoch = get("epoch", "").parse().ok();
    let job = Job { work: work.into(), phone: PathBuf::from(get("keys", &work.join("phone").to_string_lossy())), ios: get("ipsw", engine::IOS_URL), factory: get("factory", firmware::URL),
        blocks: get("blocks", "").parse().unwrap_or(engine::BLOCKS), zone: get("zone", "UTC"), language: (get("language", "en"), get("region", "US")), kit: Some(get("kit", "")).filter(|k| !k.is_empty()).map(PathBuf::from), fixed: epoch.map(|e| (get("image-id", "0"), e)) };
    if !languages::there(&job.language.0) || !languages::region(&job.language.1) {
        return fail("no such language or region");
    }
    let (start, last) = (Instant::now(), Mutex::new(("", Instant::now())));
    let (a, b) = engine::run(&job, &|step, part| {
        let mut l = last.lock().unwrap();
        if l.0 != step || part == Some(1.0) || l.1.elapsed().as_secs() > 9 {
            *l = (step, Instant::now());
            println!("{:5.0} s  {step} {}", start.elapsed().as_secs_f64(), part.map_or("".into(), |p| format!("{:.0}%", p * 100.0)));
        }
        Ok(())
    })?;
    println!("{}\n{}", a.display(), b.display());
    Ok(())
}

fn phone(factory: &str, out: &Path, own: Option<&Path>) -> R<()> {
    std::fs::create_dir_all(out)?;
    kit::bring(out, own, &|_, _| Ok(()))?;
    let _ = std::fs::remove_file(out.join("kit.bin"));
    let image = out.join("vendor.img");
    firmware::vendor(Source::open(factory)?, &image, &|_, _| Ok(()))?;
    let files = firmware::phone(Source::file(&image)?)?;
    let mut all = vec![];
    for (name, data) in &files {
        let data = data.as_deref().unwrap_or(&[]);
        std::fs::write(out.join(name), data)?;
        all.extend(crate::aea::sha256(data));
    }
    std::fs::remove_file(image)?;
    println!("{} files, kit {}, all of them {}", files.len(), kit::version(), crate::aea::sha256(&all).iter().map(|b| format!("{b:02x}")).collect::<String>());
    Ok(())
}
