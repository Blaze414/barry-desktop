//! The phone as the rest of the app sees it. `Driver` says WHAT can be done; `BarryCli` says HOW, by running
//! the Barry command-line tools. A native Rust USB driver would be a second implementation of this trait and
//! nothing above it would change. None is written: the CLI tools are the ones verified on the real 9780, and
//! RIM's protocol cannot be exercised safely without a phone.

use crate::events::Sink;
use crate::parse::{self, Device, Handheld};
use crate::runner::{Out, Runner, Show};
use std::path::{Path, PathBuf};
use std::process::Command;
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
    /// What is missing or broken on this Mac, in words a user can act on. Empty when everything needed is there.
    fn preflight(&self) -> Vec<String>;
}

fn home() -> PathBuf {
    PathBuf::from(std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")).unwrap_or_default())
}

/// Where the Barry tools are: inside the app (`Barry.app/Contents/Resources/barry`) when it was built with them,
/// otherwise a Barry build in `~/barry`.
pub fn tools_dir() -> PathBuf {
    let bundled = std::env::current_exe().ok()
        .and_then(|exe| exe.parent()?.parent().map(|contents| contents.join("Resources/barry")))
        .filter(|p| p.join("bin/bidentify").exists());
    bundled.unwrap_or_else(|| home().join("barry"))
}

/// Where backups and theme backups go: `~/barry` if it already holds backups (the developer setup), else `~/Documents/Barry`.
pub fn data_dir() -> PathBuf {
    let legacy = home().join("barry");
    if legacy.join("backups").is_dir() { legacy } else { home().join("Documents/Barry") }
}
pub fn backups_dir() -> PathBuf { data_dir().join("backups") }
pub fn themes_dir() -> PathBuf { data_dir().join("themes") }

/// A Python 3 for bbtheme (stdlib only). `/usr/bin/python3` on a Mac without the Command Line Tools is a stub that
/// opens an install dialog, so it only counts when `xcode-select -p` succeeds.
fn find_python() -> Option<PathBuf> {
    if !cfg!(target_os = "macos") { return Some("python3".into()); }
    ["/opt/homebrew/bin/python3", "/usr/local/bin/python3"].iter().map(PathBuf::from).find(|p| p.exists()).or_else(|| {
        let tools = Command::new("/usr/bin/xcode-select").arg("-p").output().is_ok_and(|o| o.status.success());
        (tools && Path::new("/usr/bin/python3").exists()).then(|| "/usr/bin/python3".into())
    })
}

/// The Barry command-line tools built in `~/barry`. Absolute paths and an explicit cwd everywhere: a Finder-launched
/// app has a minimal environment.
pub struct BarryCli { run: Runner, root: PathBuf, python: PathBuf }

impl BarryCli {
    pub fn new(sink: Arc<dyn Sink>) -> Self {
        let env = vec![("BARRY_THEMES_DIR".to_string(), themes_dir().to_string_lossy().into_owned())];
        Self { run: Runner::new(sink).with_env(env), root: tools_dir(), python: find_python().unwrap_or_default() }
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
        self.jl(&["deviceinfo"], &self.root, 30).filter(Out::ok).map(|o| format!("{}{}", o.stdout, o.stderr))
    }
    fn modules(&self) -> Option<Vec<(String, String)>> {
        self.jl(&["dir"], &self.root, 60).filter(Out::ok).map(|o| parse::module_versions(&o.stdout))
    }
    fn install(&self, paths: &[PathBuf]) -> bool {
        let p: Vec<String> = paths.iter().map(|p| p.to_string_lossy().into_owned()).collect();
        let mut a = vec!["install"];
        a.extend(p.iter().map(String::as_str));
        self.bbtheme(&a, 600).is_some_and(|o| o.ok())
    }
    fn save_module(&self, module: &str, dest: &Path) -> bool {
        let scratch = dest.join(format!(".saving-{}", std::process::id()));
        if std::fs::create_dir_all(&scratch).is_err() { return false; }
        let mut ok = self.jl(&["save", module], &scratch, 300).is_some_and(|o| o.ok());
        if ok {
            for e in std::fs::read_dir(&scratch).into_iter().flatten().flatten() {
                ok &= std::fs::rename(e.path(), dest.join(e.file_name())).is_ok();
            }
        }
        let _ = std::fs::remove_dir_all(&scratch);
        ok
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
    fn preflight(&self) -> Vec<String> {
        let mut problems = vec![];
        let missing: Vec<&str> = [("bin", "bidentify"), ("bin", "bjavaloader"), ("bin", "btool"), ("bin", "bio"), ("sbin", "breset")]
            .iter().filter(|(d, n)| !self.root.join(d).join(n).exists()).map(|(_, n)| *n).collect();
        if !missing.is_empty() {
            problems.push(format!("The Barry tools ({}) were not found in {}. Download the latest Barry.app from the project's Releases page.",
                                  missing.join(", "), self.root.display()));
        }
        if self.python.as_os_str().is_empty() || !self.root.join("bbtheme/bbtheme.py").exists() {
            problems.push("Installing apps and backing up themes needs Python 3. Open Terminal, run xcode-select --install, then reopen Barry.".into());
        }
        problems
    }
    fn reset_usb(&self) -> bool {
        self.run.run(&self.root.join("sbin/breset"), &[], &self.root, 60, Show::Full).is_some_and(|o| o.ok())
    }
}
