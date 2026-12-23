//! Writes sounds as WAV files on a worker thread. Existing files are never
//! overwritten.

use crate::ungine::content_path;
use ambiton_core::cue::Cue;
use ambiton_core::patch::Patch;
use ambiton_core::render::{render, render_loop};
use anyhow::{Context, anyhow, bail};
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{BufWriter, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread::JoinHandle;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Depth {
    Bits16,
    Bits24,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Format {
    pub sample_rate: u32,
    pub depth: Depth,
    pub stereo: bool,
    /// Length of sustained sounds, which are written as seamless loops.
    pub loop_seconds: f32,
}

impl Default for Format {
    fn default() -> Self {
        Self {
            sample_rate: 48_000,
            depth: Depth::Bits24,
            stereo: true,
            loop_seconds: 8.0,
        }
    }
}

#[derive(Default)]
struct Progress {
    done: AtomicUsize,
    cancel: AtomicBool,
}

pub struct Export {
    progress: Arc<Progress>,
    total: usize,
    result: Receiver<anyhow::Result<usize>>,
    worker: Option<JoinHandle<()>>,
}

impl Export {
    /// Writes each patch to `folder` as `<name>_<number>.wav`. With a `cue`, also
    /// `<name>.ucue`, which plays them in the Ungine game engine.
    pub fn start(
        patches: Vec<Patch>,
        folder: PathBuf,
        name: String,
        format: Format,
        cue: Option<Cue>,
    ) -> Self {
        let progress = Arc::new(Progress::default());
        let shared = Arc::clone(&progress);
        let total = patches.len();
        let (tx, result) = channel();
        let worker = std::thread::spawn(move || {
            // Fails only if the export was dropped, and then nobody is waiting.
            let _ = tx.send(match cue {
                Some(cue) => write_cue(&patches, &folder, &name, format, cue, &shared),
                None => write_all(&patches, &folder, &name, format, &shared).0,
            });
        });
        Self {
            progress,
            total,
            result,
            worker: Some(worker),
        }
    }

    /// Stops after the file that is being written. Finished files stay, except those
    /// of a cue, which would be useless without it.
    pub fn cancel(&self) {
        self.progress.cancel.store(true, Ordering::Relaxed);
    }

    /// Files written so far, and files in total.
    pub fn progress(&self) -> (usize, usize) {
        (self.progress.done.load(Ordering::Relaxed), self.total)
    }

    /// The number of sounds written, once the export has ended. Reports it once.
    pub fn result(&self) -> Option<anyhow::Result<usize>> {
        match self.result.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(anyhow!("internal error"))),
        }
    }
}

/// Closing the app must not cut a file in half, so this waits for the current one.
impl Drop for Export {
    fn drop(&mut self) {
        self.cancel();
        if let Some(worker) = self.worker.take() {
            // A crashed worker has nothing left to finish.
            let _ = worker.join();
        }
    }
}

/// A file name that works on every system: `UI Click` becomes `ui_click`.
pub fn file_name(text: &str) -> String {
    let name: String = text
        .chars()
        .map(|c| match c {
            c if c.is_ascii_alphanumeric() => c.to_ascii_lowercase(),
            _ => '_',
        })
        .collect();
    let name = name.trim_matches('_');
    if name.is_empty() { "sound" } else { name }.to_owned()
}

/// Writes the sounds and then the cue that plays them, or nothing at all.
fn write_cue(
    patches: &[Patch],
    folder: &Path,
    name: &str,
    format: Format,
    cue: Cue,
    progress: &Progress,
) -> anyhow::Result<usize> {
    if content_path(folder).is_none() {
        bail!("the folder is no longer part of an Ungine project");
    }
    let path = folder.join(format!("{name}.ucue"));
    if path.exists() {
        bail!("{name}.ucue already exists, please choose another name");
    }
    let (result, sounds) = write_all(patches, folder, name, format, progress);
    let result = result.and_then(|count| {
        // Also asked for while the last sound was written.
        if progress.cancel.load(Ordering::Relaxed) || count < patches.len() {
            return Ok(0);
        }
        write_cue_file(&path, &cue, &sounds).map(|()| count)
    });
    if matches!(result, Ok(count) if count > 0) {
        return result;
    }
    // Created by this export, so nobody else misses them.
    let left = sounds.iter().filter(|s| std::fs::remove_file(s).is_err());
    let left = left.count();
    if left > 0 {
        let reason = result.map_or_else(|e| format!("{e:#}"), |_| "cancelled".into());
        bail!("{reason}. {left} unfinished sounds called {name}_… could not be deleted");
    }
    result
}

