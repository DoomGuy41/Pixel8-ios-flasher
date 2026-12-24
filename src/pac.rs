//! arm64e programs made to run on a processor without pointer authentication: every PAC instruction rewritten in place into what it does
//! without it, in the code sections of a Mach-O or of a whole dyld shared cache; then the code signature's page hashes made again.
//!   RETAA/RETAB -> RET; BRAA.. -> BR; BLRAA.. -> BLR; PACIA..AUTDZB, XPACI/XPACD -> NOP; PACGA -> EOR
//!   LDRAA/LDRAB -> LDR or LDUR, where the offset fits; LDAPUR/STLUR with offset 0 -> LDAPR/STLR
//! The hint-space ones (PACIBSP, AUTIBSP ...) are NOPs on such a processor already. What cannot be rewritten the kernel emulates.
use crate::{num::*, pool, stop::{At, R, fail}};
use memmap2::MmapMut;
use ring::digest;
use std::path::PathBuf;

const NOP: u32 = 0xd503201f;

pub fn rewrite(x: u32) -> Option<u32> {
    let (base, rn) = (x & 0x3ff, x >> 5 & 31);
    if x & 0xfffffbff == 0xd65f0bff {
        return Some(0xd65f03c0);
    }
    if x & 0xfffff800 == 0xd71f0800 || x & 0xfffff81f == 0xd61f081f {
        return Some(0xd61f0000 | rn << 5);
    }
    if x & 0xfffff800 == 0xd73f0800 || x & 0xfffff81f == 0xd63f081f {
        return Some(0xd63f0000 | rn << 5);
    }
    if x & 0xffffc000 == 0xdac10000 {
        return (x >> 10 & 15 < 8 || rn == 31).then_some(NOP);
    }
    if x & 0xfffffbe0 == 0xdac143e0 {
        return Some(NOP);
    }
    if x & 0xffe0fc00 == 0x9ac03000 {
        return Some(0xca000000 | x & 0x1f03ff);
    }
    if x & 0xff200400 == 0xf8200400 {
        let imm = (x >> 12 & 0x1ff | (x >> 22 & 1) << 9) as i32;
        let off = (imm << 22 >> 22) * 8;
        let near = (off as u32 & 0x1ff) << 12 | base;
        return if x & 1 << 11 != 0 {
            (-256..=255).contains(&off).then_some(0xf8400c00 | near)
        } else if off >= 0 {
            Some(0xf9400000 | (off as u32 / 8) << 10 | base)
        } else {
            (off >= -256).then_some(0xf8400000 | near)
        };
    }
    if x & 0x3f200c00 == 0x19000000 && x >> 12 & 0x1ff == 0 {
        return match x >> 22 & 3 {
            0 => Some(x & 0xc0000000 | 0x089ffc00 | base),
            1 => Some(x & 0xc0000000 | 0x38bfc000 | base),
            _ => None,
        };
    }
    None
}

fn code(b: &mut [u8]) {
    for w in b.as_chunks_mut::<4>().0 {
        if let Some(y) = rewrite(u32::from_le_bytes(*w)) {
            *w = y.to_le_bytes();
        }
    }
}

/// Is this section code? By its flags, or a flagless one of an executable segment named as code is (Metal's text_env).
fn is_code(sec: &[u8], initprot: u32) -> bool {
    let flags = le32(sec, 64);
    flags & 0x80000400 != 0 || flags == 0 && initprot & 4 != 0 && (sec.starts_with(b"__text") || sec.starts_with(b"text"))
}

