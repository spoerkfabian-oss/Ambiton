//! Native file dialogs. They run on their own thread, because waiting for one
//! on the interface thread would freeze the window.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

/// Before `.ambiton`, presets were plain `.json` files. The first is for new ones.
pub const PRESET_EXTENSIONS: &[&str] = &["ambiton", "json"];
const PRESET: &str = "Ambiton preset";

/// Judged by the name alone.
pub fn is_preset(path: &Path) -> bool {
    path.extension().is_some_and(|e| {
        PRESET_EXTENSIONS
            .iter()
            .any(|known| e.eq_ignore_ascii_case(known))
    })
}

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
        let name = format!("{name}.{}", PRESET_EXTENSIONS[0]);
        Self::spawn(move || {
            rfd::FileDialog::new()
                .add_filter(PRESET, &PRESET_EXTENSIONS[..1])
                .set_file_name(name)
                .save_file()
        })
    }

    pub fn load_preset() -> Self {
        Self::spawn(|| {
            rfd::FileDialog::new()
                .add_filter(PRESET, PRESET_EXTENSIONS)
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