fn write_cue_file(path: &Path, cue: &Cue, sounds: &[PathBuf]) -> anyhow::Result<()> {
    let names: Vec<String> = sounds
        .iter()
        .filter_map(|sound| Some(sound.file_name()?.to_string_lossy().into_owned()))
        .collect();
    let failed = || format!("could not write {}", path.display());
    let mut file = File::create_new(path).with_context(failed)?;
    if let Err(e) = file.write_all(cue.to_json(&names).as_bytes()) {
        let _ = std::fs::remove_file(path);
        return Err(e).with_context(failed);
    }
    Ok(())
}

/// Returns how many sounds were written, and in any case the files.
fn write_all(
    patches: &[Patch],
    folder: &Path,
    name: &str,
    format: Format,
    progress: &Progress,
) -> (anyhow::Result<usize>, Vec<PathBuf>) {
    let mut written = Vec::new();
    let result = write_sounds(patches, folder, name, format, progress, &mut written);
    (result.map(|()| written.len()), written)
}

fn write_sounds(
    patches: &[Patch],
    folder: &Path,
    name: &str,
    format: Format,
    progress: &Progress,
    written: &mut Vec<PathBuf>,
) -> anyhow::Result<()> {
    let mut number = 1;
    for patch in patches {
        if progress.cancel.load(Ordering::Relaxed) {
            return Ok(());
        }
        let rate = format.sample_rate as f32;
        let frames = if patch.category.is_sustained() {
            render_loop(patch, rate, format.loop_seconds)
        } else {
            render(patch, rate)
        };
        let (file, path) = create_next(folder, name, &mut number)?;
        if let Err(e) = write_wav(file, &frames, format) {
            // Do not leave half a sound behind.
            let _ = std::fs::remove_file(&path);
            return Err(e).with_context(|| format!("could not write {}", path.display()));
        }
        written.push(path);
        progress.done.store(written.len(), Ordering::Relaxed);
    }
    Ok(())
}

/// Creates the file with the next free number, starting at `number`.
fn create_next(folder: &Path, name: &str, number: &mut u32) -> anyhow::Result<(File, PathBuf)> {
    while *number < 100_000 {
        let path = folder.join(format!("{name}_{number:03}.wav"));
        *number += 1;
        match File::create_new(&path) {
            Ok(file) => return Ok((file, path)),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => {
                return Err(e).with_context(|| format!("could not create {}", path.display()));
            }
        }
    }
    bail!("the folder already holds too many files called {name}")
}

