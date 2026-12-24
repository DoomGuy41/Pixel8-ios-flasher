//! The phone in fastboot, over USB, without Google's program. This file has the only commands this program ever gives it: questions,
//! writing `userdata` and `boot_a`, the active slot, unlocking when the user asks, and restarting. Nothing here locks the bootloader or
//! writes another partition: with iOS installed, a locked bootloader can leave a phone that starts nothing.
use crate::{num::*, stop::{At, Progress, R, Stop, fail, other}, userdata::{self, RAW, SKIP}};
use nusb::{DeviceInfo, Endpoint, MaybeFuture, transfer::{Buffer, Bulk, In, Out}};
use std::{fs::File, io::{Read, Seek, SeekFrom, Write}, path::Path, time::Duration};

const BLOCK: u64 = 4096;
const QUICK: Duration = Duration::from_secs(10);
const SLOW: Duration = Duration::from_secs(600); // writing hundreds of megabytes, or a person who reads the phone's question

/// What carries the bytes: USB, or a pretended phone in the tests.
pub trait Wire {
    fn send(&mut self, data: &[u8]) -> R<()>;
    /// all that was given is on the phone
    fn sent(&mut self) -> R<()>;
    /// one answer, 256 bytes at most
    fn answer(&mut self, wait: Duration) -> R<Vec<u8>>;
}

struct Usb {
    out: nusb::io::EndpointWrite<Bulk>,
    back: Endpoint<Bulk, In>,
}
fn silent(_: impl std::fmt::Display) -> Stop {
    Stop::new("e_silent")
}
impl Wire for Usb {
    fn send(&mut self, data: &[u8]) -> R<()> {
        self.out.write_all(data).map_err(silent)
    }
    fn sent(&mut self) -> R<()> {
        self.out.flush().map_err(silent)
    }
    fn answer(&mut self, wait: Duration) -> R<Vec<u8>> {
        let room = self.back.max_packet_size().max(256).next_multiple_of(self.back.max_packet_size());
        let c = self.back.transfer_blocking(Buffer::new(room), wait);
        c.status.map_err(silent)?;
        Ok(c.buffer[..c.actual_len].to_vec())
    }
}

/// Google's phones in fastboot (class 0xff, 0x42, 3; where the system does not tell the classes: the bootloader's own number)
fn is_fastboot(d: &DeviceInfo) -> bool {
    d.vendor_id() == 0x18d1 && (d.product_id() == 0x4ee0 || d.interfaces().any(|i| (i.class(), i.subclass(), i.protocol()) == (0xff, 0x42, 3)))
}

/// The one phone in fastboot, or none.
pub fn find() -> R<Option<Phone>> {
    let mut all = nusb::list_devices().wait().map_err(other)?.filter(is_fastboot);
    let Some(d) = all.next() else { return Ok(None) };
    if all.next().is_some() {
        return Err(Stop::new("e_many"));
    }
    let blocked = |e: nusb::Error| Stop::new("e_access").with("why", e);
    let device = d.open().wait().map_err(blocked)?;
    let number = device.active_configuration().map_err(other)?.interfaces().find(|i| {
        let a = i.first_alt_setting();
        (a.class(), a.subclass(), a.protocol()) == (0xff, 0x42, 3)
    }).map(|i| i.interface_number()).ok_or_else(|| Stop::new("e_silent"))?;
    let interface = device.claim_interface(number).wait().map_err(blocked)?;
    let ends: Vec<u8> = interface.descriptor().into_iter().flat_map(|d| d.endpoints().map(|e| e.address()).collect::<Vec<_>>()).collect();
    let (Some(&i), Some(&o)) = (ends.iter().find(|a| *a & 0x80 != 0), ends.iter().find(|a| *a & 0x80 == 0)) else { return Err(Stop::new("e_silent")) };
    let out = interface.endpoint::<Bulk, Out>(o).map_err(other)?.writer(1 << 20).with_num_transfers(4).with_write_timeout(Duration::from_secs(60));
    Ok(Some(Phone { wire: Box::new(Usb { out, back: interface.endpoint::<Bulk, In>(i).map_err(other)? }) }))
}

#[derive(Clone, PartialEq, Debug)]
pub struct State {
    pub unlocked: bool,
    /// userdata, in blocks of 4 KB
    pub blocks: u64,
}

