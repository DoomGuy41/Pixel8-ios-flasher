//! Reading an APFS volume of a disk image, whole, into tables in one pass of its trees: iOS has some 300000 files, and looking each one
//! up in the trees takes minutes. Every block's checksum is checked, or its SHA-256 in a sealed volume.
use crate::{aea::sha256, codec, num::*, source::Source, stop::{At, R, fail, other}};
use std::{collections::HashMap, io::Write, path::Path, sync::Arc};

pub const DIR: u32 = 0o040000;
pub const REG: u32 = 0o100000;
pub const LNK: u32 = 0o120000;
pub fn kind(mode: u32) -> u32 {
    mode & 0o170000
}
pub const ROOT: u64 = 2;

/// Where a file's bytes are, and how they are packed.
pub struct Data {
    source: Arc<Source>,
    bs: u64,
    pub size: u64,
    extents: Vec<(u64, u64, u64)>, // (place in the file, length, block)
    packed: u32,                   // decmpfs' type, 0: as it is
    attr: Vec<u8>,                 // the packed bytes, when the attribute holds them
    fork: u64,                     // the size of the resource fork, when that does
}

fn stream(source: &Source, bs: u64, size: u64, extents: &[(u64, u64, u64)]) -> R<Vec<u8>> {
    let mut out = vec![0; size as usize];
    for &(at, n, block) in extents {
        let n = n.min(size.saturating_sub(at));
        if n > 0 && (block > 0 || bs == 1) {
            source.fill(block * bs, &mut out[at as usize..(at + n) as usize])?; // (block 0: a hole)
        }
    }
    Ok(out)
}

impl Data {
    pub fn read(&self) -> R<Vec<u8>> {
        match self.packed {
            0 => stream(&self.source, self.bs, self.size, &self.extents),
            3 | 9 | 11 | 13 => from_attribute(self.packed, &self.attr, self.size as usize),
            _ => from_fork(self.packed, &stream(&self.source, self.bs, self.fork, &self.extents)?, self.size as usize),
        }
    }
    /// the first bytes (no more than are there)
    pub fn head(&self, n: usize) -> R<Vec<u8>> {
        if self.packed == 0 {
            return stream(&self.source, self.bs, self.size.min(n as u64), &self.extents);
        }
        let mut all = self.read()?;
        all.truncate(n);
        Ok(all)
    }
}

fn piece(buf: &[u8], n: usize) -> R<Vec<u8>> {
    let mut out = if buf.first() == Some(&0xff) { buf[1..].to_vec() } else { codec::inflate(buf)? }; // (0xff: did not shrink)
    out.truncate(n);
    Ok(out)
}
fn lzfse_piece(buf: &[u8], n: usize) -> R<Vec<u8>> {
    if buf.first() == Some(&0xff) { Ok(buf[1..].iter().copied().take(n).collect()) } else { codec::lzfse(buf, n) }
}

fn from_attribute(packed: u32, attr: &[u8], size: usize) -> R<Vec<u8>> {
    match packed {
        9 if attr.len() == size => Ok(attr.to_vec()),
        9 => Ok(attr.iter().copied().skip(1).take(size).collect()),
        3 => piece(attr, size),
        11 => lzfse_piece(attr, size),
        _ => codec::lzbitmap(attr, size),
    }
}

/// 64 KB pieces, each packed by itself, in a resource fork
fn from_fork(packed: u32, fork: &[u8], size: usize) -> R<Vec<u8>> {
    let (count, mut out) = (size.div_ceil(65536), Vec::with_capacity(size));
    let short = || other("a compressed file is cut short");
    let mut table = vec![];
    if packed == 14 {
        if fork.len() < 4 * (count + 1) {
            return Err(short());
        }
        table.extend((0..count).map(|i| (le32(fork, 4 * i) as usize, le32(fork, 4 * i + 4) as usize)));
    } else {
        let base = if fork.len() < 16 { return Err(short()) } else { be32(fork, 0) as usize + 4 };
        if fork.len() < base + 4 + 8 * count || le32(fork, base) as usize != count {
            return Err(short());
        }
        table.extend((0..count).map(|i| (base + le32(fork, base + 4 + 8 * i) as usize, le32(fork, base + 8 + 8 * i) as usize)).map(|(a, n)| (a, a + n)));
    }
    for (from, to) in table {
        let (p, n) = (fork.get(from..to).ok_or_else(short)?, 65536.min(size - out.len()));
        out.extend(match packed {
            4 => piece(p, n)?,
            10 => p[..n.min(p.len())].to_vec(),
            12 => lzfse_piece(p, n)?,
            14 => codec::lzbitmap(p, n)?,
            _ => return fail(format!("a file compressed in an unknown way ({packed})")),
        });
    }
    if out.len() == size { Ok(out) } else { Err(short()) }
}