fn write_wav(file: File, frames: &[[f32; 2]], format: Format) -> anyhow::Result<()> {
    let bits = match format.depth {
        Depth::Bits16 => 16,
        Depth::Bits24 => 24,
    };
    let spec = hound::WavSpec {
        channels: if format.stereo { 2 } else { 1 },
        sample_rate: format.sample_rate,
        bits_per_sample: bits,
        sample_format: hound::SampleFormat::Int,
    };
    let full_scale = ((1_u32 << (bits - 1)) - 1) as f32;
    let quantize = |v: f32| (v.clamp(-1.0, 1.0) * full_scale).round() as i32;
    let mut writer = hound::WavWriter::new(BufWriter::new(file), spec)?;
    for &[left, right] in frames {
        if format.stereo {
            writer.write_sample(quantize(left))?;
            writer.write_sample(quantize(right))?;
        } else {
            writer.write_sample(quantize(0.5 * (left + right)))?;
        }
    }
    writer.finalize()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ungine::tests::project;
    use ambiton_core::patch::Category;
    use ambiton_core::variation::batch;
    use std::time::Duration;

    fn temp(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("ambiton-export-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    const FORMAT: Format = Format {
        sample_rate: 48_000,
        depth: Depth::Bits24,
        stereo: true,
        loop_seconds: 1.5,
    };

    fn run(patches: &[Patch], folder: &Path, format: Format) -> anyhow::Result<usize> {
        write_all(patches, folder, "step", format, &Progress::default()).0
    }

    #[test]
    fn files_hold_exactly_the_rendered_sound() {
        let folder = temp("content");
        let patch = Patch::default();
        for (depth, stereo) in [
            (Depth::Bits16, true),
            (Depth::Bits24, true),
            (Depth::Bits16, false),
            (Depth::Bits24, false),
        ] {
            let format = Format {
                sample_rate: 44_100,
                depth,
                stereo,
                ..FORMAT
            };
            let _ = std::fs::remove_file(folder.join("step_001.wav"));
            assert_eq!(run(&[patch], &folder, format).unwrap(), 1);

            let mut wav = hound::WavReader::open(folder.join("step_001.wav")).unwrap();
            let bits = if depth == Depth::Bits16 { 16 } else { 24 };
            assert_eq!(wav.spec().bits_per_sample, bits);
            assert_eq!(wav.spec().sample_rate, 44_100);
            assert_eq!(wav.spec().channels, if stereo { 2 } else { 1 });
            let scale = ((1 << (bits - 1)) - 1) as f32;
            let got: Vec<f32> = wav
                .samples::<i32>()
                .map(|s| s.unwrap() as f32 / scale)
                .collect();
            let frames = render(&patch, 44_100.0);
            let expected: Vec<f32> = if stereo {
                frames.into_iter().flatten().collect()
            } else {
                frames.iter().map(|[l, r]| 0.5 * (l + r)).collect()
            };
            assert_eq!(got.len(), expected.len());
            assert!(
                got.iter()
                    .zip(&expected)
                    .all(|(a, b)| (a - b).abs() <= 0.51 / scale + 1.0e-6)
            );
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn sustained_sounds_become_loops_of_the_chosen_length() {
        let folder = temp("loop");
        let wind = Patch {
            category: Category::Ambience,
            ..Patch::default()
        };
        assert_eq!(run(&[wind], &folder, FORMAT).unwrap(), 1);
        let wav = hound::WavReader::open(folder.join("step_001.wav")).unwrap();
        assert_eq!(wav.duration(), 72_000);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn existing_files_are_never_overwritten() {
        let folder = temp("overwrite");
        std::fs::write(folder.join("step_002.wav"), "mine").unwrap();
        assert_eq!(
            run(&batch(&Patch::default(), 0.5, 3, 1), &folder, FORMAT).unwrap(),
            3
        );
        assert_eq!(std::fs::read(folder.join("step_002.wav")).unwrap(), b"mine");
        for number in [1, 3, 4] {
            assert!(folder.join(format!("step_00{number}.wav")).exists());
        }
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 4);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_missing_folder_is_an_error_and_cancel_stops() {
        let folder = temp("cancel");
        let error = run(&[Patch::default()], &folder.join("gone"), FORMAT).unwrap_err();
        assert!(format!("{error:#}").contains("step_001.wav"));
        let progress = Progress::default();
        progress.cancel.store(true, Ordering::Relaxed);
        let written = write_all(&[Patch::default()], &folder, "step", FORMAT, &progress);
        assert_eq!(written.0.unwrap(), 0);
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn dropping_a_running_export_leaves_only_whole_files() {
        let folder = temp("drop");
        let patches = batch(&Patch::default(), 0.5, 500, 1);
        let export = Export::start(patches, folder.clone(), "step".into(), FORMAT, None);
        while export.progress().0 == 0 {
            std::thread::sleep(Duration::from_millis(1));
        }
        drop(export);
        let files: Vec<_> = std::fs::read_dir(&folder).unwrap().collect();
        assert!((1..500).contains(&files.len()), "{}", files.len());
        for file in files {
            let wav = hound::WavReader::open(file.unwrap().path()).unwrap();
            assert!(wav.duration() > 0);
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    const CUE: Cue = Cue {
        volume: (0.9, 1.0),
        pitch: (0.95, 1.05),
        priority: 100,
        max_instances: 4,
    };

    fn names(folder: &Path) -> Vec<String> {
        let files = std::fs::read_dir(folder).unwrap();
        let mut names: Vec<_> = files
            .map(|f| f.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_cue_lists_exactly_the_sounds_that_were_written() {
        let (root, folder) = project("cue");
        std::fs::write(folder.join("step_002.wav"), "mine").unwrap();
        let patches = batch(&Patch::default(), 0.5, 3, 1);
        let progress = Progress::default();
        let count = write_cue(&patches, &folder, "step", FORMAT, CUE, &progress).unwrap();
        assert_eq!(count, 3);
        let text = std::fs::read_to_string(folder.join("step.ucue")).unwrap();
        let cue: serde_json::Value = serde_json::from_str(&text).unwrap();
        let sounds: Vec<_> = cue["variants"].as_array().unwrap().iter().collect();
        assert_eq!(sounds.len(), 3);
        for (variant, name) in sounds.iter().zip(["001", "003", "004"]) {
            assert_eq!(variant["sound"], format!("step_{name}.wav"));
            assert!(folder.join(format!("step_{name}.wav")).exists());
        }
        assert_eq!(cue["priority"], 100);

        // The same name again: nothing is replaced and nothing added.
        let before = names(&folder);
        let again = write_cue(&patches, &folder, "step", FORMAT, CUE, &progress);
        assert!(again.unwrap_err().to_string().contains("already exists"));
        assert_eq!(names(&folder), before);
        assert_eq!(std::fs::read(folder.join("step_002.wav")).unwrap(), b"mine");
        let after = std::fs::read_to_string(folder.join("step.ucue")).unwrap();
        assert_eq!(after, text);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_cancelled_or_misplaced_cue_leaves_nothing_behind() {
        let (root, folder) = project("cancel-cue");
        std::fs::write(folder.join("other.wav"), "mine").unwrap();
        let patches = batch(&Patch::default(), 0.5, 500, 1);
        let export = Export::start(patches, folder.clone(), "a".into(), FORMAT, Some(CUE));
        while export.progress().0 == 0 {
            std::thread::sleep(Duration::from_millis(1));
        }
        export.cancel();
        let result = loop {
            if let Some(result) = export.result() {
                break result;
            }
            std::thread::sleep(Duration::from_millis(1));
        };
        assert_eq!(result.unwrap(), 0);
        assert_eq!(names(&folder), ["other.wav"]);

        std::fs::remove_file(root.join("Game.ungineproj")).unwrap();
        let progress = Progress::default();
        let patches = [Patch::default()];
        assert!(write_cue(&patches, &folder, "a", FORMAT, CUE, &progress).is_err());
        assert_eq!(names(&folder), ["other.wav"]);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn cancelling_during_the_last_sound_leaves_nothing_behind() {
        let (root, folder) = project("cancel-last");
        let patch = Patch {
            category: Category::Engines,
            ..Patch::default()
        };
        let format = Format {
            loop_seconds: 30.0,
            ..FORMAT
        };
        let export = Export::start(vec![patch], folder.clone(), "a".into(), format, Some(CUE));
        // The sound takes far longer than this to compute.
        std::thread::sleep(Duration::from_millis(10));
        export.cancel();
        let result = loop {
            if let Some(result) = export.result() {
                break result;
            }
            std::thread::sleep(Duration::from_millis(1));
        };
        assert_eq!(result.unwrap(), 0);
        assert!(names(&folder).is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_cue_that_cannot_be_written_leaves_no_sounds_behind() {
        let (root, folder) = project("broken-cue");
        // Looks free, but cannot be created.
        std::os::unix::fs::symlink(folder.join("gone"), folder.join("step.ucue")).unwrap();
        let patches = batch(&Patch::default(), 0.5, 3, 1);
        let progress = Progress::default();
        assert!(write_cue(&patches, &folder, "step", FORMAT, CUE, &progress).is_err());
        assert_eq!(names(&folder), ["step.ucue"]);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn names_are_safe_on_every_system() {
        assert_eq!(file_name("Footstep"), "footstep");
        assert_eq!(file_name("Fly-by / A:B"), "fly_by___a_b");
        assert_eq!(file_name("..."), "sound");
    }
}
