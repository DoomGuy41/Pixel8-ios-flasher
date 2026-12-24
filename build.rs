//! Apple's compressions, in C.
fn main() {
    println!("cargo:rerun-if-changed=csrc");
    println!("cargo:rerun-if-changed=build.rs");
    let names = ["lzfse_decode.c", "lzfse_decode_base.c", "lzfse_fse.c", "lzvn_decode_base.c", "libzbitmap.c"];
    cc::Build::new().files(names.map(|n| format!("csrc/{n}"))).include("csrc").opt_level(3).warnings(false).compile("codecs");
}
