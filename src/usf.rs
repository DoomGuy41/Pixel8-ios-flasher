//! The setup of the Pixel 8's sensor hub (Google's USF on the AoC) as one file, for the kernel's driver: Google's own scripts from the
//! vendor partition, with what Android asks and says around them (usf.txt; HakiOS' tools/usfgen.py has the reasons). It is the same for
//! every Pixel 8: where the phone's own calibration goes, it says so, and the driver reads that on the phone.
use crate::num::*;

pub const SCRIPTS: [&str; 8] = ["shiba_common", "shiba_proto_1_1", "shiba_proto_1_0", "shiba_evt", "shiba_evt_win", "shiba_dvt", "append/motion_state", "append/power"];
const PART: usize = 940;

fn message(kind: u32, body: &[u8]) -> Vec<u8> {
    [&words(&[12, 0x000c0008, 0x00080004, 8, kind, 4, body.len() as u32]), body].concat()
}
/// The messages that put one script into the hub's registry: one, or its parts.
fn script(number: u32, text: &[u8]) -> Vec<Vec<u8>> {
    let n = text.len() as u32 + 1;
    let mut data = [&words(&[12, 0x000c0008, 0x00040008, 8, 0x00036100, 4, n]), text, &[0]].concat();
    pad(&mut data, 4);
    let head = words(&[16, 0x0014000c, 0x000c0008, 0x00100004, 12, 5, 0x18, number, 4, data.len() as u32]);
    let whole = message(1, &[head, data].concat());
    if whole.len() <= PART {
        return vec![whole];
    }
    let all = whole.len() as u32;
    whole.chunks(PART).enumerate().map(|(i, d)| {
        let n = d.len() as u32;
        let head = if i == 0 { words(&[16, 0x0010000c, 0x00040008, 0x000c0000, 12, all, 1, 4, n]) } else { words(&[16, 0x0014000c, 0x0008000c, 0x00100004, 12, (i * PART) as u32, all, 1, 4, n]) };
        message(3, &[&head, d].concat())
    }).collect()
}

/// the scripts' texts, in the order of SCRIPTS
pub fn pack(scripts: &[Vec<u8>]) -> Vec<u8> {
    let mut out = b"USF1".to_vec();
    let mut record = |channel: u8, kind: u8, m: &[u8]| {
        out.extend((m.len() as u16).to_le_bytes());
        out.extend([channel, kind]);
        out.extend(m);
    };
    let around = |when: &str| {
        include_str!("usf.txt").lines().map(|l| l.split(' ').collect::<Vec<_>>()).filter(|w| w[0] == when).map(|w| {
            let body: Vec<u8> = (0..w[3].len()).step_by(2).map(|i| u8::from_str_radix(&w[3][i..i + 2], 16).unwrap()).collect();
            (w[1].parse().unwrap(), w[2].parse().unwrap(), [message(1, &body), vec![0; 4]].concat())
        }).collect::<Vec<(u8, u8, Vec<u8>)>>()
    };
    around("before").iter().for_each(|(c, k, m)| record(*c, *k, m));
    for (i, text) in scripts.iter().enumerate() {
        let parts = script(7 + i as u32, text);
        parts.iter().enumerate().for_each(|(j, m)| record(0, (j == parts.len() - 1) as u8, &[&m[..], &[0; 4]].concat()));
    }
    record(0, 5, &words(&[7 + scripts.len() as u32]));
    around("after").iter().for_each(|(c, k, m)| record(*c, *k, m));
    out
}
