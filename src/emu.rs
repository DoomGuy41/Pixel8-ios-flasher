//! A small arm64 processor, for the four functions of Google's camera library that build the sensors' tables (camera.rs). It has the
//! instructions those functions use and no others: anything else stops it, with an error. Vectors are 128 bits wide, SVE's too.
use crate::{stop::{R, fail, other}};

pub struct Cpu {
    pub x: [u64; 31],
    pub sp: u64,
    pub pc: u64,
    pub tls: u64,
    v: [[u64; 2]; 32],
    flags: [bool; 4], // N Z C V
    pub memory: Vec<(u64, Vec<u8>)>,
}

/// a bit pattern of a logical instruction
fn pattern(n: u32, r: u32, s: u32) -> Option<u64> {
    let len = 31 - (n << 6 | !s & 63).leading_zeros().min(31);
    if len == 0 {
        return None;
    }
    let size = 1 << len;
    let (r, s) = (r & (size - 1), s & (size - 1));
    let ones = if s == 63 { u64::MAX } else { (1 << (s + 1)) - 1 };
    let mask = if size == 64 { u64::MAX } else { (1 << size) - 1 };
    let e = if r == 0 { ones } else { (ones >> r | ones << (size - r)) & mask };
    Some((0..64 / size).fold(0, |a, i| a | e << (i * size)))
}
fn signed(v: u32, bits: u32) -> i64 {
    ((v as i64) << (64 - bits)) >> (64 - bits)
}
/// f for every lane of 1 << size bytes
fn lanes(size: u32, f: impl Fn(u32) -> u64) -> [u64; 2] {
    let (bits, mut out) = (8 << size, [0; 2]);
    for i in 0..128 / bits {
        let v = if bits == 64 { f(i) } else { f(i) & ((1 << bits) - 1) };
        out[(i * bits / 64) as usize] |= v << (i * bits % 64);
    }
    out
}
fn lane(v: [u64; 2], size: u32, i: u32) -> u64 {
    let bits = 8 << size;
    let w = v[(i * bits / 64) as usize] >> (i * bits % 64);
    if bits == 64 { w } else { w & ((1 << bits) - 1) }
}

impl Cpu {
    pub fn new(memory: Vec<(u64, Vec<u8>)>) -> Cpu {
        Cpu { x: [0; 31], sp: 0, pc: 0, tls: 0, v: [[0; 2]; 32], flags: [false; 4], memory }
    }
    pub fn bytes(&mut self, at: u64, n: usize) -> R<&mut [u8]> {
        let hit = self.memory.iter_mut().find(|m| at >= m.0 && at.saturating_add(n as u64) <= m.0 + m.1.len() as u64);
        hit.map(|m| &mut m.1[(at - m.0) as usize..][..n]).ok_or_else(|| other(format!("the camera library reads outside its memory ({at:#x})")))
    }
    fn load(&mut self, at: u64, n: usize) -> R<u64> {
        let mut b = [0; 8];
        b[..n].copy_from_slice(self.bytes(at, n)?);
        Ok(u64::from_le_bytes(b))
    }
    pub fn store(&mut self, at: u64, n: usize, v: u64) -> R<()> {
        self.bytes(at, n)?.copy_from_slice(&v.to_le_bytes()[..n]);
        Ok(())
    }
    fn r(&self, n: u32) -> u64 {
        if n == 31 { 0 } else { self.x[n as usize] }
    }
    fn rsp(&self, n: u32) -> u64 {
        if n == 31 { self.sp } else { self.x[n as usize] }
    }
    fn set(&mut self, n: u32, v: u64, wide: bool) {
        if n != 31 {
            self.x[n as usize] = if wide { v } else { v as u32 as u64 };
        }
    }
    fn set_sp(&mut self, n: u32, v: u64, wide: bool) {
        if n == 31 { self.sp = v } else { self.set(n, v, wide) }
    }
    fn is(&self, cond: u32) -> bool {
        let [n, z, c, v] = self.flags;
        let r = match cond >> 1 {
            0 => z,
            1 => c,
            2 => n,
            3 => v,
            4 => c && !z,
            5 => n == v,
            6 => n == v && !z,
            _ => return true,
        };
        r != (cond & 1 == 1)
    }
    /// a + b + carry, with the flags
    fn add(&mut self, a: u64, b: u64, carry: bool, wide: bool, flags: bool) -> u64 {
        let bits = if wide { 64 } else { 32 };
        let cut = |v: u64| if wide { v } else { v as u32 as u64 };
        let (a, b) = (cut(a), cut(b));
        let full = a as u128 + b as u128 + carry as u128;
        let r = cut(full as u64);
        if flags {
            let top = |v: u64| v >> (bits - 1) & 1 == 1;
            self.flags = [top(r), r == 0, full >> bits != 0, top(a) == top(b) && top(a) != top(r)];
        }
        r
    }

