//! A job on a worker thread with progress and Stop (as the other long operations).

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use eframe::egui;
use rowray_core::{CancelToken, Error, Progress};

/// How often the screen redraws while a job runs (progress).
const PROGRESS_REDRAW: Duration = Duration::from_millis(100);

/// A running job that gives a `T`.
pub struct Work<T> {
    cancel: CancelToken,
    progress: Arc<Progress>,
    rx: Receiver<Result<T, Error>>,
    started: Instant,
    ctx: egui::Context,
}

impl<T> Drop for Work<T> {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

impl<T: Send + 'static> Work<T> {
    /// Runs `job` on a new thread; the screen redraws when it ends.
    pub fn start(
        ctx: &egui::Context,
        name: &str,
        job: impl FnOnce(&CancelToken, &Progress) -> Result<T, Error> + Send + 'static,
    ) -> Self {
        let (tx, rx) = mpsc::channel();
        let cancel = CancelToken::new();
        let progress = Arc::new(Progress::default());
        let (c, p, wake) = (cancel.clone(), Arc::clone(&progress), ctx.clone());
        let spawned = std::thread::Builder::new()
            .name(name.to_owned())
            .spawn(move || {
                let _ = tx.send(job(&c, &p));
                wake.request_repaint();
            });
        if let Err(e) = spawned {
            tracing::warn!("can't start a worker thread: {e}");
        }
        Work {
            cancel,
            progress,
            rx,
            started: Instant::now(),
            ctx: ctx.clone(),
        }
    }
}

impl<T> Work<T> {
    /// The result once the job ended; `None` while it runs.
    pub fn poll(&self) -> Option<Result<T, Error>> {
        match self.rx.try_recv() {
            Ok(r) => Some(r),
            Err(TryRecvError::Empty) => {
                self.ctx.request_repaint_after(PROGRESS_REDRAW);
                None
            }
            Err(TryRecvError::Disconnected) => Some(Err(Error::Cancelled)),
        }
    }

    /// Done fraction.
    pub fn fraction(&self) -> f32 {
        self.progress.fraction()
    }

    /// Time since the start.
    pub fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }
}