/// f(command, its bytes) for the load commands of the Mach-O at the start of b
fn commands<'a>(b: &'a [u8], mut f: impl FnMut(u32, &'a [u8])) {
    let (count, end) = (le32(b, 16), 32 + le32(b, 20) as usize);
    let mut at = 32;
    for _ in 0..count {
        if at + 8 > end || end > b.len() {
            return;
        }
        let n = le32(b, at + 4) as usize;
        if n < 8 || at + n > end {
            return;
        }
        f(le32(b, at), &b[at..at + n]);
        at += n;
    }
}
/// f(section, the segment's initial protection)
fn sections<'a>(command: &'a [u8], mut f: impl FnMut(&'a [u8], u32)) {
    if command.len() >= 72 {
        for s in command[72..].chunks_exact(80).take(le32(command, 64) as usize) {
            f(s, le32(command, 60));
        }
    }
}

/// The hashes of the pages as they are now, in every CodeDirectory of the signature.
fn resign(b: &mut [u8], at: usize, size: usize) {
    if size < 12 || at + size > b.len() || be32(b, at) != 0xfade0cc0 {
        return;
    }
    let (pages, signature) = b.split_at_mut(at);
    let sb = &mut signature[..size];
    for k in 0..be32(sb, 8) as usize {
        if 20 + 8 * k > size {
            break;
        }
        let off = be32(sb, 16 + 8 * k) as usize;
        if off + 44 > size || be32(sb, off) != 0xfade0c02 {
            continue;
        }
        let cd = &mut sb[off..];
        let (hashes, slots, mut limit) = (be32(cd, 16) as usize, be32(cd, 28) as usize, be32(cd, 32) as usize);
        let (hsize, how) = (cd[36] as usize, cd[37]);
        if be32(cd, 8) >= 0x20300 && cd.len() >= 64 && be64(cd, 56) != 0 {
            limit = be64(cd, 56) as usize;
        }
        let page = if cd[39] > 0 { 1 << cd[39] } else { limit };
        if limit > pages.len() || hashes + slots * hsize > cd.len() || page == 0 {
            continue;
        }
        let kind = match how {
            1 => &digest::SHA1_FOR_LEGACY_USE_ONLY,
            2 | 3 => &digest::SHA256,
            4 => &digest::SHA384,
            _ => return,
        };
        for (p, h) in pages[..limit].chunks(page).zip(cd[hashes..hashes + slots * hsize].chunks_mut(hsize)) {
            h.copy_from_slice(&digest::digest(kind, p).as_ref()[..hsize]);
        }
    }
}

/// where the arm64e part of a program is: (offset, size)
pub fn arm64e(b: &[u8]) -> Option<(usize, usize)> {
    if b.len() < 32 {
        return None;
    }
    if b[..4] == [0xcf, 0xfa, 0xed, 0xfe] {
        return (le32(b, 4) == 0x100000c && b[8] == 2).then_some((0, b.len()));
    }
    let size = match be32(b, 0) {
        0xcafebabe => 20,
        0xcafebabf => 32,
        _ => return None,
    };
    let e = b[8..].chunks_exact(size).take((be32(b, 4) as usize).min(16)).find(|e| be32(e, 0) == 0x100000c && e[7] == 2)?;
    Some(if size == 20 { (be32(e, 8) as usize, be32(e, 12) as usize) } else { (be64(e, 8) as usize, be64(e, 16) as usize) })
}

/// A program, whole: rewritten if it is arm64e, as it is if not.
pub fn program(data: &mut [u8]) -> R<()> {
    let Some((at, size)) = arm64e(data) else { return Ok(()) };
    if at + size > data.len() || size < 32 || le32(data, at) != 0xfeedfacf {
        return fail("a damaged program");
    }
    let b = &mut data[at..at + size];
    let (mut todo, mut signature) = (vec![], (0, 0));
    commands(b, |cmd, c| match cmd {
        0x1d if c.len() >= 16 => signature = (le32(c, 8) as usize, le32(c, 12) as usize),
        0x19 => sections(c, |s, prot| {
            let (off, n) = (le32(s, 48) as usize, le64(s, 40) as usize);
            if is_code(s, prot) && n > 0 && s[64] != 1 && off != 0 && off + n <= size && off & 3 == 0 {
                todo.push(off..off + n);
            }
        }),
        _ => {}
    });
    todo.into_iter().for_each(|r| code(&mut b[r]));
    if signature.1 > 0 {
        resign(b, signature.0, signature.1);
    }
    Ok(())
}

