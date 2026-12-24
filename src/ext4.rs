//! Files out of an ext4 image (Google's vendor partition, the camera's package), read only.
use crate::{num::*, source::Source, stop::{R, fail, other}};

pub struct Ext4 {
    s: Source,
    bs: u64,
    per_group: u32,
    isize: usize,
    dsize: usize,
    table: u64,
}

impl Ext4 {
    pub fn open(s: Source) -> R<Ext4> {
        let sb = s.read(1024, 1024)?;
        if le16(&sb, 0x38) != 0xef53 {
            return fail("not an ext4 image");
        }
        let bs = 1024 << le32(&sb, 0x18);
        let wide = le32(&sb, 0x60) & 0x80 != 0;
        Ok(Ext4 { bs, per_group: le32(&sb, 0x28), isize: le16(&sb, 0x58) as usize, dsize: if wide { le16(&sb, 0xfe) as usize } else { 32 }, table: (le32(&sb, 0x14) as u64 + 1) * bs, s })
    }
    fn inode(&self, n: u32) -> R<Vec<u8>> {
        let (g, i) = ((n - 1) / self.per_group, (n - 1) % self.per_group);
        let d = self.s.read(self.table + g as u64 * self.dsize as u64, self.dsize)?;
        let table = le32(&d, 8) as u64 | if self.dsize >= 64 { (le32(&d, 0x28) as u64) << 32 } else { 0 };
        self.s.read(table * self.bs + i as u64 * self.isize as u64, self.isize)
    }
    fn is_link(ino: &[u8]) -> bool {
        le16(ino, 0) >> 12 == 10
    }
    fn data(&self, ino: &[u8]) -> R<Vec<u8>> {
        let size = le32(ino, 4) as usize | (le32(ino, 0x6c) as usize) << 32;
        let flags = le32(ino, 0x20);
        if flags & 0x80000 == 0 && size <= 60 && (Self::is_link(ino) || flags & 0x10000000 != 0) {
            return Ok(ino[40..40 + size].to_vec());
        }
        if flags & 0x80000 == 0 {
            return fail("ext4: a file without extents");
        }
        let mut out = vec![0; size];
        self.extents(&ino[40..100], &mut out)?;
        Ok(out)
    }
    fn extents(&self, node: &[u8], out: &mut [u8]) -> R<()> {
        if le16(node, 0) != 0xf30a {
            return fail("ext4: a bad extent tree");
        }
        for e in node[12..].chunks_exact(12).take(le16(node, 2) as usize) {
            if le16(node, 6) > 0 {
                let at = le32(e, 4) as u64 | (le16(e, 8) as u64) << 32;
                self.extents(&self.s.read(at * self.bs, self.bs as usize)?, out)?;
                continue;
            }
            let (first, n) = (le32(e, 0) as u64 * self.bs, le16(e, 4) as u64);
            if n <= 32768 && first < out.len() as u64 {
                let to = (first + n * self.bs).min(out.len() as u64); // (n > 32768: allocated and never written, zeros)
                self.s.fill((le32(e, 8) as u64 | (le16(e, 6) as u64) << 32) * self.bs, &mut out[first as usize..to as usize])?;
            }
        }
        Ok(())
    }
    fn entry(&self, dir: &[u8], name: &str) -> R<Option<u32>> {
        for b in self.data(dir)?.chunks(self.bs as usize) {
            let mut p = 0;
            while p + 8 <= b.len() && le16(b, p + 4) >= 8 {
                let n = b[p + 6] as usize;
                if le32(b, p) != 0 && b.get(p + 8..p + 8 + n) == Some(name.as_bytes()) {
                    return Ok(Some(le32(b, p)));
                }
                p += le16(b, p + 4) as usize;
            }
        }
        Ok(None)
    }
    pub fn read(&self, path: &str) -> R<Vec<u8>> {
        self.follow(path, 8)
    }
    fn follow(&self, path: &str, links: u32) -> R<Vec<u8>> {
        let mut ino = self.inode(2)?;
        let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
        for (i, p) in parts.iter().enumerate() {
            ino = self.inode(self.entry(&ino, p)?.ok_or_else(|| other(format!("no {path}")))?)?;
            if Self::is_link(&ino) {
                if links == 0 {
                    return fail(format!("{path}: too many links"));
                }
                let to = text(&self.data(&ino)?);
                let above = if to.starts_with('/') { String::new() } else { parts[..i].join("/") };
                return self.follow(&format!("{above}/{to}/{}", parts[i + 1..].join("/")), links - 1);
            }
        }
        self.data(&ino)
    }
}
