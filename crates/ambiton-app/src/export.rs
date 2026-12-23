//! Writes sounds as WAV files on a worker thread. Existing files are never
//! overwritten.

use crate::profiling;
use crate::sound_cue::{self, CueSettings};
use ambiton_core::patch::Patch;
use ambiton_core::render::{render, render_loop};
use anyhow::{Context, anyhow, bail};
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{BufWriter, ErrorKind};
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

/// What an export has written.
#[derive(Debug, PartialEq)]
pub struct Written {
    pub sounds: usize,
    /// File name of the cue. Missing if none was wanted or the export was cancelled.
    pub cue: Option<String>,
}

#[derive(Default)]
struct Progress {
    done: AtomicUsize,
    cancel: AtomicBool,
}

pub struct Export {
    progress: Arc<Progress>,
    total: usize,
    result: Receiver<anyhow::Result<Written>>,
    worker: Option<JoinHandle<()>>,
}

impl Export {
    /// Writes each patch to `folder` as `<name>_<number>.wav`, and on request a
    /// cue that plays them.
    pub fn start(
        patches: Vec<Patch>,
        folder: PathBuf,
        name: String,
        format: Format,
        cue: Option<CueSettings>,
    ) -> Self {
        let progress = Arc::new(Progress::default());
        let shared = Arc::clone(&progress);
        let total = patches.len();
        let (tx, result) = channel();
        let worker = std::thread::spawn(move || {
            profiling::register_thread("Export");
            // Fails only if the export was dropped, and then nobody is waiting.
            let _ = tx.send(write(&patches, &folder, &name, format, cue, &shared));
        });
        Self {
            progress,
            total,
            result,
            worker: Some(worker),
        }
    }

    /// Stops after the file that is being written. Finished files stay, except the
    /// sounds of a cue.
    pub fn cancel(&self) {
        self.progress.cancel.store(true, Ordering::Relaxed);
    }

    /// Files written so far, and files in total.
    pub fn progress(&self) -> (usize, usize) {
        (self.progress.done.load(Ordering::Relaxed), self.total)
    }

