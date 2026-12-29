use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::SyncSender;

use serde_json::Value;

use crate::calls::Call;
use crate::pc::Show;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Spent {
    pub input: u64,
    pub cached: u64,
    pub output: u64,
    pub requests: u64,
    pub seconds: f64,
}

#[derive(Clone)]
pub enum Tell {
    Pc(Show),
    Spent(Spent),
    Account(String, bool),
    Usage(Value),
    CallMode(bool),
    MindMode(bool),
    Call(Option<Arc<Call>>),
    Mind(String, String),
    Board,
    GetBrief,
    Brief(PathBuf, String, String),
    Notes { said: String, path: Option<PathBuf>, about: &'static str },
    ReadNotes(&'static str),
    History,
    Clear,
    Settings,
    GetUpdate,
    Update(String),
    Theme(String),
    Set(&'static str, serde_json::Value),
    Aloud(String),
    Snooze(f64),
    Notice(String),
    News(String),
    Alarm(String),
    Kept,
    Past,
    Fetching(f64),
    Starting(String),
    Ready,
    SignIn,
    Summon,
    Quit,
    Aside(SyncSender<()>),
    Test(bool, String),
    Ear(bool),
    Hearing(bool, String),
    Talking(bool),
    Level(f32),
    Them(f32),
    Heard(String),
    Written(String),
    Say(String),
    Resume,
    Ask { question: String, options: Vec<String>, detail: String },
}

pub type Teller = Arc<dyn Fn(Tell) + Send + Sync>;
