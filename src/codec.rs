//! Apple's compressions, by their own C sources (csrc/): LZFSE and LZBITMAP; and zlib.
use crate::stop::{R, fail, other};
use std::io::{Read, Write};

unsafe extern "C" {
    fn lzfse_decode_buffer(out: *mut u8, room: usize, data: *const u8, n: usize, scratch: *mut u8) -> usize;
    fn zbm_decompress(out: *mut u8, room: usize, data: *const u8, n: usize, got: *mut usize) -> i32;
}

/// up to `room` bytes
pub fn lzfse_some(data: &[u8], room: usize) -> Vec<u8> {
    let mut out = vec![0u8; room + 1]; // (a full buffer would not tell "exactly" from "more")
    let n = unsafe { lzfse_decode_buffer(out.as_mut_ptr(), room + 1, data.as_ptr(), data.len(), std::ptr::null_mut()) };
    out.truncate(n);
    out
}
pub fn lzfse(data: &[u8], size: usize) -> R<Vec<u8>> {
    let out = lzfse_some(data, size);
    if out.len() == size { Ok(out) } else { fail(format!("LZFSE: {} bytes of {size}", out.len())) }
}
pub fn lzbitmap(data: &[u8], size: usize) -> R<Vec<u8>> {
    if data.first() == Some(&0xff) && data.len() == size + 1 {
        return Ok(data[1..].to_vec()); // (did not shrink)
    }
    let (mut out, mut got) = (vec![0u8; size + 1], 0);
    let err = unsafe { zbm_decompress(out.as_mut_ptr(), size, data.as_ptr(), data.len(), &mut got) };
    if err != 0 || got != size {
        return fail(format!("LZBITMAP: error {err}, {got} bytes of {size}"));
    }
    out.truncate(size);
    Ok(out)
}
pub fn inflate(data: &[u8]) -> R<Vec<u8>> {
    let mut out = vec![];
    flate2::read::ZlibDecoder::new(data).read_to_end(&mut out).map_err(|e| other(format!("zlib: {e}")))?;
    Ok(out)
}
/// zlib's level 9, the same bytes on every computer: the library is in the program
pub fn deflate(data: &[u8]) -> Vec<u8> {
    let mut z = flate2::write::ZlibEncoder::new(Vec::with_capacity(data.len() / 2 + 64), flate2::Compression::best());
    z.write_all(data).unwrap();
    z.finish().unwrap()
}
