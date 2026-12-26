//! Runs one external command and reports it. This is the only place a process is spawned.
//! Streams stdout/stderr line by line to the log while keeping a copy for the parsers, enforces a timeout,
//! and on timeout or cancel kills the whole process group (bbtheme.py's bjavaloader/btool children included).

use crate::events::{cancelled, note, Ev, Kind, Sink};
use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

/// Process group of the command running now (0 = none), so quitting the app can take it down too.
static ACTIVE_PGID: AtomicI32 = AtomicI32::new(0);

pub struct Out { pub code: Option<i32>, pub stdout: String, pub stderr: String }

impl Out {
    pub fn ok(&self) -> bool { self.code == Some(0) }
}

/// How much of a command reaches the log.
#[derive(Clone, Copy, PartialEq)]
pub enum Show {
    Full,
    /// Command line only: the output holds device identifiers (MEID/ESN).
    NoOutput,
    /// Nothing: background polling must not fill the log.
    Silent,
}

pub struct Runner { sink: Arc<dyn Sink>, env: Vec<(String, String)> }

impl Runner {
    pub fn new(sink: Arc<dyn Sink>) -> Self {
        register_exit_guard();
        Self { sink, env: vec![] }
    }
    /// Extra environment for every command (a Finder-launched app starts with almost none).
    pub fn with_env(mut self, env: Vec<(String, String)>) -> Self { self.env = env; self }

    /// None when cancelled before start or the program could not start.
    pub fn run(&self, prog: &Path, args: &[String], cwd: &Path, secs: u64, show: Show) -> Option<Out> {
        if cancelled() { return None; }
        if show != Show::Silent { note(&*self.sink, Kind::Cmd, format!("$ {} {}", prog.display(), args.join(" "))); }
        let mut cmd = Command::new(prog);
        cmd.args(args).envs(self.env.iter().map(|(k, v)| (k, v))).current_dir(cwd).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut cmd, 0); // own group, so one kill reaches every child
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                note(&*self.sink, Kind::Err, format!("could not start {}: {e}", prog.display()));
                return None;
            }
        };
        if show == Show::NoOutput { note(&*self.sink, Kind::Note, "output not shown here: it contains device identifiers"); }
        let quiet = show != Show::Full;
        ACTIVE_PGID.store(child.id() as i32, Ordering::SeqCst);
        let h1 = self.pipe(child.stdout.take().unwrap(), Kind::Out, quiet);
        let h2 = self.pipe(child.stderr.take().unwrap(), Kind::Err, quiet);
        let deadline = Instant::now() + Duration::from_secs(secs);
        let code = loop {
            match child.try_wait() {
                Ok(Some(st)) => break st.code(),
                Ok(None) if cancelled() => {
                    kill_tree(&mut child);
                    note(&*self.sink, Kind::Note, "cancelled");
                    break None;
                }
                Ok(None) if Instant::now() > deadline => {
                    kill_tree(&mut child);
                    note(&*self.sink, Kind::Err, format!("timed out after {secs}s, stopped it. Try Reset USB."));
                    break None;
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(100)),
                Err(_) => break None,
            }
        };
        ACTIVE_PGID.store(0, Ordering::SeqCst);
        // bounded: a descendant that outlives the tool and keeps the pipe open must not hang the worker
        let stdout = h1.recv_timeout(Duration::from_secs(5)).unwrap_or_default();
        let stderr = h2.recv_timeout(Duration::from_secs(5)).unwrap_or_default();
        if let Some(c) = code.filter(|c| *c != 0) { note(&*self.sink, Kind::Note, format!("exit code {c}")); }
        Some(Out { code, stdout, stderr })
    }

    /// Reads one pipe on its own thread and sends the text back when it closes. Lines are cut at 64 KiB and the kept copy
    /// stops at 16 MiB (the rest is still read, so the tool never blocks), so a runaway tool cannot exhaust memory.
    fn pipe(&self, r: impl Read + Send + 'static, kind: Kind, quiet: bool) -> mpsc::Receiver<String> {
        const LINE: u64 = 64 << 10;
        const KEEP: usize = 16 << 20;
        let (done, rx) = mpsc::channel();
        let sink = self.sink.clone();
        std::thread::spawn(move || {
            let (mut all, mut buf, mut rd) = (String::new(), Vec::new(), BufReader::new(r));
            loop {
                buf.clear();
                if !matches!(Read::take(&mut rd, LINE).read_until(b'\n', &mut buf), Ok(n) if n > 0) { break; }
                let line = String::from_utf8_lossy(&buf).trim_end_matches(['\n', '\r']).to_string();
                if all.len() < KEEP { all.push_str(&line); all.push('\n'); }
                if !quiet { sink.send(Ev::Log(kind, line)); }
            }
            let _ = done.send(all);
        });
        rx
    }
}

