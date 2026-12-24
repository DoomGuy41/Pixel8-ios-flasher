//! An APFS container with one read-only volume, laid out once as Apple's newfs_apfs and a single transaction would leave it: the
//! container superblock, the checkpoint (its map, the space manager with its internal pool, the reaper, the two free queues), the object
//! maps, the volume's trees, then the files' data. Files are kept compressed where that saves blocks: a small one whole in its decmpfs
//! attribute (type 3), a bigger one in 64 KB pieces in its resource fork (type 4). The same input gives the same image, byte for byte.
//! (The space manager's layout is taken from linux-apfs/apfsprogs' mkapfs.)
use crate::{aea::sha256, apfs::{DIR, LNK, REG, kind}, codec, num::*, pool, stop::{Progress, R, fail}};
use std::{collections::{BTreeMap, HashMap}, ops::Range};
use unicode_normalization::UnicodeNormalization;

pub const BS: usize = 4096;
const B: u64 = BS as u64;
const XID: u64 = 1;
const RESERVED: u64 = 1024; // the first object id that is not reserved
const T_BTREE: u32 = 2;
const T_BTNODE: u32 = 3;
const T_OMAP: u32 = 0xb;
const T_FSTREE: u32 = 0xe;
const T_BLOCKREF: u32 = 0xf;
const T_SNAPMETA: u32 = 0x10;
const EPHEMERAL: u32 = 0x80000000;
const PHYSICAL: u32 = 0x40000000;

/// What an image is written to: any place, in any order; what is never written reads as zeros.
pub trait Out {
    fn write(&mut self, at: u64, data: &[u8]) -> R<()>;
    fn size(&mut self, size: u64) -> R<()>;
}
impl Out for Vec<u8> {
    fn write(&mut self, at: u64, data: &[u8]) -> R<()> {
        let at = at as usize;
        if self.len() < at + data.len() {
            self.resize(at + data.len(), 0);
        }
        self[at..at + data.len()].copy_from_slice(data);
        Ok(())
    }
    fn size(&mut self, size: u64) -> R<()> {
        self.resize(size as usize, 0);
        Ok(())
    }
}

/// A file to be put in: its size, and its bytes when they are asked for, in whatever thread.
pub trait Content: Send + Sync {
    fn size(&self) -> u64;
    fn read(&self) -> R<Vec<u8>>;
    /// compressed where that helps (not: firmware a driver uses where it lies in memory)
    fn pack(&self) -> bool {
        true
    }
}

pub enum Body {
    Dir(BTreeMap<String, Item>),
    Link(String),
    File(Box<dyn Content>),
}
pub struct Item {
    pub mode: u32,
    pub body: Body,
}

fn seal(b: &mut [u8], oid: u64, kind: u32, sub: u32) {
    put64(b, 8, oid);
    put64(b, 16, XID);
    put32(b, 24, kind);
    put32(b, 28, sub);
    let (mut s1, mut s2) = (0u64, 0u64);
    for w in b[8..].chunks_exact(4) {
        s1 = (s1 + le32(w, 0) as u64) % 0xffffffff;
        s2 = (s2 + s1) % 0xffffffff;
    }
    let c1 = 0xffffffff - (s1 + s2) % 0xffffffff;
    let c2 = 0xffffffff - (s1 + c1) % 0xffffffff;
    put64(b, 0, c2 << 32 | c1);
}

/// A directory entry's hash: CRC-32C, not inverted at the end, of the name decomposed, as UTF-32.
fn name_hash(name: &str) -> u32 {
    let mut h = !0u32;
    for c in name.nfd() {
        for b in (c as u32).to_le_bytes() {
            h ^= b as u32;
            for _ in 0..8 {
                h = h >> 1 ^ if h & 1 != 0 { 0x82f63b78 } else { 0 };
            }
        }
    }
    h & 0x3fffff
}

// ---- b-trees

