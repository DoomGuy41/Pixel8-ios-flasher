//! The camera sensors' start-up registers and modes: Google's library builds them in memory, so its own table builders are run here, on
//! the small processor of emu.rs. And what is made of them: cam.bin (HakiOS' tools/cam/mkcam.py), the camera programs the kernel's driver
//! runs, with the front end's writes as the Pixel 8a port recorded them (Martin Valba's table in the kit) re-sized for the Pixel 8's
//! sensors; and the colour tunings (mktune.py).
use crate::{aea::sha256, emu::Cpu, kit, num::*, stop::{R, fail, other}};
use std::collections::{BTreeMap, HashMap};

const SHA256: &str = "bd3722fe21c9d021faf2fff99a40f17c9999978b48a41867e417a9d55af5da81"; // the one build whose addresses these are (CP3A.261005.005)
const BASE: u64 = 0x4000000000;
const ARENA: u64 = 0x5000000000;
const STUBS: u64 = 0x6000000000;
const STACK: u64 = 0x7000000000;
const SIZE: usize = 0x17a8000;

/// The library in memory, and [(slot, name)] of what it takes from others.
fn lay_out(d: &[u8]) -> R<(Vec<u8>, Vec<(usize, String)>)> {
    let mut img = vec![0; SIZE];
    for (off, at, n) in [(0, 0, 0x3f08f4), (0x3f4000, 0x3f4000, 0x1115090), (0x150c000, 0x150c000, 0x22e710), (0x173c000, 0x173c000, 0x5b044)] {
        img[at..at + n].copy_from_slice(&d[off..off + n]);
    }
    let mut at = 0;
    for i in (0x25bc0..0x25bc0 + 0xa088).step_by(8) { // relative relocations, packed (RELR)
        let e = le64(d, i) as usize;
        let mut add = |a: usize| {
            let v = le64(&img, a) + BASE;
            put64(&mut img, a, v);
        };
        if e & 1 == 0 {
            add(e);
            at = e + 8;
        } else {
            (0..63).filter(|j| e >> (j + 1) & 1 == 1).for_each(|j| add(at + 8 * j));
            at += 63 * 8;
        }
    }
    let (heads, size) = (le64(d, 0x28) as usize, le16(d, 0x3a) as usize);
    let head = |i: usize| &d[heads + i * size..];
    let dynamic = (0..le16(d, 0x3c) as usize).map(head).find(|h| le32(h, 4) == 11).ok_or_else(|| other("no symbols in the camera library"))?;
    let (symbols, strings) = (le64(dynamic, 24) as usize, le64(head(le32(dynamic, 40) as usize), 24) as usize);
    let mut slots = vec![];
    let mut bind = |img: &mut Vec<u8>, off: usize, n: u64, addend: i64| {
        let s = symbols + 24 * n as usize;
        if le16(d, s + 6) != 0 {
            put64(img, off, (BASE + le64(d, s + 8)).wrapping_add(addend as u64));
        } else {
            slots.push((off, text(&d[strings + le32(d, s) as usize..])));
        }
    };
    let mut pos = 0x1f828 + 4; // Android's packed relocations (APS2)
    if d[pos - 4..pos] != *b"APS2" {
        return fail("not the camera library these addresses are for");
    }
    let mut number = || {
        let (mut r, mut s) = (0i64, 0);
        loop {
            let b = d[pos] as i64;
            pos += 1;
            r |= (b & 127) << s;
            s += 7;
            if b & 128 == 0 {
                return if b & 64 != 0 && s < 64 { r - (1 << s) } else { r };
            }
        }
    };
    let (count, mut off, mut addend, mut k) = (number(), number(), 0, 0);
    while k < count {
        let (n, flags) = (number(), number());
        let delta = (flags & 2 != 0).then(&mut number);
        let info = (flags & 1 != 0).then(&mut number);
        if flags & 12 == 12 {
            addend += number();
        }
        if flags & 8 == 0 {
            addend = 0;
        }
        for _ in 0..n {
            off += delta.unwrap_or_else(&mut number);
            let i = info.unwrap_or_else(&mut number);
            if flags & 12 == 8 {
                addend += number();
            }
            if i & 0xffffffff == 1027 {
                put64(&mut img, off as usize, BASE.wrapping_add(addend as u64));
            } else {
                bind(&mut img, off as usize, i as u64 >> 32, addend);
            }
            k += 1;
        }
    }
    for i in (0x2fc48..0x2fc48 + 0x7aa0).step_by(24) { // the calls' (PLT)
        bind(&mut img, le64(d, i) as usize, le64(d, i + 8) >> 32, le64(d, i + 16) as i64);
    }
    Ok((img, slots))
}

/// What a table builder left in the memory it asked for.
struct Dump {
    result: u64,
    m: Vec<u8>,
}

