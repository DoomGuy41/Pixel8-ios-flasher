//! What stops the work: something the user has to know, as a key of the texts and what goes into it.
use std::fmt::Display;

#[derive(Debug, Clone)]
pub struct Stop {
    pub key: &'static str,
    pub values: Vec<(&'static str, String)>,
}
pub type R<T> = Result<T, Stop>;

impl Stop {
    pub fn new(key: &'static str) -> Stop {
        Stop { key, values: vec![] }
    }
    pub fn with(mut self, name: &'static str, value: impl Display) -> Stop {
        self.values.push((name, value.to_string()));
        self
    }
    pub fn cancelled(&self) -> bool {
        self.key == "cancelled"
    }
}

/// A failure with no text of its own: shown as it is.
pub fn other(why: impl Display) -> Stop {
    Stop::new("e_other").with("why", why)
}

pub fn fail<T>(why: impl Display) -> R<T> {
    Err(other(why))
}

impl From<std::io::Error> for Stop {
    fn from(e: std::io::Error) -> Stop {
        other(e)
    }
}

/// An io error that names its file.
pub trait At<T> {
    fn at(self, path: &std::path::Path) -> R<T>;
}
impl<T> At<T> for std::io::Result<T> {
    fn at(self, path: &std::path::Path) -> R<T> {
        self.map_err(|e| other(format!("{e} ({})", path.display())))
    }
}

/// The user pressed Stop.
pub static CANCEL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// (done, total) while a step runs; its Err is the user's Stop button.
pub type Progress<'a> = &'a (dyn Fn(u64, u64) -> R<()> + Sync);
