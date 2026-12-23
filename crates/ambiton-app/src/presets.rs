//! Saving and loading presets through file dialogs.

use crate::dialogs::{Answer, Dialog, PRESET_EXTENSIONS};
use crate::export::file_name;
use ambiton_core::patch::Patch;
use ambiton_core::preset::{from_json, to_json};
use anyhow::{Context, bail};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// Far more than any preset needs. Keeps a wrongly chosen file from filling memory.
const LARGEST_FILE: u64 = 64 * 1024;

enum Task {
    /// The sound as it was when the user pressed Save.
    Save(Patch),
    Load,
}

#[derive(Default)]
pub struct Presets {
    dialog: Option<(Task, Dialog)>,
    /// What happened last, for the user.
    pub message: String,
}

impl Presets {
    pub fn is_busy(&self) -> bool {
        self.dialog.is_some()
    }

    pub fn save(&mut self, patch: Patch) {
        let dialog = Dialog::save_preset(&file_name(patch.variant_name()));
        self.start(Task::Save(patch), dialog);
    }

    pub fn load(&mut self) {
        self.start(Task::Load, Dialog::load_preset());
    }

    fn start(&mut self, task: Task, dialog: Dialog) {
        self.message.clear();
        self.dialog = Some((task, dialog));
    }

    /// Loads a preset without a dialog, such as one the user has double-clicked.
    pub fn open(&mut self, path: PathBuf) -> Option<Patch> {
        let result = read(&path).map(|patch| ("Loaded", path, Some(patch)));
        self.report(result)
    }

    /// Finishes a dialog the user has answered. Returns a newly loaded sound.
    pub fn poll(&mut self) -> Option<Patch> {
        let path = match self.dialog.as_ref()?.1.answer() {
            Answer::Open => return None,
            Answer::Cancelled => {
                self.dialog = None;
                return None;
            }
            Answer::Chosen(path) => path,
        };
        let (task, _) = self.dialog.take()?;
        let result = match task {
            Task::Save(patch) => write(path, &patch).map(|path| ("Saved", path, None)),
            Task::Load => read(&path).map(|patch| ("Loaded", path, Some(patch))),
        };
        self.report(result)
    }

    fn report(
        &mut self,
        result: anyhow::Result<(&'static str, PathBuf, Option<Patch>)>,
    ) -> Option<Patch> {
        match result {
            Ok((verb, path, patch)) => {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                self.message = format!("{verb} {name}");
                patch
            }
            Err(e) => {
                self.message = format!("{e:#}");
                None
            }
        }
    }
}

/// Returns the path actually used. A failed save leaves an existing file as it was.
fn write(path: PathBuf, patch: &Patch) -> anyhow::Result<PathBuf> {
    let has_extension = path.extension().is_some_and(|e| {
        PRESET_EXTENSIONS
            .iter()
            .any(|known| e.eq_ignore_ascii_case(known))
    });
    let path = if has_extension {
        // The dialog has already asked before replacing this file.
        path
    } else {
        // Some Linux dialogs return the name as typed. Nobody was asked about
        // the completed name, so it must be new.
        let mut name = path.into_os_string();
        name.push(".");
        name.push(PRESET_EXTENSIONS[0]);
        let path = PathBuf::from(name);
        if path.exists() {
            bail!("{} already exists. Choose another name.", path.display());
        }
        path
    };
    let mut unfinished = path.clone().into_os_string();
    unfinished.push(".part");
    let unfinished = PathBuf::from(unfinished);
    let saved = std::fs::File::create(&unfinished)
        .and_then(|mut file| {
            file.write_all(to_json(patch).as_bytes())?;
            file.sync_all()
        })
        .and_then(|()| std::fs::rename(&unfinished, &path));
    if saved.is_err() {
        // Nothing more can be done if this fails too.
        let _ = std::fs::remove_file(&unfinished);
    }
    saved.with_context(|| format!("Could not save {}", path.display()))?;
    Ok(path)
}

fn read(path: &Path) -> anyhow::Result<Patch> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(LARGEST_FILE).read_to_end(&mut bytes))
        .with_context(|| format!("Could not open {}", path.display()))?;
    Ok(from_json(&String::from_utf8_lossy(&bytes))?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saving_completes_the_name_but_never_replaces_unasked() {
        let folder = std::env::temp_dir().join(format!("ambiton-presets-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let mut patch = Patch::default();

        let path = write(folder.join("step 1.5"), &patch).unwrap();
        assert_eq!(path, folder.join("step 1.5.ambiton"));
        assert_eq!(read(&path).unwrap(), patch);

        patch.seed = 99;
        assert!(write(folder.join("step 1.5"), &patch).is_err());
        assert_ne!(read(&path).unwrap(), patch);
        write(path.clone(), &patch).unwrap();
        assert_eq!(read(&path).unwrap(), patch);

        // A save that cannot finish leaves the old file and nothing else.
        std::fs::create_dir(folder.join("step 1.5.ambiton.part")).unwrap();
        assert!(write(path.clone(), &Patch::default()).is_err());
        assert_eq!(read(&path).unwrap(), patch);
        std::fs::remove_dir(folder.join("step 1.5.ambiton.part")).unwrap();
        std::fs::create_dir(folder.join("folder.json")).unwrap();
        assert!(write(folder.join("folder.json"), &patch).is_err());
        assert!(!folder.join("folder.json.part").exists());

        // Presets of earlier versions keep their name.
        let old = write(folder.join("old.json"), &patch).unwrap();
        assert_eq!(old, folder.join("old.json"));
        let mut presets = Presets::default();
        assert_eq!(presets.open(old), Some(patch));
        assert_eq!(presets.message, "Loaded old.json");
        assert_eq!(presets.open(folder.join("gone.ambiton")), None);
        assert!(presets.message.contains("gone.ambiton"));

        assert!(read(&folder.join("missing.json")).is_err());
        std::fs::write(folder.join("photo.json"), [0xff, 0xd8, 0x00]).unwrap();
        assert!(read(&folder.join("photo.json")).is_err());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