pub struct Phone {
    pub wire: Box<dyn Wire + Send>,
}

impl Phone {
    /// A command, and the phone's last word on it: OKAY's text, or how much data it now waits for.
    fn command(&mut self, command: &str, wait: Duration) -> R<String> {
        self.wire.send(command.as_bytes())?;
        self.wire.sent()?;
        self.heard(wait)
    }
    fn heard(&mut self, wait: Duration) -> R<String> {
        let mut said = vec![];
        loop {
            let a = self.wire.answer(wait)?;
            let word = String::from_utf8_lossy(a.get(4..).unwrap_or(&[])).trim_end_matches('\0').trim().to_string();
            match a.get(..4) {
                Some(b"OKAY" | b"DATA") => return Ok(word),
                Some(b"INFO" | b"TEXT") => said.push(word),
                Some(b"FAIL") => {
                    said.push(word);
                    return fail(said.join(" "));
                }
                _ => return Err(Stop::new("e_silent")),
            }
        }
    }
    fn ask(&mut self, name: &str) -> R<String> {
        self.command(&format!("getvar:{name}"), QUICK)
    }
    fn number(&mut self, name: &str) -> Option<u64> {
        let v = self.ask(name).ok()?;
        u64::from_str_radix(v.strip_prefix("0x").unwrap_or(&v), 16).ok()
    }

    /// Refuses any phone that is not a Pixel 8.
    pub fn check(&mut self) -> R<State> {
        let product = self.ask("product")?;
        if product != "shiba" {
            return Err(Stop::new("e_model").with("product", product));
        }
        let size = self.number("partition-size:userdata").filter(|&s| s > 0).ok_or_else(|| Stop::new("e_size"))?;
        Ok(State { unlocked: self.ask("unlocked")? == "yes", blocks: size / BLOCK })
    }

    /// Asks the phone to unlock: it then shows its own question, answered with its keys. Erases the phone.
    pub fn unlock(&mut self) -> R<()> {
        self.command("flashing unlock", SLOW).map(drop)
    }

    fn download(&mut self, size: u64, write: impl FnOnce(&mut dyn Wire) -> R<()>) -> R<()> {
        let room = self.command(&format!("download:{size:08x}"), QUICK)?;
        if u64::from_str_radix(&room, 16) != Ok(size) {
            return fail(format!("download: {room}"));
        }
        write(&mut *self.wire)?;
        self.wire.sent()?;
        self.heard(SLOW).map(drop)
    }

    /// The whole installation. ERASES the phone's data. blocks: the size the images were made for.
    pub fn install(&mut self, userdata: &Path, boot: &Path, blocks: u64, progress: Progress) -> R<()> {
        let state = self.check()?;
        if !state.unlocked {
            return Err(Stop::new("e_locked"));
        }
        if state.blocks != blocks {
            return Err(Stop::new("e_other_size"));
        }
        let writing = |partition: &'static str| move |e: Stop| if e.key == "e_other" { Stop::new("e_write").with("partition", partition).with("why", &e.values[0].1) } else { e };
        let limit = self.number("max-download-size").unwrap_or(256 << 20).clamp(16 << 20, 1 << 30);
        self.userdata(userdata, blocks, limit, progress).map_err(writing("userdata"))?;
        let image = std::fs::read(boot).at(boot)?;
        self.download(image.len() as u64, |w| w.send(&image)).and_then(|_| self.command("flash:boot_a", SLOW)).map_err(writing("boot_a"))?;
        self.command("set_active:a", QUICK)?;
        let _ = self.command("reboot", QUICK); // (it may be gone before it answers)
        Ok(())
    }