// ---- the shared cache

struct Map {
    addr: u64,
    size: u64,
    off: usize,
    prot: u32,
    stubs: bool,
    file: usize,
}
pub struct Cache {
    files: Vec<MmapMut>,
    maps: Vec<Map>,
}

impl Cache {
    pub fn open(paths: &[PathBuf]) -> R<Cache> {
        let mut c = Cache { files: vec![], maps: vec![] };
        for path in paths {
            let f = std::fs::OpenOptions::new().read(true).write(true).open(path).at(path)?;
            let m = unsafe { MmapMut::map_mut(&f) }.at(path)?;
            if m.len() < 0x200 || m[..7] != *b"dyld_v1" {
                return fail(format!("{}: not a part of the shared cache", path.display()));
            }
            let (at, n) = (le32(&m, 0x10) as usize, le32(&m, 0x14) as usize);
            let flags = (at >= 0x140 && le32(&m, 0x13c) as usize == n).then(|| le32(&m, 0x138) as usize);
            for i in 0..n {
                let e = at + 32 * i;
                c.maps.push(Map { addr: le64(&m, e), size: le64(&m, e + 8), off: le64(&m, e + 16) as usize, prot: le32(&m, e + 28),
                    stubs: flags.is_some_and(|f| le64(&m, f + 56 * i + 40) & 8 != 0), file: c.files.len() });
            }
            c.files.push(m);
        }
        c.maps.sort_by_key(|m| m.addr);
        Ok(c)
    }
    fn map(&self, addr: u64) -> Option<&Map> {
        self.maps[..self.maps.partition_point(|m| m.addr <= addr)].last().filter(|m| addr < m.addr + m.size)
    }
    fn at(&self, addr: u64, n: usize) -> Option<&[u8]> {
        let m = self.map(addr)?;
        let from = m.off + (addr - m.addr) as usize;
        (addr + n as u64 <= m.addr + m.size).then(|| self.files[m.file].get(from..from + n))?
    }

    /// Every piece of code of every library, and the islands between them, once.
    pub fn strip(&mut self) {
        let mut heads = vec![];
        for h in &self.files {
            let moff = le32(h, 0x10);
            let (at, n) = if moff >= 0x1c8 { (le32(h, 0x1c0) as usize, le32(h, 0x1c4) as usize) } else { (le32(h, 0x18) as usize, le32(h, 0x1c) as usize) };
            if at + n * 32 <= h.len() {
                heads.extend((0..n).map(|i| le64(h, at + 32 * i)));
            }
            if moff >= 0x98 {
                let (at, n) = (le64(h, 0x88) as usize, le64(h, 0x90) as usize);
                if at + n * 32 <= h.len() {
                    heads.extend((0..n).map(|i| le64(h, at + 32 * i + 16)));
                }
                heads.extend(Some(le64(h, 0x78)).filter(|&a| a != 0));
            }
        }
        heads.sort();
        heads.dedup();
        let mut ranges = vec![];
        for a in heads {
            let Some(b) = self.at(a, 32).filter(|b| le32(b, 0) == 0xfeedfacf).and_then(|b| self.at(a, 32 + le32(b, 20) as usize)) else { continue };
            commands(b, |cmd, c| if cmd == 0x19 {
                sections(c, |s, prot| {
                    let (addr, size) = (le64(s, 32), le64(s, 40));
                    if is_code(s, prot) && size > 0 {
                        ranges.push((addr & !3, (addr & !3) + (addr + size - (addr & !3) & !3)));
                    }
                })
            });
        }
        ranges.extend(self.maps.iter().filter(|m| m.stubs && m.prot & 4 != 0).map(|m| (m.addr, m.addr + (m.size & !3))));
        ranges.sort_by_key(|r| (r.0, std::cmp::Reverse(r.1)));
        // by file: [from, to) of the bytes to rewrite, none twice
        let (mut parts, mut done) = (vec![vec![]; self.files.len()], 0);
        for (from, to) in ranges {
            let mut s = from.max(done);
            done = done.max(to);
            while s < to {
                let Some(m) = self.map(s) else { break };
                let e = to.min(m.addr + m.size);
                let (a, n) = (m.off + (s - m.addr) as usize, (e - s) as usize);
                if m.prot & 4 != 0 && a + n <= self.files[m.file].len() {
                    parts[m.file].push((a, a + n));
                }
                s = e;
            }
        }
        std::thread::scope(|scope| {
            for (f, mut p) in self.files.iter_mut().zip(parts) {
                scope.spawn(move || {
                    p.sort();
                    let (mut rest, mut at) = (&mut f[..], 0);
                    let mut slices = vec![];
                    for (a, b) in p {
                        let (_, r) = rest.split_at_mut(a - at);
                        let (mine, r) = r.split_at_mut(b - a);
                        (rest, at) = (r, b);
                        slices.push(mine);
                    }
                    slices.into_iter().for_each(code);
                });
            }
        });
    }

