//! Numbers in bytes. Reading past the end panics; what comes from outside is checked, or read through get().
macro_rules! rd { ($($n:ident $t:ty, $f:ident;)*) => { $(pub fn $n(b: &[u8], at: usize) -> $t { <$t>::$f(b[at..at + size_of::<$t>()].try_into().unwrap()) })* } }
rd! { le16 u16, from_le_bytes; le32 u32, from_le_bytes; le64 u64, from_le_bytes; be16 u16, from_be_bytes; be32 u32, from_be_bytes; be64 u64, from_be_bytes; }

pub fn put16(b: &mut [u8], at: usize, v: u16) {
    b[at..at + 2].copy_from_slice(&v.to_le_bytes())
}
pub fn put32(b: &mut [u8], at: usize, v: u32) {
    b[at..at + 4].copy_from_slice(&v.to_le_bytes())
}
pub fn put64(b: &mut [u8], at: usize, v: u64) {
    b[at..at + 8].copy_from_slice(&v.to_le_bytes())
}
/// little-endian 32-bit words
pub fn words(w: &[u32]) -> Vec<u8> {
    w.iter().flat_map(|x| x.to_le_bytes()).collect()
}
/// zeros up to a multiple of `to`
pub fn pad(b: &mut Vec<u8>, to: usize) {
    b.resize(b.len().next_multiple_of(to), 0)
}
/// the text up to the first NUL
pub fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b.split(|&c| c == 0).next().unwrap()).into_owned()
}