type Record = (Vec<u8>, Vec<u8>);
/// Laid out from records already in order, leaves first, full nodes.
struct Tree {
    sub: u32,
    storage: u32,
    fixed: Option<(usize, usize)>,
    flags: u32,
    records: Vec<Record>,
    levels: Vec<Vec<Range<usize>>>, // leaves first: each node's records, or its nodes of the level below
}
impl Tree {
    fn new(sub: u32, storage: u32, fixed: Option<(usize, usize)>, flags: u32, records: Vec<Record>) -> Tree {
        let mut t = Tree { sub, storage, fixed, flags, levels: vec![], records };
        loop {
            let level = t.levels.len();
            let count = if level == 0 { t.records.len() } else { t.levels[level - 1].len() };
            let (mut nodes, mut from, mut kv) = (vec![], 0, 0);
            for i in 0..count {
                let n = if level == 0 { t.records[i].0.len() + t.records[i].1.len() } else { t.first(level - 1, i).len() + 8 };
                // (every node is sized as though it were the root, with its 40 bytes about the tree)
                if i > from && 56 + t.toc(i - from + 1, level == 0) + kv + n > BS - 40 {
                    nodes.push(from..i);
                    (from, kv) = (i, 0);
                }
                kv += n;
            }
            nodes.push(from..count);
            let done = nodes.len() == 1;
            t.levels.push(nodes);
            if done {
                return t;
            }
        }
    }
    /// a node's first key
    fn first(&self, level: usize, i: usize) -> &[u8] {
        let at = self.levels[level][i].start;
        if level == 0 { &self.records[at].0 } else { self.first(level - 1, at) }
    }
    fn toc(&self, n: usize, leaf: bool) -> usize {
        match self.fixed {
            Some((k, v)) => (BS - 56) / (k + if leaf { v } else { 8 } + 4) * 4, // (its whole table up front, as newfs_apfs makes it)
            None => n.max(8).next_multiple_of(8) * 8,
        }
    }
    fn count(&self) -> u64 {
        self.levels.iter().map(|l| l.len() as u64).sum()
    }
    /// The nodes, root first, at consecutive blocks from `at` with consecutive ids from `oid`.
    fn build(&self, at: u64, oid: u64, put: &mut dyn FnMut(u64, &[u8]) -> R<()>) -> R<()> {
        let (longest_k, longest_v) = (self.records.iter().map(|r| r.0.len()).max().unwrap_or(0), self.records.iter().map(|r| r.1.len()).max().unwrap_or(0));
        let mut n = 0;
        for level in (0..self.levels.len()).rev() {
            let below = n + self.levels[level].len() as u64;
            for node in &self.levels[level] {
                let root = level + 1 == self.levels.len();
                let mut b = [0; BS];
                let (toc, end) = (self.toc(node.len(), level == 0), BS - if root { 40 } else { 0 });
                let (keys, mut ko, mut vo) = (56 + toc, 0, 0);
                for (e, i) in node.clone().enumerate() {
                    let child = (oid + below + i as u64).to_le_bytes();
                    let (k, v) = if level == 0 { (&self.records[i].0[..], &self.records[i].1[..]) } else { (self.first(level - 1, i), &child[..]) };
                    vo += v.len();
                    if keys + ko + k.len() + vo > end {
                        return fail("a node of the image overflows");
                    }
                    b[keys + ko..keys + ko + k.len()].copy_from_slice(k);
                    b[end - vo..end - vo + v.len()].copy_from_slice(v);
                    if self.fixed.is_some() {
                        put16(&mut b, 56 + 4 * e, ko as u16);
                        put16(&mut b, 58 + 4 * e, vo as u16);
                    } else {
                        [ko, k.len(), vo, v.len()].iter().enumerate().for_each(|(j, &x)| put16(&mut b, 56 + 8 * e + 2 * j, x as u16));
                    }
                    ko += k.len();
                }
                put16(&mut b, 32, root as u16 | ((level == 0) as u16) << 1 | (self.fixed.is_some() as u16) << 2);
                put16(&mut b, 34, level as u16);
                put32(&mut b, 36, node.len() as u32);
                [0, toc, ko, end - vo - keys - ko, 0xffff, 0, 0xffff, 0].iter().enumerate().for_each(|(j, &x)| put16(&mut b, 40 + 2 * j, x as u16));
                if root {
                    let (k, v) = self.fixed.unwrap_or((0, 0));
                    let (lk, lv) = self.fixed.unwrap_or((longest_k, longest_v));
                    [self.flags as usize, BS, k, v, lk, lv].iter().enumerate().for_each(|(j, &x)| put32(&mut b, BS - 40 + 4 * j, x as u32));
                    put64(&mut b, BS - 16, self.records.len() as u64);
                    put64(&mut b, BS - 8, self.count());
                }
                seal(&mut b, oid + n, self.storage | if root { T_BTREE } else { T_BTNODE }, self.sub);
                put(at + n, &b)?;
                n += 1;
            }
        }
        Ok(())
    }
}

// ---- the volume

/// how a file is kept
enum Kept {
    Empty,
    Plain,          // its data in a stream of its own id
    Inline(Vec<u8>), // the packed bytes
    Fork(u64, u64), // the resource fork's stream, its size
}
struct Entry<'a> {
    name: &'a str,
    mode: u32,
    parent: u64,
    children: u32,
    size: u64,
    kept: Kept,
    body: &'a Body,
}

fn cat(parts: &[&[u8]]) -> Vec<u8> {
    parts.concat()
}
fn q(v: &[u64]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}
fn key(oid: u64, t: u64) -> [u8; 8] {
    (oid | t << 60).to_le_bytes()
}