pub enum What {
    Other,
    Link(String),
    File(Arc<Data>),
}
pub struct Node {
    pub mode: u32,
    pub uid: u32,
    pub gid: u32,
    pub what: What,
}
/// A volume's files, or some of them.
#[derive(Default)]
pub struct Files {
    pub nodes: HashMap<u64, Node>,
    pub children: HashMap<u64, Vec<(String, u64)>>, // sorted
}

fn fletcher64(b: &[u8]) -> u64 {
    let (mut s1, mut s2) = (0u64, 0u64);
    for w in b.chunks_exact(4) {
        s1 += le32(w, 0) as u64;
        s2 += s1;
    }
    let m = 0xffffffff;
    let c1 = m - (s1 % m + s2 % m) % m;
    (m - (s1 % m + c1) % m) << 32 | c1
}
fn sound(b: &[u8]) -> bool {
    fletcher64(&b[8..]) == le64(b, 0)
}

struct Disk {
    source: Arc<Source>,
    bs: usize,
}
impl Disk {
    fn raw(&self, at: u64) -> R<Vec<u8>> {
        self.source.read(at * self.bs as u64, self.bs)
    }
    fn block(&self, at: u64) -> R<Vec<u8>> {
        let b = self.raw(at)?;
        if sound(&b) { Ok(b) } else { fail(format!("the disk image is damaged (block {at})")) }
    }
}

const HASHED: u32 = 0x80;
const PHYSICAL: u32 = 0x10;

/// Every entry of a B-tree, in order. `resolve`: from a node's id to its block, for a tree whose nodes move.
fn each(disk: &Disk, root: u64, resolve: Option<&HashMap<u64, u64>>, take: &mut dyn FnMut(&[u8], &[u8])) -> R<()> {
    let find = |id: u64| match resolve {
        Some(m) => m.get(&id).copied().ok_or_else(|| other(format!("object {id} is not in the image's map"))),
        None => Ok(id),
    };
    let at = find(root)?;
    let b = disk.raw(at)?;
    let info = b.len() - 40;
    let bare = b[..32].iter().all(|&c| c == 0) && le16(&b, 32) & 0x10 != 0 && le32(&b, info) & 0x100 != 0; // (a sealed tree's: no header)
    if !bare && !sound(&b) {
        return fail(format!("the disk image is damaged (block {at})"));
    }
    let (flags, ks, vs) = (le32(&b, info), le32(&b, info + 8) as usize, le32(&b, info + 12) as usize);
    let node = |id: u64, sum: Option<&[u8]>| -> R<Vec<u8>> {
        let at = if flags & PHYSICAL != 0 { id } else { find(id)? };
        let b = if bare { disk.raw(at)? } else { disk.block(at)? };
        if sum.is_some_and(|s| sha256(&b)[..] != *s) {
            return fail(format!("the disk image is damaged (block {at})"));
        }
        Ok(b)
    };
    fn walk(b: &[u8], root: u64, tree: (u32, usize, usize), node: &dyn Fn(u64, Option<&[u8]>) -> R<Vec<u8>>, take: &mut dyn FnMut(&[u8], &[u8])) -> R<()> {
        let (flags, ks, vs) = tree;
        let (nf, count) = (le16(b, 32), le32(b, 36) as usize);
        let toc = 56 + le16(b, 40) as usize;
        let (keys, end, leaf) = (toc + le16(b, 42) as usize, b.len() - if nf & 1 != 0 { 40 } else { 0 }, nf & 2 != 0);
        for i in 0..count {
            let (ko, kl, vo, vl) = if nf & 4 != 0 {
                (le16(b, toc + 4 * i) as usize, ks, le16(b, toc + 4 * i + 2) as usize, if leaf { vs } else if nf & 8 != 0 { 40 } else { 8 })
            } else {
                let e = |k| le16(b, toc + 8 * i + k) as usize;
                (e(0), e(2), e(4), e(6))
            };
            let bad = || other("the disk image is damaged (a node)");
            let k = b.get(keys + ko..keys + ko + kl).ok_or_else(bad)?;
            let v = if vo == 0xffff { &[][..] } else { b.get(end.wrapping_sub(vo)..end.wrapping_sub(vo) + vl).ok_or_else(bad)? };
            if leaf {
                take(k, v);
            } else if v.len() < 8 {
                return Err(bad());
            } else if flags & HASHED != 0 {
                walk(&node(le64(v, 0) + root, Some(v.get(8..40).ok_or_else(bad)?))?, root, tree, node, take)?;
            } else {
                walk(&node(le64(v, 0), None)?, root, tree, node, take)?;
            }
        }
        Ok(())
    }
    walk(&b, root, (flags, ks, vs), &node, take)
}

