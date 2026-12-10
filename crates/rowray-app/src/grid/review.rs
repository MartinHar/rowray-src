//! Review changes (step 22): the list of a file's unsaved changes, made on a worker from
//! a copy of the edit layer and made again after each change while the window is open.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use eframe::egui;
use rowray_core::edit::{ReviewItem, Rows, review};
use rowray_core::{CancelToken, CsvSource, Error, RowIndex};

use super::edit::EditSnap;

/// The Review changes window of one file.
#[derive(Debug, Default)]
pub struct ReviewState {
    /// The window is shown.
    pub open: bool,
    /// The list, and the edit version it was made for.
    list: Option<(u64, Arc<Vec<ReviewItem>>)>,
    job: Option<Job>,
    /// Why the list couldn't be made.
    pub failed: Option<String>,
}

#[derive(Debug)]
struct Job {
    version: u64,
    cancel: CancelToken,
    rx: Receiver<Result<Vec<ReviewItem>, Error>>,
}

impl Drop for ReviewState {
    fn drop(&mut self) {
        self.stop();
    }
}

impl ReviewState {
    /// The list, if made (possibly for an older version while a new one is made).
    pub fn items(&self) -> Option<&Arc<Vec<ReviewItem>>> {
        self.list.as_ref().map(|(_, l)| l)
    }

    /// A list is being made.
    pub fn listing(&self) -> bool {
        self.job.is_some()
    }

    /// Stops the job (window closed, file closed).
    pub fn stop(&mut self) {
        if let Some(j) = self.job.take() {
            j.cancel.cancel();
        }
    }

    /// While open: starts a list for `snap` if the one shown is older, and takes a
    /// finished one.
    pub fn sync(
        &mut self,
        ctx: &egui::Context,
        source: &Arc<CsvSource>,
        index: &Arc<RowIndex>,
        snap: &EditSnap,
    ) {
        if !self.open {
            self.stop();
            return;
        }
        if let Some(j) = &self.job {
            match j.rx.try_recv() {
                Ok(Ok(items)) => {
                    self.list = Some((j.version, Arc::new(items)));
                    self.job = None;
                }
                Ok(Err(e)) => {
                    if !matches!(e, Error::Cancelled) {
                        self.failed = Some(e.to_string());
                    }
                    self.job = None;
                }
                Err(TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(50));
                }
                Err(TryRecvError::Disconnected) => self.job = None,
            }
        }
        let current = self.list.as_ref().is_some_and(|(v, _)| *v == snap.version);
        let running = self.job.as_ref().is_some_and(|j| j.version == snap.version);
        if current || running || self.failed.is_some() {
            return;
        }
        self.stop();
        let (tx, rx) = channel();
        let cancel = CancelToken::new();
        let (source, index, edits) = (
            Arc::clone(source),
            Arc::clone(index),
            Arc::clone(&snap.edits),
        );
        let (c, ctx2) = (cancel.clone(), ctx.clone());
        let spawned = std::thread::Builder::new()
            .name("rowray-review".into())
            .spawn(move || {
                let rows = Rows::of(&source, &index).with_edits(&edits);
                // The receiver may be gone (window closed); nothing to do then.
                let _ = tx.send(review(&rows, &c));
                ctx2.request_repaint();
            });
        match spawned {
            Ok(_) => {
                self.job = Some(Job {
                    version: snap.version,
                    cancel,
                    rx,
                });
            }
            Err(e) => self.failed = Some(format!("Couldn't list the changes: {e}")),
        }
    }

    /// Closes the window and forgets the list.
    pub fn close(&mut self) {
        self.open = false;
        self.stop();
        self.list = None;
        self.failed = None;
    }
}
