//! The phone as the rest of the app sees it. `Driver` says WHAT can be done; `BarryCli` says HOW, by running
//! the Barry command-line tools. A native Rust USB driver would be a second implementation of this trait and
//! nothing above it would change. None is written: the CLI tools are the ones verified on the real 9780, and
//! RIM's protocol cannot be exercised safely without a phone.

use crate::events::Sink;
use crate::parse::{self, Device, Handheld};
use crate::runner::{Out, Runner, Show};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Every method is one self-contained phone (or host) operation. `false`/`None` means it failed or found nothing;
/// the reason is already in the log. Calls are made one at a time, on the worker thread.
pub trait Driver {
    /// Host clock, formatted with strftime codes. Used only to name files.
    fn stamp(&self, fmt: &str) -> String;
    /// The phone's PIN and USB name, or None when no phone is attached.
    fn identify(&self) -> Option<Device>;
    /// `identify` without logging, for the background check that notices a plug or unplug.
    fn probe(&self) -> Option<Device>;
    /// Wait for the USB link to settle after a reset.
    fn settle(&self, secs: u64);
    /// Model number and OS version from the handheld agent record.
    /// Must run before `device_info`/`modules`: on the real phone `btool` fails if it follows a `bjavaloader` call.
    fn handheld(&self) -> Option<Handheld>;
    fn device_info(&self) -> Option<String>;
    fn modules(&self) -> Option<Vec<(String, String)>>;
    fn install(&self, paths: &[PathBuf]) -> bool;
    /// Writes `<module>.cod` files into `dest`.
    fn save_module(&self, module: &str, dest: &Path) -> bool;
    fn theme_current(&self) -> Option<String>;
    fn theme_backup(&self, module: Option<&str>) -> bool;
    fn theme_restore(&self, dir: &Path) -> bool;
    /// Writes a BMP of the phone's screen to `dest`.
    fn screenshot(&self, dest: &Path) -> bool;
    /// Writes a full-device tar.gz to `dest`.
    fn backup_to(&self, dest: &Path) -> bool;
    fn verify_archive(&self, path: &Path) -> bool;
    fn reset_usb(&self) -> bool;
}

pub fn barry_dir() -> PathBuf {
    let home = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")).unwrap_or_default();
    PathBuf::from(home).join("barry")
}
pub fn backups_dir() -> PathBuf { barry_dir().join("backups") }

/// The Barry command-line tools built in `~/barry`. Absolute paths and an explicit cwd everywhere: a Finder-launched
/// app has a minimal environment.
pub struct BarryCli { run: Runner, root: PathBuf, python: PathBuf }

impl BarryCli {
    pub fn new(sink: Arc<dyn Sink>) -> Self {
        let python = if cfg!(target_os = "macos") { "/opt/homebrew/bin/python3" } else { "python3" };
        Self { run: Runner::new(sink), root: barry_dir(), python: python.into() }
    }

    fn tool(&self, name: &str, args: &[&str], cwd: &Path, secs: u64, show: Show) -> Option<Out> {
        let a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        self.run.run(&self.root.join("bin").join(name), &a, cwd, secs, show)
    }
    fn jl(&self, args: &[&str], cwd: &Path, secs: u64) -> Option<Out> { self.tool("bjavaloader", args, cwd, secs, Show::Full) }
    fn bbtheme(&self, args: &[&str], secs: u64) -> Option<Out> {
        let mut a = vec![self.root.join("bbtheme/bbtheme.py").to_string_lossy().into_owned()];
        a.extend(args.iter().map(|s| s.to_string()));
        self.run.run(&self.python, &a, &self.root, secs, Show::Full)
    }
}

impl Driver for BarryCli {
    fn stamp(&self, fmt: &str) -> String {
        self.run.run(Path::new("/bin/date"), &[format!("+{fmt}")], Path::new("/"), 5, Show::Full)
            .map(|o| o.stdout.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "backup".into())
    }
    fn identify(&self) -> Option<Device> {
        self.tool("bidentify", &[], &self.root, 20, Show::Full).and_then(|o| parse::parse_identify(&o.stdout, o.code))
    }
    fn probe(&self) -> Option<Device> {
        self.tool("bidentify", &[], &self.root, 20, Show::Silent).and_then(|o| parse::parse_identify(&o.stdout, o.code))
    }
    fn settle(&self, secs: u64) { std::thread::sleep(std::time::Duration::from_secs(secs)); }
    fn handheld(&self) -> Option<Handheld> {
        // quiet: this record also holds the MEID/ESN
        self.tool("btool", &["-d", "Handheld Agent"], &self.root, 60, Show::NoOutput)
            .filter(Out::ok)
            .and_then(|o| parse::parse_handheld(&o.stdout))
    }
    fn device_info(&self) -> Option<String> {
        self.jl(&["deviceinfo"], &self.root, 30).map(|o| format!("{}{}", o.stdout, o.stderr))
    }
    fn modules(&self) -> Option<Vec<(String, String)>> {
        self.jl(&["dir"], &self.root, 60).map(|o| parse::module_versions(&o.stdout))
    }
    fn install(&self, paths: &[PathBuf]) -> bool {
        let p: Vec<String> = paths.iter().map(|p| p.to_string_lossy().into_owned()).collect();
        let mut a = vec!["install"];
        a.extend(p.iter().map(String::as_str));
        self.bbtheme(&a, 600).is_some_and(|o| o.ok())
    }
    fn save_module(&self, module: &str, dest: &Path) -> bool {
        self.jl(&["save", module], dest, 300).is_some_and(|o| o.ok())
    }
    fn theme_current(&self) -> Option<String> {
        self.bbtheme(&["current"], 60).filter(Out::ok).map(|o| o.stdout.trim().to_string())
    }
    fn theme_backup(&self, module: Option<&str>) -> bool {
        let mut a = vec!["backup"];
        a.extend(module);
        self.bbtheme(&a, 300).is_some_and(|o| o.ok())
    }
    fn theme_restore(&self, dir: &Path) -> bool {
        self.bbtheme(&["restore", &dir.to_string_lossy()], 600).is_some_and(|o| o.ok())
    }
    fn screenshot(&self, dest: &Path) -> bool {
        self.jl(&["screenshot", &dest.to_string_lossy()], &self.root, 60).is_some_and(|o| o.ok())
    }
    fn backup_to(&self, dest: &Path) -> bool {
        self.tool("bio", &["-i", "device", "-A", "-o", "tar", "-f", &dest.to_string_lossy()], &self.root, 1800, Show::Full)
            .is_some_and(|o| o.ok())
    }
    fn verify_archive(&self, path: &Path) -> bool {
        let a = vec!["-t".to_string(), path.to_string_lossy().into_owned()];
        self.run.run(Path::new("/usr/bin/gzip"), &a, &self.root, 120, Show::Full).is_some_and(|o| o.ok())
    }
    fn reset_usb(&self) -> bool {
        self.run.run(&self.root.join("sbin/breset"), &[], &self.root, 60, Show::Full).is_some_and(|o| o.ok())
    }
}
