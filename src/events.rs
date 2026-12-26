//! The vocabulary between the UI and the worker: jobs go down, events come back up.
//! Nothing here touches USB or a process; it is plain data plus the `Sink` the worker reports through.

use crate::parse::{Device, Handheld};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

/// Set by the toolbar's Cancel button. The runner kills the running command; `run_job` skips the remaining steps.
pub static CANCEL: AtomicBool = AtomicBool::new(false);
/// Tests that touch CANCEL (it is process-wide) hold this for their whole run.
#[cfg(test)]
pub static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub fn cancelled() -> bool { CANCEL.load(Ordering::Relaxed) }

#[derive(Clone, Debug)]
pub enum Job {
    Refresh,
    Install(Vec<PathBuf>),
    SaveModule { module: String, dest: PathBuf },
    ThemeCurrent,
    ThemeBackup(Option<String>),
    ThemeRestore(PathBuf),
    Screenshot,
    FullBackup(String),
    ResetUsb,
    /// Quiet `identify`; the UI starts a full Refresh when the answer differs from what it shows.
    Probe,
}

impl Job {
    pub fn label(&self) -> &'static str {
        match self {
            Job::Refresh => "Checking for the phone",
            Job::Install(_) => "Installing",
            Job::SaveModule { .. } => "Saving module",
            Job::ThemeCurrent => "Reading active theme",
            Job::ThemeBackup(_) => "Backing up theme",
            Job::ThemeRestore(_) => "Restoring theme",
            Job::Screenshot => "Taking screenshot",
            Job::FullBackup(_) => "Backing up the phone",
            Job::ResetUsb => "Resetting USB",
            Job::Probe => "Checking for the phone",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind { Cmd, Out, Err, Note }

pub enum Ev {
    Log(Kind, String),
    Identify(Option<Device>),
    Probe(Option<Device>),
    /// Things that will stop features working, in plain words. Empty when all is well.
    Setup(Vec<String>),
    Model(Option<Handheld>),
    Info(String),
    Modules(Vec<(String, String)>),
    Theme(String),
    Shot(PathBuf),
    Done,
}

/// Where the worker reports. The app's sink queues the event and wakes the UI; tests collect them.
pub trait Sink: Send + Sync {
    fn send(&self, e: Ev);
}

pub fn note(s: &dyn Sink, k: Kind, text: impl Into<String>) { s.send(Ev::Log(k, text.into())) }