/// ('inline', 'fork' or nothing: best left alone)
enum Best {
    Inline(Vec<u8>),
    Fork(Vec<u8>),
    Plain(Vec<u8>),
}
fn best(data: Vec<u8>) -> Best {
    if data.len() <= 65536 {
        let z = codec::deflate(&data);
        if 16 + z.len() <= 3804 {
            return Best::Inline(z);
        }
    }
    let fork = fork(&data);
    if fork.len().div_ceil(BS) < data.len().div_ceil(BS) { Best::Fork(fork) } else { Best::Plain(data) }
}
/// An HFS resource fork whose one resource is a table of the 64 KB pieces, each zlib (or stored, after a 0xff).
fn fork(data: &[u8]) -> Vec<u8> {
    let pieces: Vec<Vec<u8>> = data.chunks(65536).map(|c| {
        let z = codec::deflate(c);
        if z.len() < c.len() { z } else { cat(&[&[0xff], c]) }
    }).collect();
    let table = 4 + 8 * pieces.len();
    let body = table + pieces.iter().map(|p| p.len()).sum::<usize>();
    let head: Vec<u8> = [0x100, 0x100 + 4 + body, 4 + body, 50].iter().flat_map(|&x| (x as u32).to_be_bytes()).collect();
    let mut out = Vec::with_capacity(0x100 + 4 + body + 50);
    out.extend(head);
    out.resize(0x100, 0);
    out.extend((body as u32).to_be_bytes());
    out.extend((pieces.len() as u32).to_le_bytes());
    let mut at = table;
    for p in &pieces {
        out.extend(words(&[at as u32, p.len() as u32]));
        at += p.len();
    }
    pieces.iter().for_each(|p| out.extend(p));
    // the resource map, as Apple's own for these forks: one 'cmpf' resource, id 1, no name
    let mut map = [0; 50];
    map[..16].copy_from_slice(&out[..16]);
    map[25] = 28;
    map[27] = 50;
    map[30..34].copy_from_slice(b"cmpf");
    map[37] = 10;
    map[39] = 1;
    map[40..42].fill(0xff);
    out.extend(map);
    out
}

struct Volume<'a> {
    entries: Vec<Entry<'a>>, // ids from 16 on, in order
    root: (u32, u32),        // its mode, its children
    next: u64,
    streams: Vec<(u64, u64, u64)>, // (id, blocks, size): the data, in its order
}
const FIRST: u64 = 16;

impl<'a> Volume<'a> {
    fn new(root: &'a Item) -> Volume<'a> {
        let mut v = Volume { entries: vec![], root: (root.mode, 0), next: 0, streams: vec![] };
        fn walk<'a>(v: &mut Volume<'a>, dir: &'a Item, parent: u64) -> u32 {
            let Body::Dir(c) = &dir.body else { return 0 };
            for (name, item) in c {
                let (i, oid) = (v.entries.len(), FIRST + v.entries.len() as u64);
                let size = if let Body::File(f) = &item.body { f.size() } else { 0 };
                v.entries.push(Entry { name, mode: item.mode, parent, children: 0, size, kept: Kept::Empty, body: &item.body });
                v.entries[i].children = walk(v, item, oid);
            }
            c.len() as u32
        }
        v.root.1 = walk(&mut v, root, 2);
        v.next = FIRST + v.entries.len() as u64;
        v
    }

    /// The files' data, packed by all cores and handed to keep(blocks) in order.
    fn data(&mut self, progress: Progress, keep: &mut dyn FnMut(&[u8]) -> R<()>) -> R<()> {
        let mut jobs: Vec<(Vec<usize>, u64)> = vec![(vec![], 0)];
        for (i, e) in self.entries.iter().enumerate() {
            if e.size > 0 {
                let last = jobs.last_mut().unwrap();
                if last.0.len() == 64 || last.1 > 1 << 23 {
                    jobs.push((vec![i], e.size));
                } else {
                    last.0.push(i);
                    last.1 += e.size;
                }
            }
        }
        let total = jobs.iter().map(|j| j.1).sum();
        let bodies: Vec<&Body> = self.entries.iter().map(|e| e.body).collect();
        let make = |j: usize| -> R<Vec<Best>> {
            jobs[j].0.iter().map(|&i| {
                let Body::File(f) = bodies[i] else { unreachable!() };
                let data = f.read()?;
                Ok(if f.pack() { best(data) } else { Best::Plain(data) })
            }).collect()
        };
        let mut done = 0;
        pool::ordered(jobs.len(), 2 * pool::workers(), make, |j, r| {
            for (&i, b) in jobs[j].0.iter().zip(r?) {
                let e = &mut self.entries[i];
                let (sid, data) = match b {
                    Best::Inline(z) => {
                        e.kept = Kept::Inline(z);
                        continue;
                    }
                    Best::Fork(d) => {
                        self.next += 1;
                        e.kept = Kept::Fork(self.next - 1, d.len() as u64);
                        (self.next - 1, d)
                    }
                    Best::Plain(d) if d.len() as u64 != e.size => return fail(format!("{}: {} bytes, not {}", e.name, d.len(), e.size)),
                    Best::Plain(d) => {
                        e.kept = Kept::Plain;
                        (FIRST + i as u64, d)
                    }
                };
                self.streams.push((sid, data.len().div_ceil(BS) as u64, data.len() as u64));
                keep(&data)?;
            }
            done += jobs[j].1;
            progress(done, total)
        })
    }