    /// What was written, once the export has ended. Reports it once.
    pub fn result(&self) -> Option<anyhow::Result<Written>> {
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
    match name.trim_matches('_') {
        "" => "sound".into(),
        name if is_windows_device(name) => format!("{name}_sound"),
        name => name.into(),
    }
}

/// Windows 10 opens the device even if an ending follows, as in `aux.ucue`.
fn is_windows_device(name: &str) -> bool {
    let port = |kind| {
        name.strip_prefix(kind)
            .is_some_and(|n: &str| n.len() == 1 && n != "0" && n.parse::<u8>().is_ok())
    };
    matches!(name, "con" | "prn" | "aux" | "nul") || port("com") || port("lpt")
}

fn write(
    patches: &[Patch],
    folder: &Path,
    name: &str,
    format: Format,
    cue: Option<CueSettings>,
    progress: &Progress,
) -> anyhow::Result<Written> {
    let mut sounds = Vec::with_capacity(patches.len());
    let Some(settings) = cue else {
        write_sounds(patches, folder, name, format, progress, &mut sounds)?;
        return Ok(Written {
            sounds: sounds.len(),
            cue: None,
        });
    };
    sound_cue::check_free(folder, name)?;
    let result =
        write_sounds(patches, folder, name, format, progress, &mut sounds).and_then(|()| {
            // Cancel may also come while the last sound is written.
            if progress.cancel.load(Ordering::Relaxed) {
                return Ok(None);
            }
            let is_loop = patches.iter().any(|p| p.category.is_sustained());
            sound_cue::write(folder, name, &sounds, settings.suited_to(is_loop))?;
            Ok(Some(sound_cue::file_for(name)))
        });
    if let Ok(Some(cue)) = result {
        return Ok(Written {
            sounds: sounds.len(),
            cue: Some(cue),
        });
    }
    // Without the cue its sounds are of no use, and this export made them all.
    let left = sounds
        .iter()
        .filter(|sound| std::fs::remove_file(folder.join(sound)).is_err())
        .count();
    if left > 0 {
        let reason = result.map_or_else(|e| format!("{e:#}"), |_| "cancelled".into());
        bail!("{reason}. {left} sounds without a cue could not be deleted");
    }
    result.map(|_| Written {
        sounds: 0,
        cue: None,
    })
}

/// Adds the name of each new file to `names`, also if a later one fails.
fn write_sounds(
    patches: &[Patch],
    folder: &Path,
    name: &str,
    format: Format,
    progress: &Progress,
    names: &mut Vec<String>,
) -> anyhow::Result<()> {
    let mut number = 1;
    for patch in patches {
        if progress.cancel.load(Ordering::Relaxed) {
            break;
        }
        profiling::zone!("Export sound");
        let rate = format.sample_rate as f32;
        let frames = if patch.category.is_sustained() {
            render_loop(patch, rate, format.loop_seconds)
        } else {
            render(patch, rate)
        };
        let (file, file_name) = create_next(folder, name, &mut number)?;
        if let Err(e) = write_wav(file, &frames, format) {
            let path = folder.join(file_name);
            // Do not leave half a sound behind.
            let _ = std::fs::remove_file(&path);
            return Err(e).with_context(|| format!("could not write {}", path.display()));
        }
        names.push(file_name);
        progress.done.store(names.len(), Ordering::Relaxed);
    }
    Ok(())
}

/// Creates the file with the next free number, starting at `number`. Returns its name too.
fn create_next(folder: &Path, name: &str, number: &mut u32) -> anyhow::Result<(File, String)> {
    while *number < 100_000 {
        let file_name = format!("{name}_{number:03}.wav");
        let path = folder.join(&file_name);
        *number += 1;
        match File::create_new(&path) {
            Ok(file) => return Ok((file, file_name)),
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
        let written = write(patches, folder, "step", format, None, &Progress::default())?;
        assert_eq!(written.cue, None);
        Ok(written.sounds)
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
        let cue = Some(CueSettings::default());
        let written = write(&[Patch::default()], &folder, "step", FORMAT, cue, &progress).unwrap();
        assert_eq!((written.sounds, written.cue), (0, None));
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

    #[test]
    fn a_cue_lists_exactly_the_new_sounds_and_is_never_replaced() {
        let folder = temp("cue");
        std::fs::write(folder.join("step_002.wav"), "mine").unwrap();
        let patches = batch(&Patch::default(), 0.5, 3, 1);
        let export = |progress: &Progress| {
            let cue = Some(CueSettings::default());
            write(&patches, &folder, "step", FORMAT, cue, progress)
        };
        let written = export(&Progress::default()).unwrap();
        assert_eq!((written.sounds, written.cue), (3, Some("step.ucue".into())));
        let text = std::fs::read_to_string(folder.join("step.ucue")).unwrap();
        let cue: serde_json::Value = serde_json::from_str(&text).unwrap();
        let sounds: Vec<_> = (0..3).map(|i| &cue["variants"][i]["sound"]).collect();
        assert_eq!(sounds, ["step_001.wav", "step_003.wav", "step_004.wav"]);

        // Stops before it writes sounds that no cue would use.
        assert!(export(&Progress::default()).is_err());
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 5);
        assert_eq!(
            std::fs::read_to_string(folder.join("step.ucue")).unwrap(),
            text
        );
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_cancelled_cue_leaves_nothing_behind() {
        let folder = temp("cancel-cue");
        std::fs::write(folder.join("other.wav"), "mine").unwrap();
        let engine = Patch {
            category: Category::Engines,
            ..Patch::default()
        };
        let long = Format {
            loop_seconds: 30.0,
            ..FORMAT
        };
        // Once in the middle, and once during the only sound, which takes far longer
        // than the wait.
        for (patches, format, at_least) in [
            (batch(&Patch::default(), 0.5, 500, 1), FORMAT, 1),
            (vec![engine], long, 0),
        ] {
            let cue = Some(CueSettings::default());
            let export = Export::start(patches, folder.clone(), "a".into(), format, cue);
            while export.progress().0 < at_least {
                std::thread::sleep(Duration::from_millis(1));
            }
            std::thread::sleep(Duration::from_millis(10));
            export.cancel();
            let written = loop {
                if let Some(result) = export.result() {
                    break result.unwrap();
                }
                std::thread::sleep(Duration::from_millis(1));
            };
            assert_eq!((written.sounds, written.cue), (0, None));
            let files = std::fs::read_dir(&folder).unwrap();
            let names: Vec<_> = files.map(|f| f.unwrap().file_name()).collect();
            assert_eq!(names, ["other.wav"]);
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_cue_that_cannot_be_written_leaves_no_sounds_behind() {
        let folder = temp("broken-cue");
        // Looks free, but cannot be created.
        std::os::unix::fs::symlink(folder.join("gone"), folder.join("step.ucue")).unwrap();
        let patches = batch(&Patch::default(), 0.5, 3, 1);
        let cue = Some(CueSettings::default());
        assert!(write(&patches, &folder, "step", FORMAT, cue, &Progress::default()).is_err());
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn the_cue_of_a_loop_never_cuts_it_off() {
        let folder = temp("loop-cue");
        let engine = Patch {
            category: Category::Engines,
            ..Patch::default()
        };
        let cue = Some(CueSettings::default());
        write(&[engine], &folder, "car", FORMAT, cue, &Progress::default()).unwrap();
        let text = std::fs::read_to_string(folder.join("car.ucue")).unwrap();
        let cue: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(cue["maxInstances"], 0);
        assert_eq!(cue["priority"], 192);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn names_are_safe_on_every_system() {
        assert_eq!(file_name("Footstep"), "footstep");
        assert_eq!(file_name("Fly-by / A:B"), "fly_by___a_b");
        assert_eq!(file_name("..."), "sound");
        assert_eq!(file_name("Aux"), "aux_sound");
        assert_eq!(file_name("com1"), "com1_sound");
        assert_eq!(file_name("com10 comet"), "com10_comet");
    }
}
