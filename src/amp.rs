//! The speakers' amplifiers (cs35l41): their signal processor's program and settings, as the plain list of writes Linux' driver makes of
//! them (HakiOS' tools/ampfw.py). "AMPF", a count, then for each: which amplifiers (1, 2 or both), register, length, data.
use crate::{num::*, stop::{R, fail}};

const PM: u32 = 0x10;
const XM_PACKED: u32 = 0x11;
const YM_PACKED: u32 = 0x12;
const XM: u32 = 5;
const YM: u32 = 6;

fn register(t: u32, off: u32) -> Option<u32> {
    Some(match t {
        XM => 0x2800000 + off * 4,
        YM => 0x3400000 + off * 4,
        XM_PACKED => 0x2000000 + off * 3 & !3,
        YM_PACKED => 0x2c00000 + off * 3 & !3,
        PM => 0x3800000 + off * 5,
        _ => return None,
    })
}
type Block<'a> = (u32, &'a [u8]);

fn program(d: &[u8]) -> Option<Vec<Block<'_>>> {
    if d.get(..4)? != b"WMFW" || *d.get(10)? != 4 {
        return None;
    }
    let (mut at, mut out) = (le32(d, 4) as usize, vec![]);
    while at + 8 < d.len() {
        let (w, n) = (le32(d, at), le32(d, at + 4) as usize);
        let data = d.get(at + 8..at + 8 + n)?;
        if let Some(r) = if w >> 24 == 0xf0 { Some(w & 0xffffff) } else { register(w >> 24, w & 0xffffff) } {
            out.push((r, data));
        }
        at += 8 + n;
    }
    Some(out)
}
fn settings(d: &[u8]) -> Option<Vec<Block<'_>>> {
    if d.get(..4)? != b"WMDR" || *d.get(11)? != 1 {
        return None;
    }
    let (mut at, mut out) = (le32(d, 4) as usize, vec![]);
    while at + 20 < d.len() {
        let (off, t, algorithm, n) = (le16(d, at) as u32, le16(d, at + 2) as u32, le32(d, at + 4), le32(d, at + 16) as usize);
        let data = d.get(at + 20..at + 20 + n)?;
        match t {
            0xf000 => out.push((off, data)),
            0xfc00 | 0xfe00 | 0xff00 => {}
            _ => {
                // (where each algorithm's memory starts, as the amplifier itself tells Android)
                let x = [XM, XM_PACKED].contains(&t);
                let base = match algorithm {
                    0xcd => if x { 0x94 } else { 0xe },
                    0xf20b => if x { 0x17c } else { 0 },
                    _ => return None,
                };
                out.push((register(t, base).filter(|_| t != PM)? + off, data));
            }
        }
        at += (n + 20).next_multiple_of(4);
    }
    Some(out)
}

/// the program both have, the settings of each
pub fn pack(both: &[u8], one: &[u8], two: &[u8]) -> R<Vec<u8>> {
    let (Some(both), Some(one), Some(two)) = (program(both), settings(one), settings(two)) else { return fail("the amplifier's firmware cannot be read") };
    let mut out = [&b"AMPF"[..], &((both.len() + one.len() + two.len()) as u32).to_le_bytes()].concat();
    for (mask, blocks) in [(3, both), (1, one), (2, two)] {
        for (r, data) in blocks {
            out.extend(words(&[mask, r, data.len() as u32]));
            out.extend(data);
            pad(&mut out, 4);
        }
    }
    Ok(out)
}
