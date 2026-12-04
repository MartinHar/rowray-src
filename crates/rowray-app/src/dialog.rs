//! The native Open dialog, without blocking rendering: the dialog is created on the UI
//! thread (macOS needs that) and awaited on a worker, which sends the chosen paths back.

use std::future::Future;
use std::path::PathBuf;
use std::pin::pin;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::task::{Context, Poll, Wake, Waker};
use std::thread::Thread;

use eframe::egui;

/// A file dialog that is open.
pub struct OpenDialog {
    rx: Receiver<Vec<PathBuf>>,
}

impl OpenDialog {
    /// Shows the dialog. `None` if the worker thread couldn't start.
    pub fn show(ctx: &egui::Context) -> Option<Self> {
        let future = rfd::AsyncFileDialog::new()
            .set_title("Open CSV file")
            .add_filter("CSV and text", &["csv", "tsv", "txt", "tab", "psv"])
            .add_filter("All files", &["*"])
            .pick_files();
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        let spawned = std::thread::Builder::new()
            .name("file-dialog".to_owned())
            .spawn(move || {
                let files = block_on(future).unwrap_or_default();
                let _ = tx.send(files.into_iter().map(|f| f.path().to_path_buf()).collect());
                ctx.request_repaint();
            });
        match spawned {
            Ok(_) => Some(OpenDialog { rx }),
            Err(e) => {
                tracing::warn!("can't start the file dialog thread: {e}");
                None
            }
        }
    }

    /// The chosen paths once the dialog closed (empty if cancelled); `None` while open.
    pub fn poll(&self) -> Option<Vec<PathBuf>> {
        match self.rx.try_recv() {
            Ok(paths) => Some(paths),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Vec::new()),
        }
    }
}

struct ThreadWaker(Thread);

impl Wake for ThreadWaker {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

/// Runs `future` to completion on this thread, parking between polls.
fn block_on<F: Future>(future: F) -> F::Output {
    let waker = Waker::from(Arc::new(ThreadWaker(std::thread::current())));
    let mut cx = Context::from_waker(&waker);
    let mut future = pin!(future);
    loop {
        if let Poll::Ready(out) = future.as_mut().poll(&mut cx) {
            return out;
        }
        std::thread::park();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_on_waits_for_a_waker_from_another_thread() {
        let (tx, rx) = mpsc::channel::<Waker>();
        let mut sent = false;
        let ready = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = Arc::clone(&ready);
        std::thread::spawn(move || {
            let waker = rx.recv().unwrap();
            flag.store(true, std::sync::atomic::Ordering::SeqCst);
            waker.wake();
        });
        let out = block_on(std::future::poll_fn(|cx| {
            if ready.load(std::sync::atomic::Ordering::SeqCst) {
                Poll::Ready(7)
            } else {
                if !sent {
                    tx.send(cx.waker().clone()).unwrap();
                    sent = true;
                }
                Poll::Pending
            }
        }));
        assert_eq!(out, 7);
    }
}