    /// Every record of the file-system tree, in order. places: each stream's (block, blocks)
    fn records(&self, places: &HashMap<u64, (u64, u64)>, when: u64) -> Vec<Record> {
        type Sorted = ((u64, u64, u64, Vec<u8>), Record); // (id, type, hash or offset, name)
        let mut out: Vec<Sorted> = Vec::with_capacity(self.entries.len() * 4);
        struct Inode<'a> { oid: u64, parent: u64, mode: u32, name: &'a str, links: u32, internal: u64, bsd: u32, stream: Option<Vec<u8>>, size: u64 }
        let inode = |i: Inode| -> Sorted {
            let mut v = q(&[i.parent, i.oid, when, when, when, when, i.internal]);
            v.extend(words(&[i.links, 0, 0, i.bsd, 0, 0, i.mode]));
            v.extend(i.size.to_le_bytes());
            let name = cat(&[i.name.as_bytes(), &[0]]);
            let mut fields = vec![(4u8, 2u8, name)];
            fields.extend(i.stream.map(|s| (8, 0x20, s)));
            v.extend((fields.len() as u16).to_le_bytes());
            v.extend((fields.iter().map(|f| f.2.len().next_multiple_of(8)).sum::<usize>() as u16).to_le_bytes());
            fields.iter().for_each(|f| v.extend([f.0, f.1, f.2.len() as u8, (f.2.len() >> 8) as u8]));
            for f in &fields {
                v.extend(&f.2);
                v.resize(v.len() + f.2.len().next_multiple_of(8) - f.2.len(), 0);
            }
            ((i.oid, 3, 0, vec![]), (key(i.oid, 3).to_vec(), v))
        };
        let entry = |parent: u64, name: &str, oid: u64, t: u16| -> Sorted {
            let enc = cat(&[name.as_bytes(), &[0]]);
            let h = name_hash(name) << 10;
            let k = cat(&[&key(parent, 9), &(h | enc.len() as u32).to_le_bytes(), &enc]);
            ((parent, 9, h as u64, enc), (k, cat(&[&q(&[oid, when]), &t.to_le_bytes()])))
        };
        let attribute = |oid: u64, name: &str, flags: u16, data: &[u8]| -> Sorted {
            let enc = cat(&[name.as_bytes(), &[0]]);
            let k = cat(&[&key(oid, 4), &(enc.len() as u16).to_le_bytes(), &enc]);
            ((oid, 4, 0, enc), (k, cat(&[&flags.to_le_bytes(), &(data.len() as u16).to_le_bytes(), data])))
        };
        let place = |sid: u64| places.get(&sid).copied().unwrap_or((0, 0));
        let about = |sid: u64, size: u64| q(&[size, place(sid).1 * B, 0, 0, 0]);
        let extent = |sid: u64| -> Sorted { ((sid, 8, 0, vec![]), (cat(&[&key(sid, 8), &[0; 8]]), q(&[place(sid).1 * B, place(sid).0, 0]))) };
        out.push(entry(1, "private-dir", 3, 4));
        out.push(entry(1, "root", 2, 4));
        let dir = |oid, mode, name, links| Inode { oid, parent: 1, mode, name, links, internal: 0x8000, bsd: 0, stream: None, size: 0 };
        out.push(inode(dir(2, self.root.0, "root", self.root.1)));
        out.push(inode(dir(3, DIR | 0o755, "private-dir", 0)));
        for (i, e) in self.entries.iter().enumerate() {
            let oid = FIRST + i as u64;
            let mut me = Inode { oid, parent: e.parent, mode: e.mode, name: e.name, links: 1, internal: 0x8000, bsd: 0, stream: None, size: 0 };
            let t = match e.body {
                Body::Dir(_) => {
                    me.links = e.children;
                    4
                }
                Body::Link(to) => {
                    out.push(attribute(oid, "com.apple.fs.symlink", 6, &cat(&[to.as_bytes(), &[0]])));
                    10
                }
                Body::File(_) => {
                    let head = |t: u32| cat(&[&words(&[0x636d7066, t]), &e.size.to_le_bytes()]);
                    match &e.kept {
                        Kept::Empty => {}
                        Kept::Plain => {
                            me.stream = Some(about(oid, e.size));
                            out.push(((oid, 6, 0, vec![]), (key(oid, 6).to_vec(), vec![1, 0, 0, 0])));
                            out.push(extent(oid));
                        }
                        Kept::Inline(z) => {
                            (me.internal, me.bsd, me.size) = (0x48000, 0x20, e.size);
                            out.push(attribute(oid, "com.apple.decmpfs", 2, &cat(&[&head(3), z])));
                        }
                        Kept::Fork(sid, size) => {
                            (me.internal, me.bsd, me.size) = (0x44000, 0x20, e.size);
                            out.push(attribute(oid, "com.apple.ResourceFork", 1, &cat(&[&sid.to_le_bytes(), &about(*sid, *size)])));
                            out.push(attribute(oid, "com.apple.decmpfs", 2, &head(4)));
                            out.push(extent(*sid));
                        }
                    }
                    8
                }
            };
            out.push(inode(me));
            out.push(entry(e.parent, e.name, oid, t));
        }
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out.into_iter().map(|r| r.1).collect()
    }
}