fn run(img: &[u8], slots: &[(usize, String)], function: u64, revision: u32) -> R<Dump> {
    const ROOM: usize = 16 << 20;
    const STOP: u64 = STUBS + 0xfe000;
    let mut c = Cpu::new(vec![(BASE, img.to_vec()), (ARENA, vec![0; ROOM]), (STACK, vec![0; 8 << 20]), (STUBS, vec![0; 1 << 20])]);
    for (i, (off, name)) in slots.iter().enumerate() {
        let mut to = STUBS + 16 * i as u64;
        if name == "_ZN5lyric13kChipRevisionE" { // (a pointer to a pointer to the number)
            to = STUBS + 0xff000;
            c.store(to, 8, to + 8)?;
            c.store(to + 8, 4, revision as u64)?;
        }
        c.store(BASE + *off as u64, 8, to)?;
    }
    let mut top = ARENA;
    let mut new = |n: u64| {
        let a = top;
        top += (n + 31) & !15;
        if top <= ARENA + ROOM as u64 { Ok((a, top)) } else { fail("the camera library asks for too much memory") }
    };
    (c.x[0], c.x[8]) = (new(0x4000)?.0, new(0x4000)?.0);
    (c.x[30], c.sp, c.tls, c.pc) = (STOP, STACK + (8 << 20) - 0x1000, STACK, BASE + function);
    let mut end = ARENA + 2 * 0x4010;
    for _ in 0..10_000_000 {
        if c.pc == STOP {
            return Ok(Dump { result: c.x[0], m: c.bytes(ARENA, (end - ARENA) as usize)?.to_vec() });
        }
        if c.pc < STUBS || c.pc > STOP {
            c.step()?;
            continue;
        }
        // another library's function
        let name = slots.get((c.pc - STUBS) as usize / 16).map_or("?", |s| &s.1);
        let (a, b, n) = (c.x[0], c.x[1], c.x[2] as usize);
        match name {
            "_Znwm" | "_Znam" | "malloc" => (c.x[0], end) = new(a)?,
            "free" => {}
            _ if name.starts_with("_ZdlPv") || name.starts_with("_ZdaPv") => {}
            "__cxa_guard_acquire" => c.x[0] = (c.bytes(a, 1)?[0] == 0) as u64,
            "__cxa_guard_release" => c.store(a, 1, 1)?,
            "memcpy" | "memmove" if n > 0 => {
                let d = c.bytes(b, n)?.to_vec();
                c.bytes(a, n)?.copy_from_slice(&d);
            }
            "memcpy" | "memmove" => {}
            "memset" if n > 0 => c.bytes(a, n)?.fill(b as u8),
            "memset" => {}
            _ => return fail(format!("the camera library called {name}")),
        }
        c.pc = c.x[30];
    }
    fail("the camera library does not come to an end")
}

impl Dump {
    fn q(&self, a: u64) -> u64 {
        le64(&self.m, (a - ARENA) as usize)
    }
    fn vector(&self, a: u64) -> Vec<(u64, u64)> {
        (self.q(a)..self.q(a + 8)).step_by(16).map(|x| (self.q(x), self.q(x + 8))).collect()
    }
    /// (width, height, frame length) of a mode
    fn mode(&self, m: u64) -> (u32, u32, u32) {
        let w = |o| le32(&self.m, (m + o - ARENA) as usize);
        (w(8), w(12), w(0x130))
    }
}

// ---- the tables of the 8a's driver