    pub fn resign(&mut self) -> R<()> {
        let files: Vec<_> = self.files.iter_mut().map(std::sync::Mutex::new).collect();
        pool::map(files.len(), |i| {
            let f = &mut **files[i].lock().unwrap();
            let (at, size) = (le64(f, 0x28) as usize, le64(f, 0x30) as usize);
            resign(f, at, size);
        });
        for f in &self.files {
            f.flush()?;
        }
        Ok(())
    }

    /// corecrypto's (__TEXT,__text, __TEXT,__fips_hmacs): the section's name is in one header of the whole cache
    pub fn corecrypto(&self) -> Option<(&[u8], &[u8])> {
        self.maps.iter().find_map(|m| {
            let b = self.files[m.file].get(m.off..m.off + m.size as usize)?;
            let at = memchr::memmem::find(b, b"__fips_hmacs\0\0\0\0__TEXT\0")?;
            let from = at.saturating_sub(4096);
            let text = from + memchr::memmem::rfind(&b[from..at], b"__text\0\0\0\0\0\0\0\0\0\0__TEXT\0")?;
            let part = |p| self.at(le64(b, p + 32), le64(b, p + 40) as usize);
            Some((part(text)?, part(at)?))
        })
    }
    /// `new` in the place of `old`, which is once in one file or some
    pub fn replace(&mut self, old: &[u8], new: &[u8]) -> R<()> {
        let mut found = false;
        for f in &mut self.files {
            let Some(at) = memchr::memmem::find(f, old) else { continue };
            if memchr::memmem::find(&f[at + 1..], old).is_some() {
                return fail("corecrypto's checksum is in the shared cache more than once");
            }
            f[at..at + old.len()].copy_from_slice(new);
            found = true;
        }
        if found { Ok(()) } else { fail("corecrypto's checksum is not in the shared cache") }
    }
}

#[test]
fn words() {
    // (word, what it becomes; 0: left alone)
    for (x, y) in [(0xd65f0bff, 0xd65f03c0), (0xd65f0fff, 0xd65f03c0), (0xd71f0a11, 0xd61f0200), (0xd73f0930, 0xd63f0120), (0xd61f0a1f, 0xd61f0200), (0xdac10230, NOP), (0xdac143f0, NOP),
        (0x9ac13002, 0xca010002), (0xf8200400, 0xf9400000), (0xf87ff400, 0xf85f8000), (0xf8200c00, 0xf8400c00), (0x99400020, 0xb8bfc020), (0x99000020, 0x889ffc20), (0xd503237f, 0), (0xf9400000, 0)] {
        assert_eq!(rewrite(x).unwrap_or(0), y, "{x:08x}");
    }
}