// ---- the container

fn descriptor_blocks(n: u64) -> u64 {
    match n {
        ..131072 => 8,
        131072..262144 => 12,
        262144..13107200 => 20 + 60 * ((n - 262144) / 131072) / 23,
        _ => 280,
    }
}
fn checkpoint_blocks(n: u64) -> u64 {
    match n {
        ..4545 => 52,
        4545..13633 => 124,
        13633..36353 => 160 + 36 * ((n - 13633) / 4544),
        36353..131777 => 308 + 4 * ((n - 36353) / 4544),
        131777..262144 => 648 + 4 * ((n - 131777) / 4544),
        262144 => 992,
        262145..1048576 => {
            let off = (n - 262144) / 131072;
            1248 + 488 * off + 4 * ((n - (261280 + off * 131776)) / 2272)
        }
        1048576..4063232 => 4112 + 256 * ((n - 1048576) / 131072),
        4063232..13107200 => 10000 + 256 * ((n - 4063232) / 131072),
        _ => 27672,
    }
}
fn queue_limit(n: u64) -> u64 {
    let r = match n {
        ..0x40000 => 1 + (n - 1) / 4544,
        0x40000..0x100000 => 116 + (n - 261281) / 2272,
        _ => 512,
    };
    if r == 2 { 3 } else { r }
}

struct Used(Vec<u8>);
impl Used {
    fn mark(&mut self, from: u64, n: u64) {
        let (mut b, end) = (from as usize, (from + n) as usize);
        while b < end {
            if b & 7 == 0 && end - b >= 8 {
                self.0[b >> 3..end >> 3].fill(0xff);
                b = end & !7;
            } else {
                self.0[b >> 3] |= 1 << (b & 7);
                b += 1;
            }
        }
    }
}

