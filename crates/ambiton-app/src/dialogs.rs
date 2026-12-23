//! Native file dialogs. They run on their own thread, because waiting for one
//! on the interface thread would freeze the window.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

const FILTER: (&str, &[&str]) = ("Ambiton preset", &["json"]);

/// A dialog that may still be open.
pub struct Dialog(Receiver<Option<PathBuf>>);

pub enum Answer {
    Open,
    Cancelled,
    Chosen(PathBuf),
}

impl Dialog {
    fn spawn(ask: impl FnOnce() -> Option<PathBuf> + Send + 'static) -> Self {
        let (tx, rx) = channel();
        std::thread::spawn(move || tx.send(ask()));
        Self(rx)
    }

    pub fn save_preset(name: &str) -> Self {
        let name = format!("{name}.json");
        Self::spawn(move || {
            rfd::FileDialog::new()
                .add_filter(FILTER.0, FILTER.1)
                .set_file_name(name)
                .save_file()
        })
    }

    pub fn load_preset() -> Self {
        Self::spawn(|| {
            rfd::FileDialog::new()
                .add_filter(FILTER.0, FILTER.1)
                .pick_file()
        })
    }

    pub fn folder(start: Option<&Path>) -> Self {
        let start = start.map(Path::to_owned);
        Self::spawn(move || {
            let dialog = rfd::FileDialog::new();
            match start {
                Some(folder) => dialog.set_directory(folder),
                None => dialog,
            }
            .pick_folder()
        })
    }

    pub fn answer(&self) -> Answer {
        match self.0.try_recv() {
            Ok(Some(path)) => Answer::Chosen(path),
            Err(TryRecvError::Empty) => Answer::Open,
            Ok(None) | Err(TryRecvError::Disconnected) => Answer::Cancelled,
        }
    }
}
