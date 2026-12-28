//! The dialog that asks for a folder. The UI polls it at each frame and never waits for it.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::task::Context;
use std::task::Poll;
use std::task::Wake;
use std::task::Waker;

use eframe::egui;
use gitkree_core::paths::ProjectPath;
use gitkree_exit::OrNone as _;

pub(crate) struct FolderPicker {
    /// The open dialog. It gives no folder when the user cancels.
    dialog: Option<Pin<Box<dyn Future<Output = Option<ProjectPath>>>>>,
    waker: Waker,
}

impl FolderPicker {
    pub(crate) const fn is_open(&self) -> bool {
        return self.dialog.is_some();
    }

    pub(crate) fn new(ctx: egui::Context) -> Self {
        return Self {
            dialog: None,
            waker: Waker::from(Arc::new(Repaint(ctx))),
        };
    }

    /// Call it on the main thread: macOS needs it.
    pub(crate) fn open(&mut self) {
        let answer = rfd::AsyncFileDialog::new().pick_folder();
        self.start(async move {
            return answer
                .await
                .map(|folder| return ProjectPath::new(folder.path()));
        });
    }

    /// The folder, one time, when the user has chosen it.
    pub(crate) fn take_folder(&mut self) -> Option<ProjectPath> {
        let dialog = self.dialog.as_mut().or_none()?;
        match dialog.as_mut().poll(&mut Context::from_waker(&self.waker)) {
            Poll::Pending => return None,
            Poll::Ready(folder) => {
                self.dialog = None;
                return folder;
            }
        }
    }

    fn start<F>(&mut self, dialog: F)
    where
        F: Future<Output = Option<ProjectPath>> + 'static,
    {
        self.dialog = Some(Box::pin(dialog));
        // The first poll shows the dialog: it needs a new frame
        self.waker.wake_by_ref();
    }
}

/// Asks for a frame when the dialog has an answer.
struct Repaint(egui::Context);

impl Wake for Repaint {
    fn wake(self: Arc<Self>) {
        self.0.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use std::future;
    use std::sync::atomic::AtomicBool;
    use std::sync::atomic::Ordering;

    use super::*;

    #[test]
    fn a_canceled_dialog_closes_with_no_folder() {
        let mut picker = FolderPicker::new(egui::Context::default());
        picker.start(future::ready(None));
        assert_eq!(picker.take_folder(), None);
        assert!(!picker.is_open());
    }

    #[test]
    fn a_dialog_with_no_answer_stays_open() {
        let mut picker = FolderPicker::new(egui::Context::default());
        picker.start(future::pending());
        assert_eq!(picker.take_folder(), None);
        assert!(picker.is_open());
    }

    #[test]
    fn a_folder_is_given_one_time() {
        let folder = ProjectPath::new("/project");
        let mut picker = FolderPicker::new(egui::Context::default());
        picker.start(future::ready(Some(folder.clone())));
        assert_eq!(picker.take_folder(), Some(folder));
        assert!(!picker.is_open());
        assert_eq!(picker.take_folder(), None);
    }

    #[test]
    fn an_answer_asks_for_a_frame() {
        let ctx = egui::Context::default();
        let is_asked = Arc::new(AtomicBool::new(false));
        let asked = Arc::clone(&is_asked);
        ctx.set_request_repaint_callback(move |_| asked.store(true, Ordering::SeqCst));
        let picker = FolderPicker::new(ctx);
        picker.waker.wake_by_ref();
        assert!(is_asked.load(Ordering::SeqCst));
    }
}
