//! Bytes by position: of a file, of memory, or of a web server that gives parts of files (https alone).
use crate::stop::{At, CANCEL, R, Stop, fail, other};
use std::{fs::File, io::Read, path::Path, sync::{Arc, OnceLock}, time::Duration};

const PIECE: u64 = 32 << 20; // one request: what is lost when a connection breaks
const ATTEMPTS: u32 = 30;

#[derive(Clone)]
enum Where {
    File(Arc<File>),
    Memory(Arc<Vec<u8>>),
    Web(Arc<str>),
}

/// A stretch of it, read as if it were all there is.
#[derive(Clone)]
pub struct Source {
    at: Where,
    base: u64,
    pub size: u64,
}

fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::Agent::config_builder()
            .https_only(true)
            .timeout_connect(Some(Duration::from_secs(30)))
            .timeout_recv_response(Some(Duration::from_secs(60)))
            .timeout_recv_body(Some(Duration::from_secs(900)))
            .user_agent("pixel8-ios-flasher")
            .build()
            .into()
    })
}

/// a small file of a web server, whole
pub fn fetch(url: &str) -> R<Vec<u8>> {
    let mut r = agent().get(url).call().map_err(|e| web(url, e))?;
    r.body_mut().with_config().limit(1 << 24).read_to_vec().map_err(|e| web(url, e))
}

fn web(url: &str, e: impl std::fmt::Display) -> Stop {
    let host = url.split('/').nth(2).unwrap_or(url).to_string();
    Stop::new("e_net").with("host", host).with("why", e)
}

impl Source {
    pub fn open(place: &str) -> R<Source> {
        if place.starts_with("https://") {
            // (its first byte alone: the answer says how many there are, and that parts can be asked for)
            let r = agent().get(place).header("Range", "bytes=0-0").call().map_err(|e| web(place, e))?;
            let size = r.headers().get("content-range").and_then(|v| v.to_str().ok()).and_then(|v| v.rsplit('/').next()?.parse().ok());
            return Ok(Source { at: Where::Web(place.into()), base: 0, size: size.ok_or_else(|| web(place, "this server gives no parts of a file"))? });
        }
        Source::file(Path::new(place))
    }
    pub fn file(path: &Path) -> R<Source> {
        let f = File::open(path).at(path)?;
        let size = f.metadata().at(path)?.len();
        Ok(Source { at: Where::File(Arc::new(f)), base: 0, size })
    }
    pub fn memory(data: Vec<u8>) -> Source {
        Source { size: data.len() as u64, at: Where::Memory(Arc::new(data)), base: 0 }
    }
    pub fn part(&self, at: u64, size: u64) -> R<Source> {
        if at + size > self.size {
            return fail("a file is cut short");
        }
        Ok(Source { at: self.at.clone(), base: self.base + at, size })
    }

    pub fn read(&self, at: u64, n: usize) -> R<Vec<u8>> {
        let mut out = vec![0; n];
        self.fill(at, &mut out)?;
        Ok(out)
    }
    pub fn fill(&self, at: u64, out: &mut [u8]) -> R<()> {
        if at + out.len() as u64 > self.size {
            return fail("a file is cut short");
        }
        match &self.at {
            Where::File(f) => {
                let (mut done, at) = (0, self.base + at);
                while done < out.len() {
                    match read_at(f, &mut out[done..], at + done as u64)? {
                        0 => return fail("a file is cut short"),
                        n => done += n,
                    }
                }
            }
            Where::Memory(m) => out.copy_from_slice(&m[(self.base + at) as usize..][..out.len()]),
            Where::Web(_) => self.stream(at, out.len() as u64)?.fill(out)?,
        }
        Ok(())
    }
    /// the bytes from `at` on, in order
    pub fn stream(&self, at: u64, size: u64) -> R<Stream> {
        if at + size > self.size {
            return fail("a file is cut short");
        }
        Ok(Stream { source: self.clone(), at, end: at + size, web: None, piece: 0 })
    }
}

#[cfg(unix)]
fn read_at(f: &File, b: &mut [u8], at: u64) -> std::io::Result<usize> {
    std::os::unix::fs::FileExt::read_at(f, b, at)
}
#[cfg(windows)]
fn read_at(f: &File, b: &mut [u8], at: u64) -> std::io::Result<usize> {
    std::os::windows::fs::FileExt::seek_read(f, b, at)
}

/// Read in order; a request that breaks off is taken up again where it stopped.
pub struct Stream {
    source: Source,
    at: u64,
    end: u64,
    web: Option<Box<dyn Read + Send>>,
    piece: u64, // what is left of the request
}

impl Stream {
    pub fn left(&self) -> u64 {
        self.end - self.at
    }
    pub fn skip(&mut self, n: u64) {
        self.at += n;
        self.web = None;
    }
    /// fills `out` whole
    pub fn fill(&mut self, out: &mut [u8]) -> R<()> {
        if out.len() as u64 > self.left() {
            return fail("a file is cut short");
        }
        let Where::Web(url) = self.source.at.clone() else {
            self.source.fill(self.at, out)?;
            self.at += out.len() as u64;
            return Ok(());
        };
        let (mut done, mut tries) = (0, 0);
        while done < out.len() {
            match self.some(&url, &mut out[done..]) {
                Ok(n) => {
                    done += n;
                    self.at += n as u64;
                    self.piece -= n as u64;
                    tries = 0;
                }
                Err(e) => {
                    self.web = None;
                    tries += 1;
                    if tries == ATTEMPTS {
                        return Err(e);
                    }
                    if CANCEL.load(std::sync::atomic::Ordering::Relaxed) {
                        return Err(Stop::new("cancelled"));
                    }
                    std::thread::sleep(Duration::from_millis(200 * tries.min(25) as u64));
                }
            }
        }
        Ok(())
    }
    fn some(&mut self, url: &str, out: &mut [u8]) -> R<usize> {
        if self.web.is_none() || self.piece == 0 {
            self.piece = PIECE.min(self.end - self.at);
            let first = self.source.base + self.at;
            let r = agent().get(url).header("Range", format!("bytes={first}-{}", first + self.piece - 1)).call().map_err(|e| web(url, e))?;
            if r.status() != 206 {
                return Err(web(url, "this server gives no parts of a file"));
            }
            self.web = Some(Box::new(r.into_body().into_reader()));
        }
        let n = out.len().min(self.piece as usize);
        match self.web.as_mut().unwrap().read(&mut out[..n]) {
            Ok(0) => Err(web(url, "the connection closed early")),
            Ok(n) => Ok(n),
            Err(e) => Err(web(url, e)),
        }
    }
}

/// Google's or Apple's name in front of a failure
pub fn of<T>(who: &str, r: R<T>) -> R<T> {
    r.map_err(|e| if e.key == "e_other" { other(format!("{who}: {}", e.values[0].1)) } else { e })
}
