//! boot.img: HakiOS' payload, the boot shim and UEFI before it, Android's header (version 4), and the verified-boot footer as
//! `avbtool add_hash_footer --salt 00` leaves it.
use crate::{aea::sha256, num::*, stop::{R, fail}};

const SIZE: usize = 64 << 20; // boot_a

/// items: (name, contents); first_root: the size of the image in the partition darwin
pub fn payload(items: &[(&str, &[u8])], cmdline: &str, first_root: usize) -> Vec<u8> {
    let (cmdline, root) = (format!("{cmdline}\0"), format!("{first_root:x}\0"));
    let mut body = vec![];
    for (name, data) in items.iter().copied().chain([("cmdline", cmdline.as_bytes()), ("rdpart", root.as_bytes())]) {
        let mut head = name.as_bytes().to_vec();
        head.resize(16, 0);
        body.extend(head);
        body.extend(words(&[data.len() as u32, 0]));
        body.extend(data);
        body.resize(body.len() + data.len().next_multiple_of(16) - data.len(), 0);
    }
    body.extend([0; 24]);
    [&words(&[0x50554e58, body.len() as u32]), &body[..]].concat()
}

pub fn boot_image(shim: &[u8], uefi: &[u8], payload: &[u8]) -> R<Vec<u8>> {
    if shim.len() != 4096 || uefi.len() != 0x700000 {
        return fail("not our shim and UEFI");
    }
    let mut image = [shim, uefi, b"P8FW", &words(&[8, payload.len() as u32, 0]), payload].concat();
    pad(&mut image, 4096);
    let room = (image.len() as u64).next_multiple_of(0x200000); // (the phone's own bootloader puts nothing over it)
    put64(&mut image, 16, room);
    let mut head = [&b"ANDROID!"[..], &words(&[image.len() as u32, 0, 17 << 25 | (2026 - 2000) << 4 | 5, 1584, 0, 0, 0, 0, 4])].concat();
    head.resize(4096, 0);
    footer([head, image].concat())
}

fn footer(mut image: Vec<u8>) -> R<Vec<u8>> {
    let digest = sha256(&[&[0], &image[..]].concat());
    let long = |v: &[u64]| -> Vec<u8> { v.iter().flat_map(|x| x.to_be_bytes()).collect() };
    let short = |v: &[u32]| -> Vec<u8> { v.iter().flat_map(|x| x.to_be_bytes()).collect() };
    let mut body = [&long(&[image.len() as u64])[..], b"sha256", &[0; 26], &short(&[4, 1, 32, 0]), &[0; 60], b"boot", &[0], &digest].concat();
    pad(&mut body, 8);
    let mut about = [long(&[2, body.len() as u64]), body].concat();
    let n = about.len() as u64;
    pad(&mut about, 64);
    let mut head = [&b"AVB0"[..], &short(&[1, 0]), &long(&[0, about.len() as u64]), &short(&[0])].concat();
    // hash, signature, public key, its metadata: (offset, size) each, none; then the descriptors, rollback index, flags, its location
    head.extend(long(&[0, 0, 0, 0, n, 0, n, 0, 0, n, 0]));
    head.extend(short(&[0, 0]));
    head.extend(b"avbtool 1.3.0");
    head.resize(256, 0);
    let (size, all) = (image.len() as u64, head.len() + about.len());
    pad(&mut image, 4096);
    let at = image.len() as u64;
    image.extend(head);
    image.extend(about);
    if image.len() > SIZE - 4096 {
        return fail(format!("boot.img is {} bytes, too long", image.len()));
    }
    image.resize(SIZE - 64, 0);
    image.extend([&b"AVBf"[..], &short(&[1, 0]), &long(&[size, at, all as u64]), &[0; 28]].concat());
    Ok(image)
}
