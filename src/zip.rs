//! ZIP archives (ZIP64 too): what the IPSW, Google's factory image and the camera's package are.
use crate::{num::*, source::Source, stop::{Progress, R, fail, other}};
use flate2::write::DeflateDecoder;
use std::io::Write;

pub struct Entry {
    pub name: String,
    pub method: u16,
    pub crc: u32,
    pub packed: u64,
    pub size: u64,
    header: u64,
}

pub struct Zip {
    source: Source,
    pub entries: Vec<Entry>,
}

impl Zip {
    pub fn open(source: Source) -> R<Zip> {
        let n = source.size.min(65557 + 76);
        let tail = source.read(source.size - n, n as usize)?;
        let end = memchr::memmem::rfind(&tail, b"PK\x05\x06").filter(|&p| p + 22 <= tail.len()).ok_or_else(|| other("not a ZIP archive"))?;
        let (mut size, mut at) = (le32(&tail, end + 12) as u64, le32(&tail, end + 16) as u64);
        if let Some(p) = memchr::memmem::rfind(&tail[..end], b"PK\x06\x06").filter(|&p| p + 56 <= tail.len()) {
            (size, at) = (le64(&tail, p + 40), le64(&tail, p + 48));
        }
        let cd = source.read(at, size as usize)?;
        let (mut p, mut entries) = (0, vec![]);
        while p + 46 <= cd.len() && cd[p..p + 4] == *b"PK\x01\x02" {
            let (nl, el, cl) = (le16(&cd, p + 28) as usize, le16(&cd, p + 30) as usize, le16(&cd, p + 32) as usize);
            if p + 46 + nl + el > cd.len() {
                return fail("a bad ZIP archive");
            }
            let mut e = Entry { name: String::from_utf8_lossy(&cd[p + 46..p + 46 + nl]).into_owned(), method: le16(&cd, p + 10), crc: le32(&cd, p + 16),
                packed: le32(&cd, p + 20) as u64, size: le32(&cd, p + 24) as u64, header: le32(&cd, p + 42) as u64 };
            let (extra, mut q) = (&cd[p + 46 + nl..p + 46 + nl + el], 0);
            while q + 4 <= extra.len() {
                let (tag, n) = (le16(extra, q), le16(extra, q + 2) as usize);
                if tag == 1 {
                    let mut at = q + 4;
                    for v in [&mut e.size, &mut e.packed, &mut e.header] {
                        if *v == 0xffffffff && at + 8 <= extra.len() {
                            *v = le64(extra, at);
                            at += 8;
                        }
                    }
                }
                q += 4 + n;
            }
            entries.push(e);
            p += 46 + nl + el + cl;
        }
        Ok(Zip { source, entries })
    }

    pub fn find(&self, name: &str) -> R<&Entry> {
        self.entries.iter().find(|e| e.name == name).ok_or_else(|| other(format!("no {name} in the archive")))
    }
    /// an entry's bytes as they lie in the archive
    pub fn raw(&self, e: &Entry) -> R<Source> {
        let h = self.source.read(e.header, 30)?;
        self.source.part(e.header + 30 + le16(&h, 26) as u64 + le16(&h, 28) as u64, e.packed)
    }
    pub fn unpack(&self, e: &Entry, out: impl Write, progress: Progress) -> R<()> {
        let mut s = self.raw(e)?.stream(0, e.packed)?;
        let (mut piece, mut out) = (vec![0; 1 << 20], Check { out, crc: crc32fast::Hasher::new() });
        let mut run = |out: &mut dyn Write| -> R<()> {
            while s.left() > 0 {
                let n = (piece.len() as u64).min(s.left()) as usize;
                s.fill(&mut piece[..n])?;
                out.write_all(&piece[..n])?;
                progress(e.packed - s.left(), e.packed)?;
            }
            Ok(())
        };
        match e.method {
            0 => run(&mut out)?,
            8 => {
                let mut z = DeflateDecoder::new(&mut out);
                run(&mut z)?;
                z.finish()?;
            }
            _ => return fail(format!("{}: packed in an unknown way", e.name)),
        }
        out.out.flush()?;
        if out.crc.finalize() != e.crc {
            return fail(format!("{} did not arrive whole", e.name));
        }
        Ok(())
    }
    pub fn get(&self, name: &str) -> R<Vec<u8>> {
        let mut out = vec![];
        self.unpack(self.find(name)?, &mut out, &|_, _| Ok(()))?;
        Ok(out)
    }
}

struct Check<W> {
    out: W,
    crc: crc32fast::Hasher,
}
impl<W: Write> Write for Check<W> {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.out.write_all(b)?;
        self.crc.update(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.out.flush()
    }
}