/// an object map: each object's newest place, at `until` or before
fn map(disk: &Disk, at: u64, until: u64) -> R<HashMap<u64, u64>> {
    let mut out: HashMap<u64, (u64, u64)> = HashMap::new();
    each(disk, le64(&disk.block(at)?, 48), None, &mut |k, v| {
        let (oid, xid) = (le64(k, 0), le64(k, 8));
        if v.len() >= 16 && xid <= until && out.get(&oid).is_none_or(|o| o.0 <= xid) {
            out.insert(oid, (xid, le64(v, 8)));
        }
    })?;
    Ok(out.into_iter().map(|(k, v)| (k, v.1)).collect())
}

struct Inode {
    mode: u32,
    uid: u32,
    gid: u32,
    stream: u64,
    size: Option<u64>,
}

pub fn open(path: &Path) -> R<Files> {
    let source = Arc::new(Source::file(path)?);
    let head = source.read(0, 4096)?;
    let bs = le32(&head, 36) as usize;
    if head[32..36] != *b"NXSB" || !(4096..=65536).contains(&bs) || !bs.is_power_of_two() {
        return fail(format!("{}: not an APFS image", path.display()));
    }
    let disk = Disk { source: source.clone(), bs };
    // the newest superblock among the checkpoints
    let mut sb = disk.block(0)?;
    let (count, base) = (le32(&sb, 104) as u64, le64(&sb, 112));
    for i in 0..count {
        let b = disk.raw(base + i)?;
        if sound(&b) && b[32..36] == *b"NXSB" && le64(&b, 8) == 1 && le32(&b, 24) & 0xffff == 1 && le64(&b, 16) > le64(&sb, 16) {
            sb = b;
        }
    }
    let omap = map(&disk, le64(&sb, 160), le64(&sb, 16))?;
    for i in 0..100 {
        let Some(&at) = omap.get(&le64(&sb, 184 + 8 * i)) else { continue };
        let v = disk.block(at)?;
        if v[32..36] == *b"APSB" {
            let files = volume(&disk, &v)?;
            if files.nodes.contains_key(&ROOT) {
                return Ok(files);
            }
        }
    }
    fail(format!("{}: no volume in it", path.display()))
}

