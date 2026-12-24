//! The userdata image for fastboot, in Android's sparse format: a partition table and our partitions. The system volume is written
//! straight into its place, so the disk never holds a second copy of it.
use crate::{mkapfs::Out, num::*, stop::{At, R, fail}};
use std::{fs::File, io::{Seek, SeekFrom, Write}, path::Path};

const BS: u64 = 4096;
const TABLE: u64 = 4; // blocks of partition entries
const PIECE: u64 = 64 << 20; // one chunk
pub const RAW: u16 = 0xcac1;
pub const SKIP: u16 = 0xcac3;

pub fn chunk(kind: u16, blocks: u64, bytes: u64) -> [u8; 12] {
    let mut h = [0; 12];
    put16(&mut h, 0, kind);
    put32(&mut h, 4, blocks as u32);
    put32(&mut h, 8, 12 + bytes as u32);
    h
}
pub fn sparse_head(blocks: u64, chunks: u32) -> [u8; 28] {
    let mut h = [0; 28];
    h.copy_from_slice(&words(&[0xed26ff3a, 1, 28 | 12 << 16, BS as u32, blocks as u32, chunks, 0]));
    h
}

/// a name's fixed identifier (UUID version 5, as a partition table keeps it)
fn uuid(name: &str) -> [u8; 16] {
    let space = [0x6b, 0xa7, 0xb8, 0x11, 0x9d, 0xad, 0x11, 0xd1, 0x80, 0xb4, 0x00, 0xc0, 0x4f, 0xd4, 0x30, 0xc8]; // (URLs')
    let d = ring::digest::digest(&ring::digest::SHA1_FOR_LEGACY_USE_ONLY, &[&space, b"hakios-shiba-".as_slice(), name.as_bytes()].concat());
    let mut u: [u8; 16] = d.as_ref()[..16].try_into().unwrap();
    u[6] = u[6] & 15 | 0x50;
    u[8] = u[8] & 63 | 0x80;
    u[..4].reverse();
    u[4..6].reverse();
    u[6..8].reverse();
    u
}

/// (what goes before the first partition, what goes at the very end)
fn tables(blocks: u64, parts: &[(&str, u64, u64)]) -> (Vec<u8>, Vec<u8>) {
    const APFS: [u8; 16] = [0xef, 0x57, 0x34, 0x7c, 0, 0, 0xaa, 0x11, 0xaa, 0x11, 0, 0x30, 0x65, 0x43, 0xec, 0xac];
    let mut entries = vec![0; 128 * 128];
    for (e, (name, first, last)) in entries.chunks_mut(128).zip(parts) {
        e[..16].copy_from_slice(&APFS);
        e[16..32].copy_from_slice(&uuid(name));
        put64(e, 32, *first);
        put64(e, 40, *last);
        name.encode_utf16().enumerate().for_each(|(i, c)| put16(e, 56 + 2 * i, c));
    }
    let header = |mine: u64, other: u64, at: u64| {
        let mut h = vec![0; BS as usize];
        h[..8].copy_from_slice(b"EFI PART");
        put32(&mut h, 8, 0x10000);
        put32(&mut h, 12, 92);
        for (o, v) in [(24, mine), (32, other), (40, 2 + TABLE), (48, blocks - 2 - TABLE), (72, at)] {
            put64(&mut h, o, v);
        }
        h[56..72].copy_from_slice(&uuid("userdata"));
        put32(&mut h, 80, 128);
        put32(&mut h, 84, 128);
        put32(&mut h, 88, crc32fast::hash(&entries));
        let sum = crc32fast::hash(&h[..92]);
        put32(&mut h, 16, sum);
        h
    };
    let mut head = vec![0; BS as usize];
    head[446..454].copy_from_slice(&[0, 0, 2, 0, 0xee, 0xff, 0xff, 0xff]);
    put32(&mut head, 454, 1);
    put32(&mut head, 458, (blocks - 1).min(0xffffffff) as u32);
    head[510..512].copy_from_slice(&[0x55, 0xaa]);
    head.extend(header(1, blocks - 1, 2));
    head.extend(&entries);
    head.resize((parts[0].1 * BS) as usize, 0);
    (head, [entries.clone(), header(blocks - 1, 1, blocks - 1 - TABLE)].concat())
}

