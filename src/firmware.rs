//! The Pixel 8's own firmware out of Google's factory image, for this phone's use alone.
use crate::{amp, camera, codec, ext4::Ext4, kit::Pack, source::Source, stop::{At, Progress, R, Stop, fail}, usf, zip::Zip};
use std::path::Path;

pub const BUILD: &str = "cp3a.261005.005";
pub const URL: &str = "https://dl.google.com/dl/android/aosp/shiba-cp3a.261005.005-factory-4657297d.zip";

/// The vendor partition out of the factory .zip (the .zip in it is stored, not compressed: of Google's 4 GB only 450 MB are fetched), or
/// out of that inner .zip.
pub fn vendor(factory: Source, out: &Path, progress: Progress) -> R<()> {
    let mut z = Zip::open(factory)?;
    if z.find("vendor.img").is_err() {
        let file = |n: &str| n.rsplit('/').next().unwrap().to_string();
        let inner = z.entries.iter().find(|e| file(&e.name).starts_with("image-") && e.name.ends_with(".zip")).ok_or_else(|| Stop::new("e_not_factory"))?;
        if file(&inner.name).to_lowercase() != format!("image-shiba-{BUILD}.zip") {
            return Err(Stop::new("e_factory").with("need", BUILD).with("have", file(&inner.name)));
        }
        if inner.method != 0 {
            return fail("the inner .zip is compressed");
        }
        z = Zip::open(z.raw(inner)?)?;
    }
    let f = std::fs::File::create(out).at(out)?;
    z.unpack(z.find("vendor.img")?, std::io::BufWriter::with_capacity(1 << 20, f), progress)
}

/// What goes into the small image's fw/.
pub fn phone(vendor: Source) -> R<Pack> {
    let v = Ext4::open(vendor)?;
    let mut out = Pack::new();
    for (path, name) in [("mali_csffw-r54p3.bin", "mali_csffw.bin"), ("mfc_fw.bin", "mfc_fw.bin"), ("cs40l26.wmfw", "cs40l26.wmfw"), ("cs40l26.bin", "cs40l26.bin"), ("cs40l26-svc.bin", "cs40l26-svc.bin"),
        ("cs40l26-dvl.bin", "cs40l26-dvl.bin"), ("brcm/BCM.hcd", "BCM.hcd"), ("fw_bcmdhd.bin_4398_d0", "fw_bcmdhd.bin_4398_d0"), ("bcmdhd.cal_ROW", "bcmdhd.cal_4398"),
        ("bcmdhd_clm.blob_4398_d0", "bcmdhd_clm.blob_4398_d0"), ("bcmdhd_txcap.blob_4398_d0", "bcmdhd_txcap.blob_4398_d0")] {
        out.insert(name.into(), Some(v.read(&format!("/firmware/{path}"))?));
    }
    out.insert("aoc.bin.z".into(), Some(codec::deflate(&v.read("/firmware/aoc.bin")?)));
    let speaker = |name: &str| v.read(&format!("/firmware/{name}cs35l41-dsp1-spk-prot.bin"));
    out.insert("ampfw.bin".into(), Some(amp::pack(&v.read("/firmware/cs35l41-dsp1-spk-prot.wmfw")?, &speaker("")?, &speaker("R-")?)?));
    let scripts = usf::SCRIPTS.iter().map(|n| v.read(&format!("/etc/sensors/registry/{n}.reg"))).collect::<R<Vec<_>>>()?;
    out.insert("usf.bin".into(), Some(usf::pack(&scripts)));
    let package = Zip::open(Source::memory(v.read("/apex/com.google.pixel.camera.hal.apex")?))?;
    let cam = Ext4::open(Source::memory(package.get("apex_payload.img")?))?;
    out.insert("cam.bin".into(), Some(camera::program(&cam.read("/lib64/liblyric_hwl.so")?)?));
    out.extend(camera::tunings(&cam.read("/lib64/libg3a.so")?, |path| cam.read(path))?.into_iter().map(|(k, v)| (k, Some(v))));
    Ok(out)
}