fn volume(disk: &Disk, v: &[u8]) -> R<Files> {
    let omap = map(disk, le64(v, 128), u64::MAX)?;
    let mut inodes: HashMap<u64, Inode> = HashMap::new();
    let mut out = Files::default();
    let mut attrs: HashMap<(u64, u8), (u16, Vec<u8>)> = HashMap::new();
    let mut ext: HashMap<u64, Vec<(u64, u64, u64)>> = HashMap::new();
    const LEN: u64 = 0x00ffffffffffffff;
    each(disk, le64(v, 136), Some(&omap), &mut |k, x| {
        let head = le64(k, 0);
        let oid = head & 0x0fffffffffffffff;
        match head >> 60 {
            3 if x.len() >= 92 => {
                // the extended fields: the data stream's size is in the one of type 8
                let (n, mut at, mut size) = (if x.len() >= 96 { le16(x, 92) as usize } else { 0 }, 0, None);
                at += 96 + 4 * n;
                for i in 0..n {
                    let (t, len) = (x[96 + 4 * i], le16(x, 98 + 4 * i) as usize);
                    if t == 8 {
                        size = Some(le64(x, at));
                    }
                    at += len.next_multiple_of(8);
                }
                inodes.insert(oid, Inode { mode: le16(x, 80) as u32, uid: le32(x, 72), gid: le32(x, 76), stream: le64(x, 8), size });
            }
            9 if x.len() >= 8 => {
                let n = (le32(k, 8) & 0x3ff) as usize;
                out.children.entry(oid).or_default().push((text(&k[12..12 + n]), le64(x, 0)));
            }
            4 if x.len() >= 4 => {
                let which = match &k[10..10 + le16(k, 8) as usize] {
                    b"com.apple.decmpfs\0" => 0,
                    b"com.apple.ResourceFork\0" => 1,
                    b"com.apple.fs.symlink\0" => 2,
                    _ => return,
                };
                attrs.insert((oid, which), (le16(x, 0), x[4..4 + le16(x, 2) as usize].to_vec()));
            }
            8 if x.len() >= 16 => ext.entry(oid).or_default().push((le64(k, 8), le64(x, 0) & LEN, le64(x, 8))),
            _ => {}
        }
    })?;
    if le64(v, 56) & 0x20 != 0 && le64(v, 0x408) != 0 {
        // a sealed volume's extents are in a tree of their own
        each(disk, le64(v, 0x408), None, &mut |k, x| ext.entry(le64(k, 0)).or_default().push((le64(k, 8), le64(x, 0) & LEN, le64(x, 8))))?;
    }
    out.children.values_mut().for_each(|c| c.sort());
    let bs = disk.bs as u64;
    let places = |sid: u64| ext.get(&sid).cloned().unwrap_or_default();
    // an attribute's value, whether it is in the record or in a stream
    let value = |oid: u64, which: u8| -> R<Option<Vec<u8>>> {
        Ok(match attrs.get(&(oid, which)) {
            None => None,
            Some((flags, x)) if flags & 1 != 0 => Some(stream(&disk.source, bs, le64(x, 8), &places(le64(x, 0)))?),
            Some((_, x)) => Some(x.clone()),
        })
    };
    for (oid, i) in inodes {
        let what = match kind(i.mode) {
            LNK => What::Link(text(&value(oid, 2)?.ok_or_else(|| other("a link without a target"))?)),
            REG => {
                let plain = |size, extents| Data { source: disk.source.clone(), bs, size, extents, packed: 0, attr: vec![], fork: 0 };
                let head = value(oid, 0)?.filter(|h| h.len() >= 16 && h[..4] == *b"fpmc");
                What::File(Arc::new(match head {
                    None => plain(i.size.unwrap_or(0), if i.size.is_some() { places(i.stream) } else { vec![] }),
                    Some(h) => {
                        let mut d = plain(le64(&h, 8), vec![]);
                        d.packed = le32(&h, 4);
                        if [3, 9, 11, 13].contains(&d.packed) {
                            d.attr = h[16..].to_vec();
                        } else {
                            let (flags, x) = attrs.get(&(oid, 1)).ok_or_else(|| other(format!("file {oid} has no data")))?;
                            if flags & 1 == 0 {
                                return fail(format!("file {oid} has its data in an unknown place"));
                            }
                            (d.extents, d.fork) = (places(le64(x, 0)), le64(x, 8));
                        }
                        d
                    }
                }))
            }
            _ => What::Other,
        };
        out.nodes.insert(oid, Node { mode: i.mode, uid: i.uid, gid: i.gid, what });
    }
    Ok(out)
}

impl Files {
    /// f(path, node) for everything, directories before what is in them
    pub fn walk<'a>(&'a self, f: &mut dyn FnMut(&str, u64, &'a Node) -> R<()>) -> R<()> {
        self.below(ROOT, "", f)
    }
    fn below<'a>(&'a self, oid: u64, path: &str, f: &mut dyn FnMut(&str, u64, &'a Node) -> R<()>) -> R<()> {
        for (name, child) in self.children.get(&oid).into_iter().flatten() {
            let node = self.nodes.get(child).ok_or_else(|| other(format!("the image has no file for {path}{name}")))?;
            f(&format!("{path}{name}"), *child, node)?;
            if kind(node.mode) == DIR {
                self.below(*child, &format!("{path}{name}/"), f)?;
            }
        }
        Ok(())
    }