struct Sparse {
    f: File,
    at: u64,
    chunks: u32,
}
impl Sparse {
    fn raw(&mut self, data: &[u8]) -> R<()> {
        self.f.write_all(&chunk(RAW, data.len() as u64 / BS, data.len() as u64))?;
        self.f.write_all(data)?;
        self.at += data.len() as u64 / BS;
        self.chunks += 1;
        Ok(())
    }
    fn upto(&mut self, block: u64) -> R<()> {
        if block > self.at {
            self.f.write_all(&chunk(SKIP, block - self.at, 0))?;
            self.at = block;
            self.chunks += 1;
        }
        Ok(())
    }
}

/// A file inside the sparse image, whose size is known only at the end. A chunk's header comes every PIECE bytes.
struct Region<'a> {
    f: &'a mut File,
    base: u64,
    size: u64,
}
impl Out for Region<'_> {
    fn write(&mut self, mut at: u64, mut data: &[u8]) -> R<()> {
        while !data.is_empty() {
            let n = data.len().min((PIECE - at % PIECE) as usize);
            self.f.seek(SeekFrom::Start(self.base + at + 12 * (at / PIECE + 1)))?;
            self.f.write_all(&data[..n])?;
            at += n as u64;
            data = &data[n..];
        }
        Ok(())
    }
    fn size(&mut self, size: u64) -> R<()> {
        self.size = size;
        Ok(())
    }
}

/// flashboot: the first partition's image; system: writes the system volume
pub fn build(out: &Path, blocks: u64, flashboot: &[u8], system: impl FnOnce(&mut dyn Out) -> R<()>) -> R<()> {
    // (64 MB, 11 GB, the rest)
    let (first, last) = (256, blocks - 2 - TABLE);
    let sys = first + 16384;
    let var = sys + 11264 * 256;
    if last <= var {
        return fail("this phone's storage is too small");
    }
    let (head, tail) = tables(blocks, &[("darwin", first, sys - 1), ("darwinfull", sys, var - 1), ("darwinvar", var, last)]);
    let mut s = Sparse { f: File::create(out).at(out)?, at: 0, chunks: 0 };
    s.f.write_all(&[0; 28])?;
    s.raw(&head)?;
    let mut boot = flashboot.to_vec();
    pad(&mut boot, BS as usize);
    s.raw(&boot)?;
    s.upto(sys)?;
    let base = s.f.stream_position()?;
    let mut r = Region { f: &mut s.f, base, size: 0 };
    system(&mut r)?;
    let size = r.size;
    for (i, at) in (0..size).step_by(PIECE as usize).enumerate() {
        let n = PIECE.min(size - at);
        s.f.seek(SeekFrom::Start(base + i as u64 * (PIECE + 12)))?;
        s.f.write_all(&chunk(RAW, n / BS, n))?;
        s.chunks += 1;
    }
    let end = base + size + 12 * size.div_ceil(PIECE);
    s.f.set_len(end)?;
    s.f.seek(SeekFrom::Start(end))?;
    s.at += size / BS;
    if s.at > var {
        return fail("the system volume is bigger than its partition");
    }
    s.upto(var)?;
    s.raw(&vec![0; 256 * BS as usize])?; // (an older /private/var goes)
    s.upto(blocks - 1 - TABLE)?;
    s.raw(&tail)?;
    let head = sparse_head(blocks, s.chunks);
    s.f.seek(SeekFrom::Start(0))?;
    s.f.write_all(&head)?;
    s.f.sync_all().at(out)
}