    /// Loads or stores a general (or, with `vector`, a SIMD) register of n bytes.
    fn move_register(&mut self, load: bool, vector: bool, t: u32, at: u64, n: usize) -> R<()> {
        match (load, vector) {
            (true, false) => {
                let v = self.load(at, n)?;
                self.set(t, v, true);
            }
            (false, false) => self.store(at, n, self.r(t))?,
            (true, true) => {
                let low = self.load(at, n.min(8))?;
                self.v[t as usize] = [low, if n == 16 { self.load(at + 8, 8)? } else { 0 }];
            }
            (false, true) => {
                let v = self.v[t as usize];
                self.store(at, n.min(8), v[0])?;
                if n == 16 {
                    self.store(at + 8, 8, v[1])?;
                }
            }
        }
        Ok(())
    }

    pub fn step(&mut self) -> R<()> {
        let i = self.load(self.pc, 4)? as u32;
        let (d, n, m, wide) = (i & 31, i >> 5 & 31, i >> 16 & 31, i >> 31 == 1);
        let mut next = self.pc + 4;
        let is = |mask: u32, value: u32| i & mask == value;
        let jump = |bits: u32, shift: u32| self.pc.wrapping_add((signed(i >> shift & ((1 << bits) - 1), bits) * 4) as u64);
        let (sub, flags) = (i >> 30 & 1 == 1, i >> 29 & 1 == 1);

        if is(0x1f800000, 0x11000000) { // ADD, SUB (immediate)
            let b = ((i >> 10 & 0xfff) as u64) << if i >> 22 & 1 == 1 { 12 } else { 0 };
            let r = self.add(self.rsp(n), if sub { !b } else { b }, sub, wide, flags);
            if flags { self.set(d, r, wide) } else { self.set_sp(d, r, wide) }
        } else if is(0x1f200000, 0x0b000000) && i >> 22 & 3 != 3 { // ADD, SUB (shifted register)
            let b = self.shifted(m, i, wide);
            let r = self.add(self.r(n), if sub { !b } else { b }, sub, wide, flags);
            self.set(d, r, wide)
        } else if is(0x1fe00000, 0x0b200000) { // ADD, SUB (extended register)
            let v = self.r(m);
            let e = match i >> 13 & 7 { 0 => v as u8 as u64, 1 => v as u16 as u64, 2 => v as u32 as u64, 4 => v as i8 as u64, 5 => v as i16 as u64, 6 => v as i32 as u64, _ => v };
            let b = e << (i >> 10 & 7);
            let r = self.add(self.rsp(n), if sub { !b } else { b }, sub, wide, flags);
            if flags { self.set(d, r, wide) } else { self.set_sp(d, r, wide) }
        } else if is(0x1f800000, 0x12000000) || is(0x1f000000, 0x0a000000) { // AND, ORR, EOR, ANDS and with NOT
            let fixed = is(0x1f800000, 0x12000000);
            let mut b = if fixed { pattern(i >> 22 & 1, i >> 16 & 63, i >> 10 & 63).ok_or_else(|| other("a bad instruction"))? } else { self.shifted(m, i, wide) };
            if !fixed && i >> 21 & 1 == 1 {
                b = !b;
            }
            let a = self.r(n);
            let r = match i >> 29 & 3 { 1 => a | b, 2 => a ^ b, _ => a & b };
            if i >> 29 & 3 == 3 {
                let r = if wide { r } else { r as u32 as u64 };
                self.flags = [r >> if wide { 63 } else { 31 } & 1 == 1, r == 0, false, false];
                self.set(d, r, wide)
            } else if fixed { self.set_sp(d, r, wide) } else { self.set(d, r, wide) }
        } else if is(0x1f800000, 0x12800000) && i >> 29 & 3 != 1 { // MOVN, MOVZ, MOVK
            let (v, s) = ((i >> 5 & 0xffff) as u64, 16 * (i >> 21 & 3));
            let r = match i >> 29 & 3 { 0 => !(v << s), 2 => v << s, _ => self.r(d) & !(0xffff << s) | v << s };
            self.set(d, r, wide)
        } else if is(0x1f800000, 0x13000000) && i >> 29 & 3 != 1 && i >> 29 & 3 != 3 { // SBFM, UBFM
            let (r, s, bits) = (i >> 16 & 63, i >> 10 & 63, if wide { 64 } else { 32 });
            let v = self.r(n);
            let (field, count, up) = if s >= r { (v >> r, s - r + 1, 0) } else { (v, s + 1, bits - r) };
            let low = if count == 64 { field } else { field & ((1 << count) - 1) };
            let r = if i >> 29 & 3 == 0 { ((low << (64 - count)) as i64 >> (64 - count)) as u64 } else { low };
            self.set(d, r << up, wide)
        } else if is(0x1f000000, 0x10000000) { // ADR, ADRP
            let v = signed((i >> 5 & 0x7ffff) << 2 | i >> 29 & 3, 21);
            let r = if wide { (self.pc & !0xfff).wrapping_add((v << 12) as u64) } else { self.pc.wrapping_add(v as u64) };
            self.set(d, r, true)
        } else if is(0x3fe00000, 0x1a800000) { // CSEL, CSINC, CSINV, CSNEG
            let r = if self.is(i >> 12 & 15) { self.r(n) } else {
                let v = if sub { !self.r(m) } else { self.r(m) };
                v.wrapping_add((i >> 10 & 1) as u64)
            };
            self.set(d, r, wide)
        } else if is(0x7fe00000, 0x1b000000) { // MADD, MSUB
            let (p, a) = (self.r(n).wrapping_mul(self.r(m)), self.r(i >> 10 & 31));
            self.set(d, if i >> 15 & 1 == 1 { a.wrapping_sub(p) } else { a.wrapping_add(p) }, wide)
        } else if is(0x7c000000, 0x14000000) { // B, BL
            if wide {
                self.x[30] = next;
            }
            next = jump(26, 0)
        } else if is(0xff000010, 0x54000000) { // B.cond
            if self.is(i & 15) {
                next = jump(19, 5)
            }
        } else if is(0x7e000000, 0x34000000) { // CBZ, CBNZ
            let v = if wide { self.r(d) } else { self.r(d) as u32 as u64 };
            if (v == 0) != (i >> 24 & 1 == 1) {
                next = jump(19, 5)
            }
        } else if is(0x7e000000, 0x36000000) { // TBZ, TBNZ
            if self.r(d) >> (i >> 31 << 5 | i >> 19 & 31) & 1 == (i >> 24 & 1) as u64 {
                next = jump(14, 5)
            }
        } else if is(0xfffffc1f, 0xd61f0000) { // BR
            next = self.r(n)
        } else if is(0xfffffc1f, 0xd63f0000) { // BLR
            let to = self.r(n);
            self.x[30] = next;
            next = to
        } else if is(0xfffffc1f, 0xd65f0000) || i == 0xd65f0bff { // RET, RETAA
            next = if i == 0xd65f0bff { self.x[30] } else { self.r(n) }
        } else if is(0xfffff01f, 0xd503201f) { // NOP, PACIASP, AUTIASP
        } else if is(0xffffffe0, 0xd53bd040) { // MRS TPIDR_EL0
            self.set(d, self.tls, true)
        } else if is(0x3a000000, 0x28000000) && i >> 30 != 1 || is(0xfe000000, 0x6c000000) { // LDP, STP
            let (vector, load, t2) = (i >> 26 & 1 == 1, i >> 22 & 1 == 1, i >> 10 & 31);
            let size = if vector { 4 << (i >> 30) } else if wide { 8 } else { 4 };
            let (base, off) = (self.rsp(n), (signed(i >> 15 & 127, 7) * size as i64) as u64);
            let (mode, moved) = (i >> 23 & 3, base.wrapping_add(off));
            let at = if mode == 1 { base } else { moved };
            self.move_register(load, vector, d, at, size)?;
            self.move_register(load, vector, t2, at + size as u64, size)?;
            if mode & 1 == 1 {
                self.set_sp(n, moved, true)
            }
        } else if is(0x3ffffc00, 0x38bfc000) { // LDAPR
            self.move_register(true, false, d, self.rsp(n), 1 << (i >> 30))?
        } else if is(0x3a000000, 0x38000000) { // LDR, STR
            let (vector, opc) = (i >> 26 & 1 == 1, i >> 22 & 3);
            let scale = if vector && opc & 2 != 0 { 4 } else { i >> 30 };
            if !vector && opc > 1 || vector && opc & 2 != 0 && i >> 30 != 0 {
                return self.unknown(i);
            }
            let base = self.rsp(n);
            let near = signed(i >> 12 & 0x1ff, 9) as u64;
            let (at, after) = if i >> 24 & 1 == 1 {
                (base + (((i >> 10 & 0xfff) as u64) << scale), None)
            } else {
                match (i >> 21 & 1, i >> 10 & 3) {
                    (0, 0) => (base.wrapping_add(near), None),
                    (0, 1) => (base, Some(base.wrapping_add(near))),
                    (0, 3) => (base.wrapping_add(near), Some(base.wrapping_add(near))),
                    (1, 2) if i >> 13 & 7 == 3 => (base.wrapping_add(self.r(m) << if i >> 12 & 1 == 1 { scale } else { 0 }), None),
                    _ => return self.unknown(i),
                }
            };
            self.move_register(opc & 1 == 1, vector, d, at, 1 << scale)?;
            if let Some(a) = after {
                self.set_sp(n, a, true)
            }
        } else {
            self.vector(i)?;
        }
        self.pc = next;
        Ok(())
    }