    fn find(&self, path: &str, depth: usize) -> Option<&Node> {
        let (mut oid, mut done) = (ROOT, vec![]);
        let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
        for (n, part) in parts.iter().enumerate() {
            let c = self.children.get(&oid)?;
            oid = c[c.binary_search_by(|e| e.0.as_str().cmp(part)).ok()?].1;
            if let What::Link(to) = &self.nodes.get(&oid)?.what {
                if depth > 20 {
                    return None;
                }
                let mut at: Vec<&str> = if to.starts_with('/') { vec![] } else { done };
                for p in to.split('/') {
                    match p {
                        "" | "." => {}
                        ".." => drop(at.pop()),
                        p => at.push(p),
                    }
                }
                at.extend(&parts[n + 1..]);
                return self.find(&at.join("/"), depth + 1);
            }
            done.push(*part);
        }
        self.nodes.get(&oid)
    }
    pub fn file(&self, path: &str) -> Option<&Arc<Data>> {
        if let What::File(d) = &self.find(path, 0)?.what { Some(d) } else { None }
    }
    pub fn read(&self, path: &str) -> R<Vec<u8>> {
        self.file(path).ok_or_else(|| other(format!("this iOS has no {path}")))?.read()
    }
    /// what a directory holds (none if there is no such directory; links on the way to it are not followed)
    pub fn names(&self, path: &str) -> impl Iterator<Item = &str> {
        let mut oid = Some(ROOT);
        for part in path.split('/') {
            oid = oid.and_then(|o| self.children.get(&o)).and_then(|c| c.binary_search_by(|e| e.0.as_str().cmp(part)).ok().map(|i| c[i].1));
        }
        oid.and_then(|o| self.children.get(&o)).into_iter().flatten().map(|e| e.0.as_str())
    }

    // ---- some of a volume's files in a file of their own, for the rest to be deleted

    /// everything but what is below `without`: the bytes into `data`, the tables into `list`
    pub fn keep(&self, data: &Path, list: &Path, without: &str) -> R<()> {
        let (mut f, mut at, mut l) = (std::io::BufWriter::with_capacity(1 << 20, std::fs::File::create(data).at(data)?), 0u64, vec![]);
        self.walk(&mut |path, _, node| {
            if path.starts_with(without) {
                return Ok(());
            }
            let (from, mut size, mut link) = (at, 0, "");
            match &node.what {
                What::File(d) => {
                    let b = d.read()?;
                    f.write_all(&b).at(data)?;
                    size = b.len() as u64;
                    at += size;
                }
                What::Link(t) => link = t,
                What::Other => {}
            }
            l.push(serde_json::json!([path, node.mode, node.uid, node.gid, from, size, link]));
            Ok(())
        })?;
        f.flush().at(data)?;
        std::fs::write(list, serde_json::to_vec(&l).unwrap()).at(list)
    }
    pub fn kept(data: &Path, list: &Path) -> R<Files> {
        let source = Arc::new(Source::file(data)?);
        let l: Vec<serde_json::Value> = serde_json::from_slice(&std::fs::read(list).at(list)?).map_err(other)?;
        let (mut out, mut ids) = (Files::default(), HashMap::from([(String::new(), ROOT)]));
        out.nodes.insert(ROOT, Node { mode: DIR | 0o755, uid: 0, gid: 0, what: What::Other });
        for (i, e) in l.iter().enumerate() {
            let (path, n) = (e[0].as_str().unwrap_or(""), |k: usize| e[k].as_u64().unwrap_or(0));
            let (oid, (above, name)) = (ROOT + 1 + i as u64, path.rsplit_once('/').unwrap_or(("", path)));
            let what = match kind(n(1) as u32) {
                LNK => What::Link(e[6].as_str().unwrap_or("").into()),
                REG => What::File(Arc::new(Data { source: source.clone(), bs: 1, size: n(5), extents: vec![(0, n(5), n(4))], packed: 0, attr: vec![], fork: 0 })),
                _ => What::Other,
            };
            out.children.entry(*ids.get(above).ok_or_else(|| other("a bad list of files"))?).or_default().push((name.into(), oid));
            out.nodes.insert(oid, Node { mode: n(1) as u32, uid: n(2) as u32, gid: n(3) as u32, what });
            ids.insert(path.into(), oid);
        }
        out.children.values_mut().for_each(|c| c.sort());
        Ok(out)
    }
}
