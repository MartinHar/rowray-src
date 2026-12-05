//! The native Open and Save dialogs, without blocking rendering: a dialog is created on the
//! UI thread (macOS needs that) and awaited on a worker, which sends the chosen paths back.

use std::future::Future;
use std::path::{Path, PathBuf};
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
        let rx = await_on_worker(ctx, async move {
            let files = future.await.unwrap_or_default();
            files.into_iter().map(|f| f.path().to_path_buf()).collect()
        })?;
        Some(OpenDialog { rx })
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

/// A Save dialog that is open.
pub struct SaveDialog {
    rx: Receiver<Option<PathBuf>>,
}

impl SaveDialog {
    /// Shows the dialog, starting in `folder` with `name` filled in, offering files of
    /// `filter` (a name and its extensions). `None` if the worker thread couldn't start.
    pub fn show(
        ctx: &egui::Context,
        title: &str,
        folder: Option<&Path>,
        name: &str,
        filter: (&str, &[&str]),
    ) -> Option<Self> {
        let mut dialog = rfd::AsyncFileDialog::new()
            .set_title(title)
            .set_file_name(name)
            .add_filter(filter.0, filter.1);
        if let Some(folder) = folder {
            dialog = dialog.set_directory(folder);
        }
        let future = dialog.save_file();
        let rx = await_on_worker(
            ctx,
            async move { future.await.map(|f| f.path().to_path_buf()) },
        )?;
        Some(SaveDialog { rx })
    }

    /// `Some(Some(path))` once a path was chosen, `Some(None)` if cancelled; `None` while
    /// the dialog is open.
    pub fn poll(&self) -> Option<Option<PathBuf>> {
        match self.rx.try_recv() {
            Ok(path) => Some(path),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(None),
        }
    }
}

/// Awaits `future` on a worker thread and sends its output back.
fn await_on_worker<T: Send + 'static>(
    ctx: &egui::Context,
    future: impl Future<Output = T> + Send + 'static,
) -> Option<Receiver<T>> {
    let (tx, rx) = mpsc::channel();
    let ctx = ctx.clone();
    let spawned = std::thread::Builder::new()
        .name("file-dialog".to_owned())
        .spawn(move || {
            let _ = tx.send(block_on(future));
            ctx.request_repaint();
        });
    match spawned {
        Ok(_) => Some(rx),
        Err(e) => {
            tracing::warn!("can't start the file dialog thread: {e}");
            None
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