    fn shifted(&self, m: u32, i: u32, wide: bool) -> u64 {
        let (v, s) = (self.r(m), i >> 10 & 63);
        match (i >> 22 & 3, wide) {
            (0, _) => v << s,
            (1, true) => v >> s,
            (1, false) => (v as u32 >> (s & 31)) as u64,
            (2, true) => (v as i64 >> s) as u64,
            (2, false) => (v as i32 >> (s & 31)) as u64,
            (_, true) => v.rotate_right(s),
            (_, false) => (v as u32).rotate_right(s) as u64,
        }
    }
    fn unknown(&self, i: u32) -> R<()> {
        fail(format!("the camera library has an instruction this program does not know ({i:08x} at {:#x})", self.pc))
    }

    fn vector(&mut self, i: u32) -> R<()> {
        let (d, n, m, full) = ((i & 31) as usize, i >> 5 & 31, i >> 16 & 31, i >> 30 & 1 == 1);
        let is = |mask: u32, value: u32| i & mask == value;
        let size = i >> 22 & 3;
        let z = |k: u32| self.v[k as usize];
        let cut = |v: [u64; 2]| if full { v } else { [v[0], 0] };
        self.v[d] = if is(0xbfe0fc00, 0x0e000c00) { // DUP (general)
            let v = self.r(n);
            cut(lanes((i >> 16 & 31).trailing_zeros(), |_| v))
        } else if is(0xbfe0fc00, 0x2e601c00) { // BSL
            let (s, a, b) = (z(d as u32), z(n), z(m));
            cut([a[0] & s[0] | b[0] & !s[0], a[1] & s[1] | b[1] & !s[1]])
        } else if is(0xbf3ffc00, 0x0e20a800) { // CMLT (zero)
            let v = z(n);
            cut(lanes(size, |k| if lane(v, size, k) >> ((8 << size) - 1) & 1 == 1 { u64::MAX } else { 0 }))
        } else if is(0x9ff80c00, 0x0f000400) { // MOVI
            let (v, how) = ((i >> 16 & 7) << 5 | n, i >> 12 & 15);
            let v = if how == 14 && i >> 29 & 1 == 1 {
                (0..8).fold(0, |a, k| a | if v >> k & 1 == 1 { 0xff << (8 * k) } else { 0 })
            } else if how & 9 == 0 && i >> 29 & 1 == 0 {
                let w = (v << (8 * (how >> 1))) as u64;
                w << 32 | w
            } else {
                return self.unknown(i);
            };
            cut([v, v])
        } else if is(0xbf80fc00, 0x0f005400) && i >> 19 & 15 != 0 { // SHL
            let (size, v) = (31 - (i >> 19 & 15).leading_zeros(), z(n));
            let s = (i >> 16 & 127) - (8 << size);
            cut(lanes(size, |k| lane(v, size, k) << s))
        } else if is(0xff80fc00, 0x2f00a400) && i >> 19 & 15 != 0 { // USHLL
            let (size, v) = (31 - (i >> 19 & 15).leading_zeros(), z(n));
            let s = (i >> 16 & 127) - (8 << size);
            lanes(size + 1, |k| lane(v, size, k) << s)
        } else if is(0xff20f000, 0x04204000) { // INDEX
            let from = if i >> 10 & 1 == 1 { self.r(n) } else { signed(n, 5) as u64 };
            let by = if i >> 11 & 1 == 1 { self.r(m) } else { signed(m, 5) as u64 };
            lanes(size, |k| from.wrapping_add(by.wrapping_mul(k as u64)))
        } else if is(0xff3fc000, 0x2520c000) { // ADD (immediate)
            let (v, b) = (z(d as u32), ((i >> 5 & 0xff) as u64) << if i >> 13 & 1 == 1 { 8 } else { 0 });
            lanes(size, |k| lane(v, size, k).wrapping_add(b))
        } else if is(0xff20fc00, 0x04200000) { // ADD (vectors)
            let (a, b) = (z(n), z(m));
            lanes(size, |k| lane(a, size, k).wrapping_add(lane(b, size, k)))
        } else if is(0xffe0fc00, 0x04603000) { // ORR (vectors)
            let (a, b) = (z(n), z(m));
            [a[0] | b[0], a[1] | b[1]]
        } else if is(0xff3ffc00, 0x05203800) { // DUP (general, scalable)
            let v = self.rsp(n);
            lanes(size, |_| v)
        } else if is(0xfffc0000, 0x05c00000) { // DUPM
            let v = pattern(i >> 17 & 1, i >> 11 & 63, i >> 5 & 63).ok_or_else(|| other("a bad instruction"))?;
            [v, v]
        } else if is(0xffe0f800, 0x04205000) { // ADDVL
            let v = self.rsp(m).wrapping_add((signed(i >> 5 & 63, 6) * 16) as u64);
            self.set_sp(d as u32, v, true);
            return Ok(());
        } else if is(0xffc0e000, 0x85804000) || is(0xffc0e000, 0xe5804000) { // LDR, STR (a vector)
            let at = self.rsp(n).wrapping_add((signed((i >> 16 & 63) << 3 | i >> 10 & 7, 9) * 16) as u64);
            return self.move_register(i >> 29 & 7 == 4, true, d as u32, at, 16);
        } else {
            return self.unknown(i);
        };
        Ok(())
    }
}