fn body(source: &'static str, name: &str) -> R<String> {
    let missing = || other(format!("no {name} in the camera's tables"));
    let i = source.find(name).ok_or_else(missing)? + name.len();
    let i = i + source[i..].find('{').ok_or_else(missing)?;
    let j = i + [source[i..].find("\n};"), source[i..].find("\n\t};")].into_iter().flatten().min().ok_or_else(missing)?;
    let (mut out, mut rest) = (String::new(), &source[i..j]);
    while let Some(p) = rest.find("/*") {
        out += &rest[..p];
        rest = &rest[p + rest[p..].find("*/").ok_or_else(missing)? + 2..];
    }
    Ok(out + rest)
}
fn number(s: &str) -> Option<u32> {
    let s = s.trim();
    match s.strip_prefix("0x") {
        Some(h) => u32::from_str_radix(h, 16).ok(),
        None => s.parse().ok(),
    }
}
struct Tables(&'static str);
impl Tables {
    fn words(&self, name: &str) -> R<Vec<u32>> {
        Ok(body(self.0, name)?.split(|c: char| !c.is_ascii_alphanumeric()).filter_map(number).collect())
    }
    fn rows(&self, name: &str) -> R<Vec<[u32; 4]>> {
        let bad = || other(format!("the camera's table {name} cannot be read"));
        body(self.0, name)?[1..].split('{').skip(1).map(|r| {
            let v: Option<Vec<u32>> = r.split('}').next().unwrap().trim().trim_end_matches(',').split(',').map(number).collect();
            v.and_then(|v| v.try_into().ok()).ok_or_else(bad)
        }).collect()
    }
}

// ---- cam.bin

type Event = [u32; 4]; // (kind, address, value, microseconds to wait)
/// the kinds of events, as the kernel's driver numbers them
macro_rules! kinds { ($($n:ident $v:literal),*) => { $(const $n: u32 = $v;)* } }
kinds! { REG 0, I8 1, I16 2, SET 3, SAY 5, ISAY 6, BURST 7, COMMIT 8, NOTE 9 }

#[derive(Default)]
struct File {
    b: Vec<u8>,
    at: Vec<u32>,
}
impl File {
    fn add(&mut self, d: &[u8]) -> u32 {
        pad(&mut self.b, 4);
        self.b.extend(d);
        (self.b.len() - d.len()) as u32
    }
    fn events(&mut self, e: &[Event]) -> (u32, u32) {
        (self.add(&words(e.as_flattened())), e.len() as u32)
    }

    /// Register writes as I2C writes, runs of consecutive registers in one.
    fn bursts(&mut self, regs: &[(u64, u64)], wide: bool) -> Vec<Event> {
        let (step, mut out, mut i) = (if wide { 2 } else { 1 }, vec![], 0);
        while i < regs.len() {
            let mut j = i + 1;
            while j < regs.len() && regs[j].0 == regs[j - 1].0 + step && (j - i) * (step as usize) < 64 {
                j += 1;
            }
            // (Samsung's 0x6f12 is a window: what one transfer writes to it goes to the places after the one 0x602a names)
            while regs[i].0 == 0x6f12 && j < regs.len() && regs[j].0 == 0x6f12 && (j - i) * (step as usize) < 128 {
                j += 1;
            }
            if j - i > 2 {
                let data: Vec<u8> = regs[i..j].iter().flat_map(|r| if wide { (r.1 as u16).to_be_bytes().to_vec() } else { vec![r.1 as u8] }).collect();
                let at = self.add(&data);
                out.push([BURST, regs[i].0 as u32 | (data.len() as u32) << 16, at, 0]);
            } else {
                out.extend(regs[i..j].iter().map(|r| [if wide { I16 } else { I8 }, r.0 as u32, r.1 as u32, 0]));
            }
            i = j;
        }
        out
    }
    /// Samsung's lists: 16-bit values; register ~0 is a wait in microseconds, which goes into the next write.
    fn samsung(&mut self, regs: &[(u64, u64)]) -> Vec<Event> {
        fn flush(f: &mut File, run: &mut Vec<(u64, u64)>, wait: &mut u32, out: &mut Vec<Event>) {
            let mut b = f.bursts(run, true);
            if *wait > 0 && let Some(e) = b.first_mut() {
                e[3] = std::mem::take(wait);
            }
            out.extend(b);
            run.clear();
        }
        let (mut out, mut run, mut wait) = (vec![], vec![], 0);
        for &(a, v) in regs {
            let window = run.last().map(|r: &(u64, u64)| r.0 == 0x6f12);
            match a {
                u64::MAX => {
                    flush(self, &mut run, &mut wait, &mut out);
                    wait = v as u32;
                }
                0x6028 | 0x602a | 0xfcfc => {
                    flush(self, &mut run, &mut wait, &mut out);
                    run.push((a, v));
                    flush(self, &mut run, &mut wait, &mut out);
                }
                _ => {
                    if window.is_some_and(|w| w != (a == 0x6f12)) {
                        flush(self, &mut run, &mut wait, &mut out);
                    }
                    run.push((a, v));
                }
            }
        }
        flush(self, &mut run, &mut wait, &mut out);
        out
    }
    fn program(&mut self, camera: u32, (w, h): (u32, u32), unit: Unit, events: &[Event], list: Option<&List>, x: Exposure, close: &[Event]) {
        self.add(&[]); // (what is said after a session: nothing)
        let (post, (close, nclose), (e, ne)) = (self.b.len() as u32, self.events(close), self.events(events));
        let empty = List::default();
        let l = list.unwrap_or(&empty);
        let at = self.add(&words(&l.list));
        let tabs = self.add(&words(l.tabs.as_flattened()));
        let blob = self.add(&l.data);
        let p = [camera, w, h, stride(w), unit.blocks, unit.phy, unit.blk, unit.pch, unit.lmp, unit.unit, unit.two, e, ne, at, l.list.len() as u32 * 4, tabs, l.tabs.len() as u32, blob, l.data.len() as u32,
            x.bayer, 64, x.line_ns, x.fll_min, x.fll_max, x.margin, 64, 1024, x.lines, x.gain, x.fll, x.kind, x.bus, x.mif, post, 0, 0, close, nclose, x.turned, 0, 0];
        let at = self.add(&words(&p));
        self.at.push(at);
    }
}

#[derive(Clone, Copy)]
struct Unit { blocks: u32, phy: u32, blk: u32, pch: u32, lmp: u32, unit: u32, two: u32 }
const WIDE: Unit = Unit { blocks: 2, phy: 1, blk: 0x400, pch: 0x1000, lmp: 0x500b8, unit: 0x35300, two: 0 };
const FRONT: Unit = Unit { blocks: 1, phy: 0x60, blk: 0, pch: 0, lmp: 0x500e8, unit: 0x37300, two: 0 };
const MAIN_PHY: u32 = 2;

struct Exposure { bayer: u32, line_ns: u32, fll_min: u32, fll_max: u32, margin: u32, lines: u32, gain: u32, fll: u32, kind: u32, bus: u32, mif: u32, turned: u32 }
impl Exposure {
    fn none() -> Exposure {
        Exposure { bayer: 0, line_ns: 10000, fll_min: 3000, fll_max: 6000, margin: 20, lines: 1000, gain: 64, fll: 3000, kind: 0, bus: 233000, mif: 0, turned: 0 }
    }
    fn of(fll: u32, bayer: u32, margin: u32) -> Exposure {
        Exposure { bayer, line_ns: (1e9 / 30.0 / fll as f64) as u32, fll_min: fll, fll_max: fll * 2, margin, lines: fll - 40, gain: 256, fll, kind: 0, bus: 233000, mif: 1014000, turned: 0 }
    }
}

#[derive(Default)]
struct List {
    list: Vec<u32>,
    tabs: Vec<[u32; 3]>,
    data: Vec<u8>,
}

fn stride(w: u32) -> u32 {
    (w * 10 / 8).next_multiple_of(64)
}
/// a value of the 8a's picture size, for ours
fn resize(v: u32, (w0, h0): (u32, u32), (w, h): (u32, u32)) -> u32 {
    // (the last that fits, as in the table this was)
    let t = [(h0 << 16 | w0, h << 16 | w), (w0 << 16 | h0, w << 16 | h), (w0 << 16, w << 16), (stride(w0), stride(w)), (1 << 16 | w0, 1 << 16 | w), (2 << 16 | w0, 2 << 16 | w)];
    t.iter().rev().find(|t| t.0 == v).map_or(v, |t| t.1)
}
/// 0x54ed0..0x54ef8: where the six levels of a w x h picture lie (after a block of pitch x rows) and their strides, packed in halves
fn pyramid(w: u32, h: u32, pitch: u32, rows: u32) -> Vec<(u32, u32)> {
    let st: Vec<u32> = (0..6).map(|i| w.div_ceil(1 << i).next_multiple_of(32)).collect();
    let mut at = vec![pitch * rows];
    (0..5).for_each(|i| at.push(at[i] + st[i] * h.div_ceil(1 << i)));
    let mut q = vec![0];
    at[..5].iter().chain(&[at[5] + 32, at[5]]).for_each(|o| q.extend([o & 0xffff, o >> 16]));
    q.extend([st[0], 0]);
    q.extend(&st[1..]);
    (0..22).step_by(2).map(|i| (0x54ed0 + 2 * i as u32, q[i + 1] << 16 | q[i])).collect()
}
/// The processing units' sizes for a w x h picture, by the first block's addresses. The rules were worked out from the 8a's three cameras:
/// a grid of 64 x 48 cells, each side as large as fits, even, centred; its half and quarter sizes.
fn grids(w: u32, h: u32) -> BTreeMap<u32, u32> {
    let (c, e) = (w / 64 & !1, h / 48 & !1);
    let (gw, gh) = (64 * c, 48 * e);
    let (x, y) = ((w - gw) / 2, (h - gh) / 2);
    let (gx, gy) = (w.div_ceil(64), h.div_ceil(48));
    let r = |n: u32| (131072 + n) / (2 * n);
    let al = |a: u32, b: u32| a.next_multiple_of(b);
    let s = w.min(h * 4 / 3) / 128 * 128; // (square cells: one row past the picture's end and no frame ends any more)
    let mut f = BTreeMap::from([
        (0x54788, gy << 16 | gx), (0x5478c, r(gy) << 16 | r(gx)), (0x547b8, y << 16 | x), (0x547c0, e << 16 | c), (0x547ec, y << 16 | x), (0x547f4, e << 16 | c),
        (0x54820, y << 16 | x), (0x54824, gh << 16 | gw), (0x54828, x << 16 | 8), (0x5482c, gw << 16 | y), (0x54830, 8 << 16 | gh), (0x54834, y << 16 | x), (0x54838, gh << 16 | gw),
        (0x5484c, al(gh.div_ceil(128), 4) << 16 | al(gw.div_ceil(128), 4)), (0x54874, y << 16 | x), (0x5487c, e << 16 | c), (0x54a50, s + 1), (0x54a54, (h - s * 3 / 4) / 2 << 16 | (w - s) / 2),
        (0x54aac, h << 16 | 4 * w), (0x54b78, ((w / 8 - 4) * 8 << 16) / 64), (0x54b7c, (h << 16) / 48), (0x54b80, 0x20002), (0x54b88, h / 8 << 16 | w / 8), (0x54b94, 0),
        (0x54b9c, 0x60006), (0x54ba0, 0), (0x54ba4, 0x60006), (0x54ba8, 0), (0x54bac, h / 4 << 16 | w / 4),
        (0x54e38, x / 2 << 16 | 0x404), (0x54e3c, gw / 2 << 16 | y / 2), (0x54e40, gw / 2 << 16 | gh / 2), (0x54e44, 0x80000000 | gh / 2), (0x54e50, gw / 4 << 16 | 1), (0x54e54, gh / 4),
        (0x54e5c, 7 << 16 | al(gw.div_ceil(32), 8) * 4), (0x54e64, y / 2 << 16 | x / 2), (0x54e68, gh / 2 << 16 | gw / 2), (0x54e6c, gh.div_ceil(32) << 16 | al(gw.div_ceil(32), 8)),
        (0x54eb0, gh / 4 << 16 | gw / 4), (0x54f48, al(w / 16, 16)),
    ]);
    // the 640 x 480 pictures' scale: input (a quarter of the picture) over output, times 32, across and down, three times
    for i in 0..3 {
        f.insert(0x54bbc + 8 * i, ((w as u64 / 4) << 21) as u32 / 640);
        f.insert(0x54bc0 + 8 * i, ((h as u64 / 4) << 21) as u32 / 480);
    }
    f.extend(pyramid(f[&0x54eb0] & 0xffff, f[&0x54eb0] >> 16, f[&0x54e5c] & 0xffff, f[&0x54e6c] >> 16));
    f
}

const WIDE_8A: (u32, u32) = (4208, 3120);
/// f(index of a register's address, index of its value) or f(index of an address alone, None) for a command list
fn commands(l: &[u32], mut f: impl FnMut(u32, usize)) {
    let mut i = 0;
    while i < l.len() {
        let n = (l[i] >> 14) as usize;
        f(l[i] & 0x3fff, i);
        i += 1 + n;
    }
}
fn wide_list(t: &Tables, size: (u32, u32)) -> R<List> {
    let mut l = t.words("uw_pdma_list[1551] =")?;
    l.iter_mut().skip(4).for_each(|v| *v = resize(*v, WIDE_8A, size));
    // the grids' registers, wherever a burst or a pair writes them
    let sizes = grids(size.0, size.1);
    let (mut puts, mut left) = (vec![], sizes.clone());
    commands(&l, |op, i| {
        let n = (l[i] >> 14) as usize;
        match op {
            2 => puts.extend((i + 1..i + 1 + n).step_by(2).map(|k| (l[k], k + 1))),
            1 => puts.extend((1..n).map(|k| (l[i + 1] + 4 * (k as u32 - 1), i + 1 + k))),
            _ => {}
        }
    });
    for (reg, k) in puts {
        if let Some(v) = sizes.get(&(reg + 0x1698)) {
            l[k] = *v;
            left.remove(&(reg + 0x1698));
        }
    }
    if !left.is_empty() {
        return fail("the camera's command list lacks some of the grids");
    }
    Ok(List { list: l, tabs: t.rows("uw_tab_idx[] =")?.iter().map(|r| [r[0], r[2], r[3]]).collect(), data: words(&t.words("uw_tab[2927] =")?) })
}
/// the ultra-wide's list on the front camera's units
fn front_list(t: &Tables, size: (u32, u32)) -> R<List> {
    let mut l = wide_list(t, size)?;
    let m = |r: u32| match r {
        0x60000.. => r + 0x3ae8,
        0x50000.. => r + 0x1698,
        0x35000.. => r + 0x2000,
        _ => r - 0x400,
    };
    let mut at = vec![];
    commands(&l.list, |op, i| match op {
        2 => at.extend((i + 1..i + 1 + (l.list[i] >> 14) as usize).step_by(2)),
        1 => at.push(i + 1),
        9 => at.push(i + 4),
        _ => {}
    });
    at.into_iter().for_each(|k| l.list[k] = m(l.list[k]));
    Ok(l)
}

/// Android's writes to the front end, without the sensor's: (before it streams, after)
fn front_end(t: &Tables, name: &str, was: (u32, u32), pch: u32, (w, h): (u32, u32), phy: impl Fn(u32, u32) -> u32) -> R<[Vec<Event>; 2]> {
    let (mut out, mut part) = ([vec![[REG, 0x1c020104, 0x3ffffff, 0]], vec![]], 0);
    for [k, a, mut v, us] in t.rows(&format!("{name}_replay[] ="))? {
        if k == 1 {
            part |= (a == 0x100 && v == 1) as usize;
            continue;
        }
        if (0x1c101000..0x1c104000).contains(&a) {
            v = phy(a, v);
        }
        v = resize(v, was, (w, h));
        if name == "main" && v == (was.1 / 4 << 16 | was.0) {
            v = h / 4 << 16 | w; // (the focus pixels' stream)
        }
        if a == 0x1c330100 {
            v = stride(w) / 64;
        }
        if a == 0x1c390004 + pch {
            v = 0x0c008000;
        }
        if a == 0x1c32008c {
            out[part].push([COMMIT, 0, 0, 0]);
        }
        out[part].push([if a == 0x1c020500 { SET } else { REG }, a, v, us]);
    }
    Ok(out)
}
/// Android's closing of the front end; the front camera's: the main one's without the main one's units
fn closing(t: &Tables, name: &str) -> R<Vec<Event>> {
    let mut out = vec![];
    for [place, off, v, us] in t.rows(&format!("{}_close_seq[] =", if name == "front" { "main" } else { name }))? {
        if name == "front" && (place == 1 || place == 0 && ((0x22000..0x23000).contains(&off) || (0x3b000..0x3c000).contains(&off) || off == 0x50150 || off == 0x200a4 && v == 0x80)) {
            continue;
        }
        if place == 3 {
            out.extend((0..12).map(|l| [REG, 0x1c040004 + l * 0x10000, 0x5002, 0]));
        } else {
            out.push([REG, [0x1c300000, 0x1c040000, 0x1c020000][place as usize] + off, v, 0]);
        }
        if us > 0 {
            out.push([REG, 0x1c320110, 0, us]);
        }
    }
    Ok(out)
}

/// the 8a's receiver for its main camera (link 1, PHY 2, C-PHY as here), and the front camera's units fed by link 1
fn main_end(t: &Tables, size: (u32, u32)) -> R<[Vec<Event>; 2]> {
    let receiver = |e: &Event| (0x1c040000..0x1c300000).contains(&e[1]) && e[0] != COMMIT;
    let main = front_end(t, "main", (4624, 3472), 0, size, |_, v| v)?;
    let front = front_end(t, "front", (4208, 3072), 0, size, |_, v| v)?;
    let mut out = [vec![], vec![]];
    for ((a, b), out) in main.iter().zip(&front).zip(&mut out) {
        let at = b.iter().position(|e| receiver(e) && e[1] >= 0x1c100000).unwrap_or(b.len()); // (the link and the PHY where Android set them)
        for e in b[..at].iter().filter(|e| !receiver(e)).chain(a.iter().filter(|e| receiver(e))).chain(b[at..].iter().filter(|e| !receiver(e))) {
            let mut e = *e;
            let lane = (0x1c101800..0x1c101b00).contains(&e[1]);
            match e[1] {
                0x1c050600 => e[2] = 0xffff7fff, // the sensor's packets do not come back to back
                0x1c32048c => e[2] = 0x1000200,
                0x1c020500 => e[2] = MAIN_PHY,
                // the lanes' equaliser and clock recovery as this phone's own settings have them
                a if lane && a & 0xff == 8 => e[2] = 0x1f1,
                a if lane && a & 0xff == 0xc => e[2] = 0xf6a9,
                a if lane && a & 0xff == 0x64 => out.push([REG, a - 4, 0x61, 0]),
                _ => {}
            }
            out.push(e);
        }
    }
    Ok(out)
}

/// Every camera's program, and three that look for a sensor on every link (the driver's tests).
fn programs(t: &Tables, library: &[u8], dumps: &[Dump; 4]) -> R<Vec<u8>> {
    let [wide_modes, wide_start, front_modes, main_modes] = dumps;
    let table = |at: usize, n: usize| (0..n).map(move |i| (le64(library, at + 16 * i), le64(library, at + 16 * i + 8)));
    let mut f = File { b: vec![0; 72], at: vec![] };
    let samsung_start = |fll: u32| [[I16, 0xfcfc, 0x4000, 0], [I16, 0x340, fll, 0], [I16, 0x202, fll - 40, 0], [I16, 0x204, 0x80, 0]];

    // the main camera: Samsung, C-PHY, three trios
    let m = main_modes.result;
    let (w, h, fll) = main_modes.mode(m);
    let regs: Vec<_> = table(0x1be9b0, 11287).chain(main_modes.vector(m + 0x1e0)).chain(main_modes.vector(m + 0x380)).collect();
    let mut events = f.samsung(&regs);
    let [pre, post] = main_end(t, (w, h))?;
    let list = front_list(t, (w, h))?;
    events.extend(samsung_start(fll));
    events.extend(pre);
    events.push([I16, 0x100, 0x100, 100]);
    events.extend(post);
    let close = closing(t, "front")?;
    f.program(0, (w, h), Unit { phy: MAIN_PHY, ..FRONT }, &events, Some(&list), Exposure { kind: 1, bus: 533000, turned: 1, ..Exposure::of(fll, 1, 20) }, &close);

    // the front camera
    let m = front_modes.result;
    let (fw, fh, fll) = front_modes.mode(m);
    let regs: Vec<_> = table(0x1fcae0, 371).chain(front_modes.vector(m + 0x1e0)).chain(front_modes.vector(m + 0x380)).collect();
    let mut front = f.samsung(&regs);
    front.push([I16, 0xfcfc, 0x4000, 0]);
    let [pre, post] = front_end(t, "front", (4208, 3072), 0, (fw, fh), |a, v| match a & 0xff {
        0x30 if v & 0xff == 0x37 => 8,
        0x10 if v == 0x302 => 0x202,
        _ => v,
    })?;
    let list = front_list(t, (fw, fh))?;
    front.extend(samsung_start(fll));
    let events = [&front[..], &pre, &[[I16, 0x100, 0x100, 100]], &post].concat();
    f.program(1, (fw, fh), FRONT, &events, Some(&list), Exposure { kind: 1, bus: 533000, ..Exposure::of(fll, 1, 8) }, &close);

    // the ultra-wide camera
    let m = wide_modes.q(wide_modes.result);
    let (w, h, fll) = wide_modes.mode(m);
    let regs = [wide_start.vector(wide_start.result), wide_modes.vector(m + 0x1e0)].concat();
    let mut wide = f.bursts(&regs, false);
    let [pre, post] = front_end(t, "uw", WIDE_8A, WIDE.pch, (w, h), |_, v| v)?;
    let list = wide_list(t, (w, h))?;
    let e = fll - 40;
    wide.extend([[I8, 0x340, fll >> 8, 0], [I8, 0x341, fll & 255, 0], [I8, 0x202, e >> 8, 0], [I8, 0x203, e & 255, 0], [I8, 0x204, 3, 0], [I8, 0x205, 0, 0]]);
    let events = [&wide[..], &pre, &[[I8, 0x100, 1, 100]], &post].concat();
    f.program(2, (w, h), WIDE, &events, Some(&list), Exposure::of(fll, 0, 20), &closing(t, "uw")?);

    // tests: which link sees the ultra-wide, the settle time stepped
    let mut csis = vec![[REG, 0x1c320008, 0xf, 0], [REG, 0x1c320010, 1, 0], [REG, 0x1c330f00, 1, 1500], [REG, 0x1c330c00, 1, 0], [REG, 0x1c330c04, 1, 0], [REG, 0x1c330c08, 0x1a, 0]];
    let base = csis.clone();
    csis.extend(pre.iter().filter(|e| e[1] == 0x1c020104 || (0x1c040000..0x1c300000).contains(&e[1])));
    let lanes = || [0x14, 0x1c, 0x500, 0x614, 0x61c, 0x624, 0x62c].map(|o| [SAY, 0x1c040000 + o, 0, 0]);
    let mut events = [&wide[..], &csis, &[[ISAY, 0x136, 0, 0], [I8, 0x100, 1, 1000], [NOTE, 0, 0, 100000], [ISAY, 0x100, 0, 0], [ISAY, 5, 0, 0]], &lanes()].concat();
    for time in (2..64).step_by(2) {
        events.extend([[REG, 0x1c040014, 0xffffffff, 0], [REG, 0x1c04001c, 0xffffffff, 0]]);
        events.extend([0x1300, 0x1400, 0x1500, 0x1600].map(|l| [REG, 0x1c100030 + l, time, 0]));
        events.push([NOTE, 0, time, 90000]);
        events.extend(lanes());
    }
    events.push([I8, 0x100, 0, 0]);
    f.program(2, (w, h), WIDE, &events, None, Exposure::none(), &[]);
    // ... and every receiver and every link at once
    const CLOCKS: [u32; 9] = [0x1200, 0x1700, 0x2200, 0x2700, 0x2c00, 0x3100, 0x3600, 0x3700, 0x3c00];
    let lanes: Vec<u32> = [0x1200, 0x1700, 0x2200, 0x2700, 0x2c00, 0x3100, 0x3700].iter().flat_map(|c| (1..5).map(move |k| c + 0x100 * k)).collect();
    let mut all: Vec<Event> = [(0, 0x10), (4, 0x110), (8, 0x3223), (0xc, 0), (0x10, 0x200), (0x14, 0)].map(|(o, v)| [REG, 0x1c101000 + o, v, 0]).to_vec();
    for c in CLOCKS {
        all.extend([(4, 0x1334), (8, 5), (0xc, 0xf0ae), (0x10, 2), (0x14, 0x8600), (0x18, 0x4000), (0x30, 0x103), (0x40, 1), (0, 3)].map(|(o, v)| [REG, 0x1c100000 + c + o, v, 0]));
    }
    for c in &lanes {
        all.extend([(4, 0x1334), (8, 0xd), (0xc, 0x20ae), (0x10, 0x302), (0x14, 0x8600), (0x18, 0x4000), (0x30, 0x137), (0x34, 3), (0x40, 1), (0x50, 0x81a), (0, 1)].map(|(o, v)| [REG, 0x1c100000 + c + o, v, 0]));
    }
    let link = |l: u32, o: u32| 0x1c040000 + l * 0x10000 + o;
    for l in 0..12 {
        all.extend([(0x690, 0), (0x40, 0x30ac), (0x44, h << 16 | w), (0x50, 0xb048), (0x54, 0x10000 | w), (0x600, 0x7fff7fff), (4, 0x5f01), (0xc, 0xf), (0x20, 0), (0x28, 0)].map(|(o, v)| [REG, link(l, o), v, 0]));
    }
    all.push([SET, 0x1c020500, 0x1ff, 0]);
    (0..12).for_each(|l| all.extend([[REG, link(l, 0x10), 0x1fff1ff, if l == 0 { 183 } else { 0 }], [REG, link(l, 0x18), 0x7e, 0]]));
    let say = (0..12).map(|l| [SAY, link(l, 0x500), 0, 0]).collect::<Vec<Event>>();
    let scan = |sensor: &[Event], on: Event, off: Event| {
        let mut e = [sensor, &base, &all, &[on, [NOTE, 0, 0xfff, 100000]], &say].concat();
        for time in (2..64).step_by(4) {
            e.extend((0..12).map(|l| [REG, link(l, 0x14), 0xffffffff, 0]));
            e.extend(lanes.iter().map(|c| [REG, 0x1c100030 + c, time, 0]));
            e.push([NOTE, 0, time, 90000]);
            e.extend(&say);
        }
        e.push(off);
        e
    };
    f.program(2, (w, h), WIDE, &scan(&wide, [I8, 0x100, 1, 1000], [I8, 0x100, 0, 0]), None, Exposure::none(), &[]);
    f.program(1, (fw, fh), FRONT, &scan(&front, [I16, 0x100, 0x100, 1000], [I16, 0x100, 0, 0]), None, Exposure::none(), &[]);

    f.b.extend([0; 64]);
    put32(&mut f.b, 0, 0x314d435a);
    put32(&mut f.b, 4, f.at.len() as u32);
    f.at.iter().enumerate().for_each(|(i, &a)| put32(&mut f.b, 8 + 4 * i, a));
    Ok(f.b)
}

pub fn program(library: &[u8]) -> R<Vec<u8>> {
    let sum: String = sha256(library).iter().map(|b| format!("{b:02x}")).collect();
    if sum != SHA256 {
        return fail("another build of the camera library");
    }
    let (img, slots) = lay_out(library)?;
    let tables = Tables(std::str::from_utf8(kit::get("scripts/cam/hakios.akita_camera.c")?).map_err(other)?);
    let run = |function, revision| run(&img, &slots, function, revision);
    programs(&tables, library, &[run(0xd0ffa0, 4)?, run(0xd0e9a0, 0)?, run(0xd15480, 0)?, run(0xd09810, 0)?])
}

// ---- the colour tunings, protobufs out of the camera's package

enum Field<'a> {
    Number(f64),
    Bytes(&'a [u8]),
}
fn varint(b: &[u8], i: &mut usize) -> Option<u64> {
    let (mut v, mut s) = (0, 0);
    loop {
        let c = *b.get(*i)?;
        *i += 1;
        v |= (c as u64 & 127).checked_shl(s)?;
        s += 7;
        if c < 128 {
            return Some(v);
        }
    }
}
fn fields(b: &[u8]) -> Option<Vec<(u64, Field<'_>)>> {
    let (mut i, mut out) = (0, vec![]);
    while i < b.len() {
        let t = varint(b, &mut i)?;
        let v = match t & 7 {
            0 => Field::Number(varint(b, &mut i)? as f64),
            5 => {
                i += 4;
                Field::Number(f32::from_bits(le32(b.get(i - 4..i)?, 0)) as f64)
            }
            2 => {
                let n = varint(b, &mut i)? as usize;
                i += n;
                Field::Bytes(b.get(i - n..i)?)
            }
            _ => return None,
        };
        out.push((t >> 3, v));
    }
    Some(out)
}
fn all(b: &[u8], n: u64) -> Option<Vec<&[u8]>> {
    Some(fields(b)?.into_iter().filter_map(|(k, v)| if let (true, Field::Bytes(v)) = (k == n, v) { Some(v) } else { None }).collect())
}
fn value(b: &[u8], n: u64) -> Option<f64> {
    fields(b)?.into_iter().find_map(|(k, v)| if let (true, Field::Number(v)) = (k == n, v) { Some(v) } else { None })
}
fn path<'a>(b: &'a [u8], p: &[u64]) -> Option<&'a [u8]> {
    p.iter().try_fold(b, |b, &n| all(b, n)?.into_iter().next())
}
/// the length-delimited field at `at`, and what follows it
fn message(b: &[u8], at: usize) -> Option<(&[u8], usize)> {
    let mut i = at + 1;
    let n = varint(b, &mut i)? as usize;
    Some((b.get(i..i + n)?, i + n))
}

