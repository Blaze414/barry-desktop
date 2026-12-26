//! One thread runs every job, one at a time. The UI never touches USB: it queues `Job`s and reads `Ev`s.
//! See ARCHITECTURE.md for the layers.

pub use crate::driver::{backups_dir, themes_dir};
pub use crate::events::{Ev, Job, Kind, CANCEL};

use crate::driver::BarryCli;
use crate::events::Sink;
use crate::jobs::{run_job, Dirs};
use eframe::egui::Context;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;

struct UiSink { tx: Sender<Ev>, ctx: Context }

impl Sink for UiSink {
    fn send(&self, e: Ev) {
        let _ = self.tx.send(e);
        self.ctx.request_repaint();
    }
}

pub fn spawn(rx: Receiver<Job>, tx: Sender<Ev>, ctx: Context) {
    std::thread::spawn(move || {
        let sink = Arc::new(UiSink { tx, ctx });
        let phone = BarryCli::new(sink.clone());
        let dirs = Dirs { backups: backups_dir(), tmp: std::env::temp_dir() };
        while let Ok(job) = rx.recv() {
            // CANCEL is cleared by the UI when it starts a job, never here: a Cancel that lands while a job is still
            // queued must stop that job, not be wiped as it begins.
            let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run_job(&phone, &*sink, &dirs, job)));
            if ran.is_err() { sink.send(Ev::Log(Kind::Err, "internal error: the job stopped unexpectedly".into())); }
            sink.send(Ev::Done); // always: the UI waits for it
        }
    });
}