    /// A sparse image, in pieces the phone's memory holds, each a sparse image of its own.
    fn userdata(&mut self, path: &Path, blocks: u64, limit: u64, progress: Progress) -> R<()> {
        let mut f = File::open(path).at(path)?;
        let pieces = pieces(&chunks(&mut f, blocks)?, (limit - 28 - 12) / BLOCK);
        let (total, mut done) = (pieces.iter().flatten().map(|r| r.2).sum::<u64>(), 0);
        let mut buffer = vec![0; 1 << 20];
        for piece in &pieces {
            let (mut parts, mut at) = (vec![], 0); // (header, where its data is in the file, blocks)
            for &(block, from, n) in piece {
                if block > at {
                    parts.push((userdata::chunk(SKIP, block - at, 0), 0, 0));
                }
                parts.push((userdata::chunk(RAW, n, n * BLOCK), from, n));
                at = block + n;
            }
            if at < blocks {
                parts.push((userdata::chunk(SKIP, blocks - at, 0), 0, 0));
            }
            let size = 28 + parts.iter().map(|p| 12 + p.2 * BLOCK).sum::<u64>();
            self.download(size, |w| {
                w.send(&userdata::sparse_head(blocks, parts.len() as u32))?;
                for (head, from, n) in &parts {
                    w.send(head)?;
                    f.seek(SeekFrom::Start(*from)).at(path)?;
                    let mut left = n * BLOCK;
                    while left > 0 {
                        let k = left.min(buffer.len() as u64) as usize;
                        f.read_exact(&mut buffer[..k]).at(path)?;
                        w.send(&buffer[..k])?;
                        left -= k as u64;
                        done += k as u64 / BLOCK;
                        progress(done, total)?;
                    }
                }
                Ok(())
            })?;
            self.command("flash:userdata", SLOW)?;
        }
        Ok(())
    }
}