/// The image of one volume into `out`. first: the block the data starts at when it is written before the trees, as it is packed (then a
/// big volume needs no second place for it); None: after them, in the order of the streams' ids. Gives (files, directories, links).
pub fn write(root: &Item, name: &str, seed: &str, seconds: u64, first: Option<u64>, out: &mut dyn Out, progress: Progress) -> R<(u64, u64, u64)> {
    const BPC: u64 = B * 8; // a bitmap block's blocks
    const SLACK: u64 = 256;
    let when = seconds * 1_000_000_000;
    let mut v = Volume::new(root);
    let (mut held, mut at) = (vec![], first.unwrap_or(0));
    v.data(progress, &mut |d| {
        if first.is_some() {
            out.write(at * B, d)?;
            at += d.len().div_ceil(BS) as u64;
        } else {
            held.push(d.to_vec());
        }
        Ok(())
    })?;
    let mut places = HashMap::new();
    let mut order: Vec<usize> = (0..v.streams.len()).collect();
    if first.is_none() {
        order.sort_by_key(|&i| v.streams[i].0);
    }
    let lay = |places: &mut HashMap<u64, (u64, u64)>, mut at: u64| {
        for &i in &order {
            let (sid, n, _) = v.streams[i];
            places.insert(sid, (at, n));
            at += n;
        }
        at
    };
    let data_end = lay(&mut places, first.unwrap_or(0));
    let data_blocks = data_end - first.unwrap_or(0);
    let extents = |places: &HashMap<u64, (u64, u64)>| {
        order.iter().map(|&i| {
            let sid = v.streams[i].0;
            let (at, n) = places[&sid];
            (key(at, 2).to_vec(), cat(&[&q(&[n | 1 << 60, sid]), &1u32.to_le_bytes()]))
        }).collect::<Vec<_>>()
    };
    let fs = |places: &_| Tree::new(T_FSTREE, 0, None, 0x40, v.records(places, when));
    let refs = |places: &_| Tree::new(T_BLOCKREF, PHYSICAL, None, 0x50, extents(places));
    // (the trees' shapes do not depend on where the data lies)
    let (mut fs_tree, mut ref_tree) = (fs(&places), refs(&places));
    let (n_fs, n_ref) = (fs_tree.count(), ref_tree.count());
    let vol_oid = RESERVED + 4;
    let fs_oid = vol_oid + 1;
    let omap = |at: u64| Tree::new(T_OMAP, PHYSICAL, Some((16, 16)), 0x10, (0..n_fs).map(|i| (q(&[fs_oid + i, XID]), cat(&[&words(&[0, BS as u32]), &q(&[at + i])]))).collect());
    let n_om = omap(0).count();

    // every block's place: the container's size decides the sizes of what comes before everything else, so until it no longer grows
    #[derive(Default, Clone, Copy)]
    struct Plan { chunks: u64, cibs: u64, cabs: u64, ip: u64, ip_bm: u64, ip_maps: u64, sm: u64, desc: u64, data: u64, omap: u64, vol: u64, ip_bm_at: u64, ip_at: u64, files: u64, end: u64 }
    let per_cib = (B - 40) / 32;
    let per_cab = (B - 40) / 8;
    let maps_at = |ip_bm: u64| 0x150 + 8 * ip_bm;
    let next_at = |ip_bm: u64| maps_at(ip_bm) + (2 * ip_bm).next_multiple_of(8);
    let plan = |blocks: u64| -> R<Plan> {
        let mut p = Plan { chunks: blocks.div_ceil(BPC), ..Default::default() };
        p.cibs = p.chunks.div_ceil(per_cib);
        p.cabs = Some(p.cibs.div_ceil(per_cab)).filter(|&n| n != 1).unwrap_or(0);
        p.ip = (p.chunks + p.cibs + p.cabs) * 3;
        p.ip_bm = p.ip.div_ceil(BPC);
        p.ip_maps = 16 * p.ip_bm;
        p.sm = ((if p.cabs > 1 { p.cabs } else { p.cibs }) * 8 + next_at(p.ip_bm) + 2 * p.ip_maps).div_ceil(B);
        (p.desc, p.data) = (descriptor_blocks(blocks), checkpoint_blocks(blocks));
        let mut at = 1 + p.desc + p.data;
        if let Some(f) = first {
            if at > f {
                return fail("the volume's data starts inside its checkpoints");
            }
            at = data_end;
        }
        p.omap = at;
        p.vol = at + 2;
        at = p.vol + 2 + n_om + n_fs + n_ref + 1;
        p.ip_bm_at = at;
        p.ip_at = at + p.ip_maps;
        p.files = p.ip_at + p.ip;
        p.end = p.files + if first.is_some() { 0 } else { data_blocks };
        Ok(p)
    };
    let mut blocks = 1024;
    let p = loop {
        let p = plan(blocks)?;
        if p.end + SLACK <= blocks {
            break p;
        }
        blocks = p.end + SLACK;
    };
    if first.is_none() {
        lay(&mut places, p.files);
        (fs_tree, ref_tree) = (fs(&places), refs(&places));
    }
    out.size(blocks * B)?;
    let mut put = |at: u64, b: &[u8]| out.write(at * B, b);
    let mut used = Used(vec![0; blocks.div_ceil(8) as usize]);

    // the volume: superblock, object map, trees
    let (om_at, omap_at) = (p.vol + 2, p.vol + 1);
    let fs_at = om_at + n_om;
    let (ref_at, snap_at) = (fs_at + n_fs, fs_at + n_fs + n_ref);
    fs_tree.build(fs_at, fs_oid, &mut put)?;
    drop(fs_tree);
    omap(fs_at).build(om_at, om_at, &mut put)?;
    let object_map = |at: u64, flags: u32, tree: u64| {
        let mut b = [0; BS];
        put32(&mut b, 32, flags);
        put32(&mut b, 40, PHYSICAL | T_BTREE);
        put32(&mut b, 44, PHYSICAL | T_BTREE);
        put64(&mut b, 48, tree);
        seal(&mut b, at, PHYSICAL | T_OMAP, 0);
        b
    };
    put(omap_at, &object_map(omap_at, 0, om_at))?;
    ref_tree.build(ref_at, ref_at, &mut put)?;
    Tree::new(T_SNAPMETA, PHYSICAL, None, 0x50, vec![]).build(snap_at, snap_at, &mut put)?;
    let of = |k: u32| v.entries.iter().filter(|e| kind(e.mode) == k).count() as u64;
    let counts = (of(REG), of(DIR), of(LNK));
    let uuid = |what: &str| sha256(format!("{seed}{what}").as_bytes())[..16].to_vec();
    let mut sb = [0; BS];
    let alloc = 1 + n_om + n_fs + n_ref + 1 + data_blocks;
    sb[32..36].copy_from_slice(b"APSB");
    put64(&mut sb, 40, 2);
    put64(&mut sb, 56, 8);
    put64(&mut sb, 0x58, alloc);
    put16(&mut sb, 0x60, 5); // (the metadata's protection: version 5, class F, key revision 1)
    put32(&mut sb, 0x68, 6);
    put16(&mut sb, 0x70, 1);
    for (i, t) in [T_BTREE, PHYSICAL | T_BTREE, PHYSICAL | T_BTREE].into_iter().enumerate() {
        put32(&mut sb, 0x74 + 4 * i, t);
    }
    for (at, x) in [(0x80, omap_at), (0x88, fs_oid), (0x90, ref_at), (0x98, snap_at), (0xb0, v.next), (0xb8, counts.0), (0xc0, counts.1), (0xc8, counts.2), (0xe0, alloc),
        (0x100, when), (0x108, 1), (0x130, when), (0x138, XID)] {
        put64(&mut sb, at, x);
    }
    sb[0xf0..0x100].copy_from_slice(&uuid("volume 0"));
    sb[0x110..0x122].copy_from_slice(b"mkapfs.py (hakios)");
    sb[0x2c0..0x2c0 + name.len()].copy_from_slice(name.as_bytes());
    put32(&mut sb, 0x3c0, 3);
    seal(&mut sb, vol_oid, 0xd, 0);
    put(p.vol, &sb)?;
    used.mark(p.vol, 2 + n_om + n_fs + n_ref + 1);
    if data_blocks > 0 {
        used.mark(first.unwrap_or(p.files), data_blocks);
    }

    // the container's object map: the volume's superblock
    Tree::new(T_OMAP, PHYSICAL, Some((16, 16)), 0x10, vec![(q(&[vol_oid, XID]), cat(&[&words(&[0, BS as u32]), &q(&[p.vol])]))]).build(p.omap + 1, p.omap + 1, &mut put)?;
    put(p.omap, &object_map(p.omap, 1, p.omap + 1))?;
    used.mark(0, 1 + p.desc + p.data);
    used.mark(p.omap, 2);
    used.mark(p.ip_bm_at, p.ip_maps + p.ip);

    // the space manager: chunk bitmaps, chunk-info blocks, the internal pool's own bitmap
    let used_chunks = p.end.div_ceil(BPC);
    let (cib_at, mut free) = (p.ip_at + used_chunks, 0);
    let cab_at = cib_at + p.cibs;
    for c in 0..p.cibs {
        let mut cib = [0; BS];
        let from = c * per_cib;
        let n = per_cib.min(p.chunks - from);
        put32(&mut cib, 32, c as u32);
        put32(&mut cib, 36, n as u32);
        for i in 0..n {
            let (chunk, start) = (from + i, (from + i) * BPC);
            let count = BPC.min(blocks - start);
            let bits = &used.0[(start / 8) as usize..(start + count).div_ceil(8) as usize];
            let left = count - bits.iter().map(|b| b.count_ones() as u64).sum::<u64>();
            let mut at = 0;
            if chunk < used_chunks {
                at = p.ip_at + chunk;
                let mut b = bits.to_vec();
                b.resize(BS, 0);
                put(at, &b)?;
            }
            let e = 40 + 32 * i as usize;
            put64(&mut cib, e, XID);
            put64(&mut cib, e + 8, start);
            put32(&mut cib, e + 16, count as u32);
            put32(&mut cib, e + 20, left as u32);
            put64(&mut cib, e + 24, at);
            free += left;
        }
        seal(&mut cib, cib_at + c, PHYSICAL | 7, 0);
        put(cib_at + c, &cib)?;
    }
    for c in 0..p.cabs {
        let mut cab = [0; BS];
        let n = per_cab.min(p.cibs - c * per_cab);
        put32(&mut cab, 32, c as u32);
        put32(&mut cab, 36, n as u32);
        (0..n).for_each(|i| put64(&mut cab, 40 + 8 * i as usize, cib_at + c * per_cab + i));
        seal(&mut cab, cab_at + c, PHYSICAL | 6, 0);
        put(cab_at + c, &cab)?;
    }
    let mut pool_map = Used(vec![0; p.ip_bm as usize * BS]);
    pool_map.mark(0, used_chunks + p.cibs + p.cabs);
    put(p.ip_bm_at, &pool_map.0)?;

    let (sm_oid, reaper_oid, ipfq_oid, mainfq_oid) = (RESERVED, RESERVED + 1, RESERVED + 2, RESERVED + 3);
    let reaper_at = 1 + p.desc;
    let sm_at = reaper_at + 1;
    let (ipfq_at, mainfq_at) = (sm_at + p.sm, sm_at + p.sm + 1);
    let (maps, nexts) = (maps_at(p.ip_bm) as usize, next_at(p.ip_bm) as usize);
    let addresses = nexts + 2 * p.ip_maps as usize;
    let mut sm = vec![0; (p.sm * B) as usize];
    for (at, x) in [(32, B), (36, BPC), (40, per_cib), (44, per_cab), (64, p.cibs), (68, p.cabs), (80, addresses as u64), (148, 16), (160, p.ip_bm), (164, p.ip_maps), (324, 0x150),
        (328, maps as u64), (332, nexts as u64)] {
        put32(&mut sm, at, x as u32);
    }
    for (at, x) in [(48, blocks), (56, p.chunks), (72, free), (152, p.ip), (168, p.ip_bm_at), (176, p.ip_at), (208, ipfq_oid), (248, mainfq_oid)] {
        put64(&mut sm, at, x);
    }
    let r = 3 * (p.chunks + 751) / 1127 - 1;
    put16(&mut sm, 224, if r == 2 { 3 } else { r } as u16);
    put16(&mut sm, 264, queue_limit(blocks) as u16);
    put16(&mut sm, 320, p.ip_bm as u16);
    put16(&mut sm, 322, (p.ip_maps - 1) as u16);
    for i in 0..p.ip_bm as usize {
        put64(&mut sm, 0x150 + 8 * i, XID);
        put16(&mut sm, maps + 2 * i, i as u16);
    }
    for i in 0..p.ip_maps as usize {
        put16(&mut sm, nexts + 2 * i, if i < p.ip_bm as usize || i as u64 == p.ip_maps - 1 { 0xffff } else { i as u16 + 1 });
    }
    let (n, from) = if p.cabs > 0 { (p.cabs, cab_at) } else { (p.cibs, cib_at) };
    (0..n).for_each(|i| put64(&mut sm, addresses + 8 * i as usize, from + i));
    seal(&mut sm, sm_oid, EPHEMERAL | 5, 0);
    put(sm_at, &sm)?;

    // the reaper, and the two free queues, empty
    let mut b = [0; BS];
    put64(&mut b, 32, 1);
    put32(&mut b, 64, 1);
    put32(&mut b, 108, BS as u32 - 112);
    seal(&mut b, reaper_oid, EPHEMERAL | 0x11, 0);
    put(reaper_at, &b)?;
    for (at, oid) in [(ipfq_at, ipfq_oid), (mainfq_at, mainfq_oid)] {
        let mut b = [0; BS];
        let toc = (BS - 56) / 28 * 4;
        put16(&mut b, 32, 7);
        [0, toc, 0, BS - 56 - toc - 40, 0xffff, 0, 0xffff, 0].iter().enumerate().for_each(|(j, &x)| put16(&mut b, 40 + 2 * j, x as u16));
        [0xc, B as u32, 16, 8, 16, 8].iter().enumerate().for_each(|(j, &x)| put32(&mut b, BS - 40 + 4 * j, x));
        put64(&mut b, BS - 8, 1);
        seal(&mut b, oid, EPHEMERAL | T_BTREE, 9);
        put(at, &b)?;
    }

    // the container's superblock, the checkpoint's map, the superblock's copy
    let mut nx = [0; BS];
    let ephemeral = p.sm + 3;
    nx[32..36].copy_from_slice(b"NXSB");
    put32(&mut nx, 36, BS as u32);
    put64(&mut nx, 40, blocks);
    put64(&mut nx, 64, 2);
    nx[72..88].copy_from_slice(&uuid("container"));
    for (at, x) in [(88, fs_oid + n_fs), (96, XID + 1), (112, 1), (120, reaper_at), (152, sm_oid), (160, p.omap), (168, reaper_oid), (184, vol_oid),
        (1312, (if blocks * B < 128 << 20 { queue_limit(blocks) } else { 8 }) << 32 | 0x40001)] {
        put64(&mut nx, at, x);
    }
    for (at, x) in [(104, p.desc), (108, p.data), (128, 2), (132, ephemeral), (140, 2), (148, ephemeral), (180, (blocks * B).div_ceil(512 << 20).clamp(1, 100))] {
        put32(&mut nx, at, x as u32);
    }
    seal(&mut nx, 1, EPHEMERAL | 1, 0);
    put(0, &nx)?;
    let mut map = [0; BS];
    put32(&mut map, 32, 1);
    put32(&mut map, 36, 4);
    for (i, (t, sub, size, oid, at)) in [(0x11, 0, B, reaper_oid, reaper_at), (5, 0, p.sm * B, sm_oid, sm_at), (T_BTREE, 9, B, ipfq_oid, ipfq_at), (T_BTREE, 9, B, mainfq_oid, mainfq_at)].into_iter().enumerate() {
        let e = 40 + 40 * i;
        put32(&mut map, e, EPHEMERAL | t);
        put32(&mut map, e + 4, sub);
        put32(&mut map, e + 8, size as u32);
        put64(&mut map, e + 24, oid);
        put64(&mut map, e + 32, at);
    }
    seal(&mut map, 1, PHYSICAL | 0xc, 0);
    put(1, &map)?;
    put(2, &nx)?;
    for (&i, d) in order.iter().map(|i| (i, &held)).filter_map(|(i, h)| h.get(*i).map(|d| (i, d))) {
        put(places[&v.streams[i].0].0, d)?;
    }
    Ok(counts)
}
