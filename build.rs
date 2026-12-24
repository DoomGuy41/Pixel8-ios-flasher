//! Apple's compressions in C, and the kit (what we compiled for the phone: compile/kit.sh) packed into one file, which the program holds.
//! HAKIOS_KIT: the kit's folder. Without it the program is a preview: its window works, and it installs nothing.
use flate2::{Compression, write::ZlibEncoder};
use std::{collections::BTreeMap, env, fs, io::{Cursor, Read, Write}, path::Path};

/// HakiOS' own scripts this program does the work of, as they were then. Another one: carry its change over to the module, then its sum here.
const SCRIPTS: [(&str, &str, &str); 11] = [
    ("ampfw.py", "amp.rs", "e6169c43d66897a3f16c5baf972243f1810691247086c316b784908dc39ebd85"),
    ("cam/hakios.akita_camera.c", "camera.rs", "c38b30e01de475ac99ca3556b0021ebc62b87d4f21fde245147f58289d9834e9"),
    ("cam/mkcam.py", "camera.rs", "16b26cfa1df2c80311033f39c87ceee83d4caff5a2135d780278283599ef2329"),
    ("cam/mktune.py", "camera.rs", "2dc51ed7000563635a0e9d511bc1827e4e30328519367ef67daa8f31ed60a064"),
    ("demo.plist", "jobs.rs", "e52c6fd9059a37b1d3b55a5dd5cded58bec53e5f7a40d8f58b8501eabbc10741"),
    ("fips26.py", "sysimage.rs", "1e8f6263566096f0bb92ef71840a038151c9a9aed3de7dc92116b68b1512d58a"),
    ("jobs.py", "jobs.rs", "0dab3c7b806193abb0408b4d9273611211840c37b875a09ab2d199ce4252e388"),
    ("mkidentity.py", "identity.rs", "4c79a6d8acf59885baca5c1b132501a84603f5e46da0e4c2999cbc9ccfb4a7de"),
    ("mkjobs.py", "jobs.rs", "ebe03b09e3653202aaff48ebc5b5136ef99e0366d78c25612caf48d009c9533f"),
    ("mkvarskel.py", "small.rs", "42c9b18e943d587eb3310893f1dd47aeb7aeaaa01f4491f4df77155d53564d44"),
    ("usfgen.py", "usf.rs", "5a41c53d72cf62b99dceca8f22ff68b6bb6dc272e4ba787385998c2ea44298ea"),
];

fn files(top: &Path, at: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
    for e in fs::read_dir(at).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            files(top, &p, out);
        } else {
            let name = p.strip_prefix(top).unwrap().to_str().unwrap().replace('\\', "/");
            out.insert(name, fs::read(&p).unwrap());
        }
    }
}

fn main() {
    println!("cargo:rerun-if-changed=csrc");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=HAKIOS_KIT");
    let names = ["lzfse_decode.c", "lzfse_decode_base.c", "lzfse_fse.c", "lzvn_decode_base.c", "libzbitmap.c"];
    cc::Build::new().files(names.map(|n| format!("csrc/{n}"))).include("csrc").opt_level(3).warnings(false).compile("codecs");

    let mut packed = vec![];
    if let Some(kit) = env::var_os("HAKIOS_KIT").filter(|k| !k.is_empty()) {
        let kit = Path::new(&kit);
        println!("cargo:rerun-if-changed={}", kit.join("version").display());
        let mut all = BTreeMap::new();
        files(kit, kit, &mut all);
        for (name, module, sum) in SCRIPTS {
            let data = all.get(&format!("scripts/{name}")).unwrap_or_else(|| panic!("the kit has no scripts/{name}"));
            let now: String = ring::digest::digest(&ring::digest::SHA256, data).as_ref().iter().map(|b| format!("{b:02x}")).collect();
            assert!(now == sum, "scripts/{name} changed: carry the change over to src/{module}, then put its sum {now} in build.rs");
        }
        all.retain(|n, _| !n.starts_with("scripts/") || ["scripts/demo.plist", "scripts/cam/hakios.akita_camera.c"].contains(&&n[..]));
        let mut var = zip(all.remove("var.zip").expect("the kit has no var.zip"));
        all.append(&mut var);
        let mut z = ZlibEncoder::new(&mut packed, Compression::best());
        for (name, data) in all {
            z.write_all(&(name.len() as u32).to_le_bytes()).unwrap();
            z.write_all(&(data.len() as u64).to_le_bytes()).unwrap();
            z.write_all(name.as_bytes()).unwrap();
            z.write_all(&data).unwrap();
        }
        z.finish().unwrap();
    }
    fs::write(Path::new(&env::var_os("OUT_DIR").unwrap()).join("kit.bin"), packed).unwrap();
}

/// the empty data volumes, var/BLOCKS each
fn zip(data: Vec<u8>) -> BTreeMap<String, Vec<u8>> {
    let mut z = zip::ZipArchive::new(Cursor::new(data)).unwrap();
    (0..z.len()).map(|i| {
        let (mut f, mut out) = (z.by_index(i).unwrap(), vec![]);
        f.read_to_end(&mut out).unwrap();
        (format!("var/{}", f.name()), out)
    }).collect()
}
