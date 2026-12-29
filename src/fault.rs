use std::fmt;
use std::io;

#[derive(Debug)]
pub enum Fault {
    Stopped,
    StillOpen(String),
    Refused(String),
    Blocked(String),
    Wrong(String),
    Disk(io::Error),
}

pub type Res<T> = Result<T, Fault>;

impl Fault {
    pub fn is_stop(&self) -> bool {
        matches!(self, Fault::Stopped)
    }
}

impl fmt::Display for Fault {
    fn fmt(&self, out: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Fault::Stopped => write!(out, "Stopped"),
            Fault::StillOpen(why) | Fault::Refused(why) | Fault::Blocked(why) | Fault::Wrong(why) => write!(out, "{why}"),
            Fault::Disk(error) => write!(out, "{error}"),
        }
    }
}

impl std::error::Error for Fault {}

impl From<String> for Fault {
    fn from(why: String) -> Self {
        Fault::Wrong(why)
    }
}

impl From<&str> for Fault {
    fn from(why: &str) -> Self {
        Fault::Wrong(why.into())
    }
}

impl From<io::Error> for Fault {
    fn from(error: io::Error) -> Self {
        Fault::Disk(error)
    }
}

pub fn wrong<T>(why: impl Into<String>) -> Res<T> {
    Err(Fault::Wrong(why.into()))
}

pub fn refused<T>(why: impl Into<String>) -> Res<T> {
    Err(Fault::Refused(why.into()))
}
