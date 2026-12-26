//! One thread runs every job, one at a time. The UI never touches USB: it queues `Job`s and reads `Ev`s.
//! See ARCHITECTURE.md for the layers.

pub use crate::driver::{backups_dir, themes_dir};
pub use crate::events::{Ev, Job, Kind, CANCEL};

use crate::driver::BarryCli;
use crate::events::Sink;
use crate::jobs::{run_job, Dirs};
use eframe::egui::Context;
use std::sync::atomic::Ordering;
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
            CANCEL.store(false, Ordering::Relaxed);
            run_job(&phone, &*sink, &dirs, job);
            sink.send(Ev::Done);
        }
    });
}