fn tuning(lut: &[u8], g3a: &[u8], at: usize) -> Option<Vec<u8>> {
    let mut whites = vec![];
    for p in all(path(lut, &[3])?, 7)? {
        let k = value(p, 1)?;
        if k <= 15000.0 { // (above, blue runs away: no light people have)
            whites.push([value(p, 2)?, value(p, 3)?, k]);
        }
    }
    let (_, at) = message(g3a, at)?;
    let mut lights: Vec<(f64, f64, &[u8])> = vec![];
    for light in all(path(message(g3a, at)?.0, &[1, 1])?, 2)? {
        if value(path(light, &[1])?, 2)? != 1800.0 {
            continue; // (the middle brightness; the others differ little)
        }
        for t in all(light, 3)? {
            let range = path(t, &[1])?;
            lights.push((value(range, 2)?, value(range, 1)?, path(t, &[2, 1])?.get(..36)?));
        }
    }
    lights.sort_by(|a, b| a.0.total_cmp(&b.0));
    if lights.len() != 5 {
        return None;
    }
    for i in 1..5 {
        if lights[i - 1].1 > lights[i].0 { // (ranges overlap: meet half way)
            let half = (lights[i - 1].1 + lights[i].0) / 2.0;
            (lights[i - 1].1, lights[i].0) = (half, half);
        }
    }
    let real = |v: f64| (v as f32).to_le_bytes();
    let mut out = [&b"RWCISP02"[..], &words(&[1]), &real(0.0), &real(10000.0), &words(&[5])].concat();
    for (from, to, matrix) in lights {
        out.extend([&real(from)[..], &real(to), matrix].concat());
    }
    out.extend(words(&[0, whites.len() as u32]));
    whites.iter().flatten().for_each(|&v| out.extend(real(v)));
    Some(out)
}
/// (sensor, its white points' file, its matrices' place in libg3a.so)
const SENSORS: [(&str, &str, usize); 3] = [("sandworm", "rear_wide", 0x15bfc6), ("dokkaebi", "front_normal", 0x29925b), ("boitata", "rear", 0x1509b9)];

pub fn tunings(g3a: &[u8], lut: impl Fn(&str) -> R<Vec<u8>>) -> R<HashMap<String, Vec<u8>>> {
    SENSORS.iter().map(|(sensor, name, at)| {
        let t = tuning(&lut(&format!("/etc/camera/ghawb_para_lut_{name}.binarypb"))?, g3a, *at).ok_or_else(|| other("the camera's colours cannot be read"))?;
        Ok((format!("camera-{sensor}.isp"), t))
    }).collect()
}
