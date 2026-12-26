//! What each `Job` means, in terms of `Driver` calls. All the policy lives here and is testable without a phone:
//! the order of calls on Refresh, "a backup only counts after it verifies", what to do on cancel.

use crate::driver::Driver;
use crate::events::{cancelled, note, Ev, Job, Kind, Sink};
use std::path::PathBuf;

/// Where files go. Injected so tests never touch the real backups folder.
pub struct Dirs { pub backups: PathBuf, pub tmp: PathBuf }

/// Module names come from the phone (untrusted) and become file and folder names and tool arguments.
pub fn safe_module_name(n: &str) -> bool {
    let mut c = n.chars();
    n.len() <= 128 && c.next().is_some_and(|f| f.is_alphanumeric() || f == '_' || f == '$')
        && c.all(|x| x.is_alphanumeric() || matches!(x, '_' | '$' | '.' | '-'))
}

pub fn run_job(d: &dyn Driver, sink: &dyn Sink, dirs: &Dirs, job: Job) {
    match job {
        Job::Refresh => {
            let dev = d.identify();
            if cancelled() { return; }
            sink.send(Ev::Setup(d.preflight()));
            let found = dev.is_some();
            sink.send(Ev::Identify(dev));
            if found {
                // The USB link sometimes answers `bidentify` and then refuses the next tool ("requested mode not
                // supported", or a timeout). Reading is harmless to repeat, so reset the USB side once and retry.
                // Writes (install, restore, backup) are never retried automatically.
                let (mut hh, mut info, mut mods);
                let mut attempt = 0;
                loop {
                    hh = d.handheld(); // first: see Driver::handheld
                    info = d.device_info();
                    mods = d.modules();
                    attempt += 1;
                    if (hh.is_some() && info.is_some() && mods.is_some()) || attempt == 2 || cancelled() { break; }
                    note(sink, Kind::Note, "the phone did not answer every question: resetting USB and trying once more");
                    d.reset_usb();
                    d.settle(4);
                }
                if cancelled() { return; } // a half-finished read must not blank what the screen already shows
                sink.send(Ev::Model(hh));
                sink.send(Ev::Info(info.unwrap_or_default()));
                sink.send(Ev::Modules(mods.unwrap_or_default()));
            } else {
                sink.send(Ev::Model(None));
                sink.send(Ev::Info(String::new()));
                sink.send(Ev::Modules(vec![]));
            }
        }
        Job::Install(paths) => { d.install(&paths); }
        Job::SaveModule { module, dest } => {
            if safe_module_name(&module) { d.save_module(&module, &dest); }
            else { note(sink, Kind::Err, format!("refusing a module name that is not a plain identifier: {module:?}")); }
        }
        Job::ThemeCurrent => {
            // Refresh ends with bjavaloader, after which btool can fail with "requested mode not supported":
            // one USB reset and a second try (read-only, so safe to repeat).
            let t = d.theme_current().or_else(|| {
                if cancelled() { return None; }
                note(sink, Kind::Note, "the phone did not answer: resetting USB and trying once more");
                d.reset_usb(); d.settle(4); d.theme_current()
            });
            if let Some(t) = t { sink.send(Ev::Theme(t)); }
        }
        Job::ThemeBackup(m) => match m.as_deref() {
            Some(n) if !safe_module_name(n) => note(sink, Kind::Err, format!("refusing a module name that is not a plain identifier: {n:?}")),
            n => {
                // a backup without a name asks btool for the active theme first, so it needs the same retry
                if n.is_none() && d.theme_current().is_none() && !cancelled() {
                    note(sink, Kind::Note, "the phone did not answer: resetting USB and trying once more");
                    d.reset_usb(); d.settle(4);
                }
                d.theme_backup(n);
            }
        },
        Job::ThemeRestore(dir) => { d.theme_restore(&dir); }
        Job::Screenshot => {
            let path = dirs.tmp.join(format!("barry-desktop-{}.bmp", d.stamp("%Y%m%d-%H%M%S")));
            if d.screenshot(&path) && path.exists() { sink.send(Ev::Shot(path)); }
        }
        Job::FullBackup(pin) => {
            let _ = std::fs::create_dir_all(&dirs.backups);
            #[cfg(unix)] // a backup is the whole phone: keep the folder private to this user
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&dirs.backups, std::fs::Permissions::from_mode(0o700));
            }
            if pin.is_empty() || !pin.chars().all(|c| c.is_ascii_hexdigit()) {
                return note(sink, Kind::Err, "refusing to name a backup after an unexpected PIN");
            }
            let stamp = d.stamp("%Y%m%d-%H%M%S");
            // never overwrite an earlier backup, even one made in the same second
            let mut n = 0;
            let (file, part) = loop {
                let tag = if n == 0 { String::new() } else { format!("-{n}") };
                let f = dirs.backups.join(format!("bb-{pin}-{stamp}{tag}.tar.gz"));
                if !f.exists() { break (f, dirs.backups.join(format!("bb-{pin}-{stamp}{tag}.tar.gz.partial"))); }
                n += 1;
            };
            // Written as .partial; it only becomes a listed backup after the archive verifies.
            if d.backup_to(&part) && d.verify_archive(&part) {
                match std::fs::rename(&part, &file) {
                    Ok(_) => note(sink, Kind::Note, format!("verified: {}", file.display())),
                    // the data is good: keep it rather than delete the only copy
                    Err(e) => note(sink, Kind::Err, format!("backup verified but could not be renamed ({e}); kept as {}", part.display())),
                }
            } else {
                let _ = std::fs::remove_file(&part);
                note(sink, Kind::Err, "backup failed or did not verify with gzip -t: no backup was kept");
            }
        }
        Job::ResetUsb => { d.reset_usb(); }
        Job::Probe => { let dev = d.probe(); if !cancelled() { sink.send(Ev::Probe(dev)); } }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::{CANCEL, TEST_LOCK as SERIAL};
    use crate::parse::{Device, Handheld};
    use std::cell::RefCell;
    use std::path::Path;
    use std::sync::atomic::Ordering;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Fake { present: bool, flaky: bool, backup_ok: bool, verify_ok: bool, calls: RefCell<Vec<&'static str>> }
    impl Fake {
        fn call(&self, n: &'static str) { self.calls.borrow_mut().push(n) }
    }
    impl Driver for Fake {
        fn stamp(&self, _: &str) -> String { "T".into() }
        fn identify(&self) -> Option<Device> {
            self.call("identify");
            self.probe()
        }
        fn probe(&self) -> Option<Device> {
            self.present.then(|| Device { pin: "0badf00d".into(), desc: "RIM BlackBerry Device".into() })
        }
        fn settle(&self, _: u64) { self.call("settle") }
        fn handheld(&self) -> Option<Handheld> {
            self.call("handheld");
            if self.flaky && self.calls.borrow().iter().filter(|c| **c == "handheld").count() == 1 { return None; }
            Some(Handheld { model: "9780".into(), os: "6.0.0.294".into(), platform: "6.5.0.54".into() })
        }
        fn device_info(&self) -> Option<String> { self.call("device_info"); Some("info".into()) }
        fn modules(&self) -> Option<Vec<(String, String)>> { self.call("modules"); Some(vec![("m".into(), "1".into())]) }
        fn install(&self, _: &[PathBuf]) -> bool { true }
        fn save_module(&self, _: &str, _: &Path) -> bool { true }
        fn theme_current(&self) -> Option<String> { None }
        fn theme_backup(&self, _: Option<&str>) -> bool { true }
        fn theme_restore(&self, _: &Path) -> bool { true }
        fn screenshot(&self, dest: &Path) -> bool { std::fs::write(dest, b"BM").is_ok() }
        fn backup_to(&self, dest: &Path) -> bool { self.backup_ok && std::fs::write(dest, b"x").is_ok() }
        fn verify_archive(&self, _: &Path) -> bool { self.verify_ok }
        fn preflight(&self) -> Vec<String> { vec![] }
        fn reset_usb(&self) -> bool { self.call("reset_usb"); true }
    }

    #[derive(Default)]
    struct Rec(Mutex<Vec<String>>);
    impl Sink for Rec {
        fn send(&self, e: Ev) {
            let s = match e {
                Ev::Log(k, t) => format!("log:{k:?}:{t}"),
                Ev::Identify(d) => format!("identify:{}", d.is_some()),
                Ev::Setup(p) => format!("setup:{}", p.len()),
                Ev::Probe(d) => format!("probe:{}", d.is_some()),
                Ev::Model(m) => format!("model:{}", m.map(|m| m.model).unwrap_or_default()),
                Ev::Info(i) => format!("info:{}", !i.is_empty()),
                Ev::Modules(m) => format!("modules:{}", m.len()),
                Ev::Theme(t) => format!("theme:{t}"),
                Ev::Shot(_) => "shot".into(),
                Ev::Done => "done".into(),
            };
            self.0.lock().unwrap().push(s);
        }
    }
    impl Rec { fn seen(&self) -> Vec<String> { self.0.lock().unwrap().clone() } }

    fn dirs(tag: &str) -> Dirs {
        let base = std::env::temp_dir().join(format!("barry-desktop-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        Dirs { backups: base.join("backups"), tmp: base }
    }

    #[test]
    fn refresh_asks_the_phone_in_the_safe_order() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        CANCEL.store(false, Ordering::Relaxed);
        let (f, s) = (Fake { present: true, ..Default::default() }, Rec::default());
        run_job(&f, &s, &dirs("order"), Job::Refresh);
        assert_eq!(*f.calls.borrow(), ["identify", "handheld", "device_info", "modules"]);
        assert_eq!(s.seen(), ["setup:0", "identify:true", "model:9780", "info:true", "modules:1"]);
    }

    #[test]
    fn refresh_resets_usb_once_and_retries_when_the_phone_goes_quiet() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        CANCEL.store(false, Ordering::Relaxed);
        let (f, s) = (Fake { present: true, flaky: true, ..Default::default() }, Rec::default());
        run_job(&f, &s, &dirs("flaky"), Job::Refresh);
        assert_eq!(*f.calls.borrow(), ["identify", "handheld", "device_info", "modules", "reset_usb", "settle",
                                       "handheld", "device_info", "modules"]);
        assert_eq!(s.seen().iter().filter(|l| l.starts_with("model:")).collect::<Vec<_>>(), ["model:9780"]);
    }

    #[test]
    fn probe_reports_without_asking_anything_else() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        CANCEL.store(false, Ordering::Relaxed);
        let (f, s) = (Fake { present: true, ..Default::default() }, Rec::default());
        run_job(&f, &s, &dirs("probe"), Job::Probe);
        assert_eq!(s.seen(), ["probe:true"]);
        assert!(f.calls.borrow().is_empty());
    }

    #[test]
    fn refresh_without_a_phone_clears_everything_and_asks_nothing_else() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        CANCEL.store(false, Ordering::Relaxed);
        let (f, s) = (Fake::default(), Rec::default());
        run_job(&f, &s, &dirs("none"), Job::Refresh);
        assert_eq!(*f.calls.borrow(), ["identify"]);
        assert_eq!(s.seen(), ["setup:0", "identify:false", "model:", "info:false", "modules:0"]);
    }

    #[test]
    fn cancelled_refresh_reports_nothing() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        CANCEL.store(true, Ordering::Relaxed);
        let (f, s) = (Fake { present: true, ..Default::default() }, Rec::default());
        run_job(&f, &s, &dirs("cancel"), Job::Refresh);
        CANCEL.store(false, Ordering::Relaxed);
        assert!(s.seen().is_empty());
    }

    #[test]
    fn backup_is_kept_only_when_it_verifies() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        CANCEL.store(false, Ordering::Relaxed);
        for (verify_ok, kept) in [(true, true), (false, false)] {
            let d = dirs(if kept { "keep" } else { "drop" });
            let (f, s) = (Fake { backup_ok: true, verify_ok, ..Default::default() }, Rec::default());
            run_job(&f, &s, &d, Job::FullBackup("0badf00d".into()));
            let names: Vec<_> = std::fs::read_dir(&d.backups).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
            assert_eq!(names, if kept { vec!["bb-0badf00d-T.tar.gz"] } else { vec![] }, "verify_ok={verify_ok}");
            assert_eq!(s.seen().iter().any(|l| l.starts_with("log:Err")), !kept);
        }
    }

    #[test]
    fn a_failed_backup_leaves_no_partial_file() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        CANCEL.store(false, Ordering::Relaxed);
        let d = dirs("fail");
        let (f, s) = (Fake { backup_ok: false, verify_ok: true, ..Default::default() }, Rec::default());
        run_job(&f, &s, &d, Job::FullBackup("0badf00d".into()));
        assert_eq!(std::fs::read_dir(&d.backups).unwrap().count(), 0);
    }

    #[test]
    fn screenshot_reports_the_file_it_made() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        CANCEL.store(false, Ordering::Relaxed);
        let (f, s) = (Fake::default(), Rec::default());
        run_job(&f, &s, &dirs("shot"), Job::Screenshot);
        assert_eq!(s.seen(), ["shot"]);
    }

    #[test]
    fn module_names_from_the_phone_cannot_escape_or_become_options() {
        for ok in ["com_plazmic_theme_Solaris", "net_rim_theme_BlackBerry6_480x360_b", "app.v2-beta", "$x"] { assert!(safe_module_name(ok), "{ok}"); }
        for bad in ["", "../x", "/etc/passwd", "-A", "a/b", ".hidden", "a b", "a\nb"] { assert!(!safe_module_name(bad), "{bad:?}"); }
    }
}