/// (block, where its data is in the file, blocks) of each stretch of data in our sparse image
fn chunks(f: &mut File, blocks: u64) -> R<Vec<(u64, u64, u64)>> {
    let mut h = [0; 28];
    f.read_exact(&mut h)?;
    if le32(&h, 0) != 0xed26ff3a || le32(&h, 16) as u64 != blocks {
        return Err(Stop::new("e_other_size"));
    }
    let (mut at, mut block, mut out) = (28, 0, vec![]);
    for _ in 0..le32(&h, 20) {
        let mut c = [0; 12];
        f.seek(SeekFrom::Start(at))?;
        f.read_exact(&mut c)?;
        let n = le32(&c, 4) as u64;
        match le16(&c, 0) {
            RAW => out.push((block, at + 12, n)),
            SKIP => {}
            _ => return fail("userdata.simg is damaged"),
        }
        at += le32(&c, 8) as u64;
        block += n;
    }
    if block == blocks && f.metadata()?.len() == at { Ok(out) } else { fail("userdata.simg is damaged") }
}
/// The stretches shared out: no piece holds more than `room` blocks, its headers counted.
fn pieces(all: &[(u64, u64, u64)], room: u64) -> Vec<Vec<(u64, u64, u64)>> {
    let (mut out, mut left) = (vec![vec![]], room);
    for &(mut block, mut from, mut n) in all {
        while n > 0 {
            if left < 2 {
                out.push(vec![]);
                left = room;
            }
            let k = n.min(left - 1); // (a block for the headers: 24 bytes at most)
            out.last_mut().unwrap().push((block, from, k));
            left -= k + 1;
            (block, from, n) = (block + k, from + k * BLOCK, n - k);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    /// A phone of 30000 blocks that takes 16 MB at a time.
    #[derive(Default)]
    struct Pretend {
        got: Vec<u8>,
        wants: usize,
        said: Vec<Vec<u8>>,
        flash: Arc<Mutex<(Vec<u8>, Vec<String>)>>,
        locked: bool,
    }
    const BLOCKS: usize = 30000;
    impl Wire for Pretend {
        fn send(&mut self, d: &[u8]) -> R<()> {
            self.got.extend(d);
            Ok(())
        }
        fn sent(&mut self) -> R<()> {
            if self.wants > 0 {
                assert_eq!(self.got.len(), self.wants);
                self.wants = 0;
                self.said.push(b"OKAY".to_vec());
                return Ok(());
            }
            let c = String::from_utf8(std::mem::take(&mut self.got)).unwrap();
            self.flash.lock().unwrap().1.push(c.clone());
            let a: Vec<&[u8]> = match &c[..] {
                "getvar:product" => vec![b"OKAYshiba"],
                "getvar:unlocked" => vec![if self.locked { b"OKAYno" } else { b"OKAYyes" }],
                "getvar:partition-size:userdata" => vec![b"INFOone moment", b"OKAY0x7530000"],
                "getvar:max-download-size" => vec![b"OKAY0x1000000"],
                "set_active:a" | "reboot" => vec![b"OKAY"],
                c if c.starts_with("download:") => {
                    self.wants = usize::from_str_radix(&c[9..], 16).unwrap();
                    assert!(self.wants <= 64 << 20);
                    self.said.push([b"DATA", &c.as_bytes()[9..]].concat());
                    vec![]
                }
                _ => vec![b"FAILunknown"],
            };
            self.said.extend(a.iter().map(|a| a.to_vec()));
            Ok(())
        }
        fn answer(&mut self, _: Duration) -> R<Vec<u8>> {
            Ok(self.said.remove(0))
        }
    }
    /// (what was sent is kept apart from the commands: this one takes the data)
    struct Split(Pretend, Vec<u8>);
    impl Wire for Split {
        fn send(&mut self, d: &[u8]) -> R<()> {
            self.0.send(d)
        }
        fn sent(&mut self) -> R<()> {
            if self.0.wants > 0 {
                self.0.sent()?;
                self.1 = std::mem::take(&mut self.0.got);
                return Ok(());
            }
            if self.0.got.starts_with(b"flash:") {
                let c = String::from_utf8(std::mem::take(&mut self.0.got)).unwrap();
                let mut f = self.0.flash.lock().unwrap();
                f.1.push(c.clone());
                if c == "flash:userdata" {
                    assert!(self.1.len() <= 16 << 20);
                    let (d, mut at, mut block) = (&self.1, 28, 0);
                    assert_eq!((le32(d, 0), le32(d, 16) as usize), (0xed26ff3a, BLOCKS));
                    for _ in 0..le32(d, 20) {
                        let (n, size) = (le32(d, at + 4) as usize, le32(d, at + 8) as usize);
                        if le16(d, at) == RAW {
                            f.0[block * 4096..][..n * 4096].copy_from_slice(&d[at + 12..at + size]);
                        }
                        (at, block) = (at + size, block + n);
                    }
                    assert_eq!((at, block), (d.len(), BLOCKS));
                }
                self.0.said.push(b"OKAY".to_vec());
                return Ok(());
            }
            self.0.sent()
        }
        fn answer(&mut self, w: Duration) -> R<Vec<u8>> {
            self.0.answer(w)
        }
    }

    #[test]
    fn install() {
        let folder = std::env::temp_dir().join(format!("pixel8-test-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (a, b) = (folder.join("a"), folder.join("b"));
        // data at 0..9000, a hole, 12000..12010, a hole, the last 5 blocks
        let data = |from: usize, n: usize| -> Vec<u8> { (0..n * 4096).map(|i| ((from * 4096 + i) * 7919 >> 8) as u8 | 1).collect() };
        let mut image = userdata::sparse_head(BLOCKS as u64, 5).to_vec();
        let mut want = vec![0; BLOCKS * 4096];
        for (kind, at, n) in [(RAW, 0, 9000), (SKIP, 9000, 3000), (RAW, 12000, 10), (SKIP, 12010, 17985), (RAW, 29995, 5)] {
            let d = if kind == RAW { data(at, n) } else { vec![] };
            image.extend(userdata::chunk(kind, n as u64, d.len() as u64));
            image.extend(&d);
            want[at * 4096..][..d.len()].copy_from_slice(&d);
        }
        std::fs::write(&a, image).unwrap();
        std::fs::write(&b, vec![7; 1 << 20]).unwrap();
        let flash = Arc::new(Mutex::new((vec![0; BLOCKS * 4096], vec![])));
        let phone = |locked| Phone { wire: Box::new(Split(Pretend { flash: flash.clone(), locked, ..Default::default() }, vec![])) };
        assert_eq!(phone(true).install(&a, &b, BLOCKS as u64, &|_, _| Ok(())).unwrap_err().key, "e_locked");
        assert_eq!(phone(false).install(&a, &b, 5, &|_, _| Ok(())).unwrap_err().key, "e_other_size");
        assert!(!flash.lock().unwrap().1.iter().any(|c| c.starts_with("flash")));
        phone(false).install(&a, &b, BLOCKS as u64, &|_, _| Ok(())).unwrap();
        let f = flash.lock().unwrap();
        assert!(f.0 == want, "the phone holds something else");
        assert_eq!(f.1[f.1.len() - 3..], ["flash:boot_a", "set_active:a", "reboot"]);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