/// Quitting the app (Cmd+Q and Dock Quit end in `exit()`, which the window's close guard never sees) must not leave a tool
/// holding the phone's USB interface, so the running command's group is killed at exit.
#[cfg(unix)]
fn register_exit_guard() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    unsafe extern "C" {
        fn atexit(cb: extern "C" fn()) -> i32;
        fn kill(pid: i32, sig: i32) -> i32;
    }
    extern "C" fn on_exit() {
        let pg = ACTIVE_PGID.load(Ordering::SeqCst);
        if pg > 0 { unsafe { kill(-pg, 9); } }
    }
    ONCE.call_once(|| { unsafe { atexit(on_exit); } });
}
#[cfg(not(unix))]
fn register_exit_guard() {}

#[cfg(unix)]
fn kill_tree(child: &mut Child) {
    let _ = Command::new("/bin/kill").args(["-KILL", "--", &format!("-{}", child.id())]).status();
    let _ = child.kill();
    let _ = child.wait();
}
// shortcut: on Windows only the direct child is killed, not its children; use a Job Object if that ever matters.
#[cfg(not(unix))]
fn kill_tree(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::events::{CANCEL, TEST_LOCK as SERIAL};
    use std::sync::atomic::Ordering;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Rec(Mutex<Vec<(Kind, String)>>);
    impl Sink for Rec {
        fn send(&self, e: Ev) { if let Ev::Log(k, t) = e { self.0.lock().unwrap().push((k, t)); } }
    }

    fn run(prog: &str, args: &[&str], secs: u64, show: Show) -> (Option<Out>, Vec<(Kind, String)>) {
        CANCEL.store(false, Ordering::Relaxed);
        let rec = Arc::new(Rec::default());
        let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        let out = Runner::new(rec.clone()).run(Path::new(prog), &args, Path::new("/"), secs, show);
        let log = rec.0.lock().unwrap().clone();
        (out, log)
    }

    #[test]
    fn streams_output_and_keeps_a_copy() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let (out, log) = run("/bin/sh", &["-c", "echo one; echo two >&2; exit 3"], 10, Show::Full);
        let out = out.unwrap();
        assert_eq!((out.code, out.stdout.as_str(), out.stderr.as_str()), (Some(3), "one\n", "two\n"));
        assert!(log.contains(&(Kind::Out, "one".into())) && log.contains(&(Kind::Err, "two".into())));
        assert!(log.contains(&(Kind::Note, "exit code 3".into())));
    }

    #[test]
    fn quiet_hides_output_but_not_the_command() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let (out, log) = run("/bin/echo", &["secret-meid"], 10, Show::NoOutput);
        assert_eq!(out.unwrap().stdout, "secret-meid\n");
        assert!(log.iter().all(|(_, t)| !t.contains("secret-meid") || t.starts_with("$ ")));
    }

    #[test]
    fn timeout_kills_the_whole_group() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        // the shell's own child (sleep) must die too, or the pipes never close and this test hangs
        let t = Instant::now();
        let (out, log) = run("/bin/sh", &["-c", "sleep 30; echo late"], 1, Show::Full);
        assert!(t.elapsed() < Duration::from_secs(10));
        assert_eq!(out.unwrap().code, None);
        assert!(log.iter().any(|(k, t)| *k == Kind::Err && t.starts_with("timed out")));
    }

    #[test]
    fn a_missing_program_is_reported_not_panicked() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let (out, log) = run("/nonexistent/tool", &[], 5, Show::Full);
        assert!(out.is_none());
        assert!(log.iter().any(|(k, _)| *k == Kind::Err));
    }
}
