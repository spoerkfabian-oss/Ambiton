//! The command line: `ambiton [--profile <file>|live] [preset]`.

use crate::dialogs::is_preset;
use anyhow::{Context, bail};
use std::ffi::OsString;
use std::path::PathBuf;

/// Where measurements for Timesaver go.
#[derive(Debug, PartialEq)]
pub enum Target {
    /// To Timesaver itself, if it is listening on this computer.
    Live,
    File(PathBuf),
}

#[derive(Debug, Default, PartialEq)]
pub struct Args {
    /// Records for Timesaver.
    pub profile: Option<Target>,
    /// Opened instead of the last sound. File managers pass it.
    pub preset: Option<PathBuf>,
}

impl Args {
    pub fn parse(args: impl IntoIterator<Item = OsString>) -> anyhow::Result<Self> {
        let mut parsed = Self::default();
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            if arg == "--profile" {
                let file = args
                    .next()
                    .context("--profile needs a file name or \"live\"")?;
                if file == "live" {
                    parsed.profile = Some(Target::Live);
                    continue;
                }
                let file = PathBuf::from(file);
                if is_preset(&file) {
                    bail!("--profile would replace the preset {}", file.display());
                }
                parsed.profile = Some(Target::File(file));
            } else {
                // Windows passes every file that is dropped on the program. A window
                // has room for one, and stopping here would give no message.
                parsed.preset.get_or_insert_with(|| arg.into());
            }
        }
        Ok(parsed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> anyhow::Result<Args> {
        Args::parse(args.iter().map(OsString::from))
    }

    #[test]
    fn reads_the_preset_and_the_recording() {
        assert_eq!(parse(&[]).unwrap(), Args::default());
        let both = Args {
            profile: Some(Target::File("a.trace".into())),
            preset: Some("my step.ambiton".into()),
        };
        assert_eq!(
            parse(&["--profile", "a.trace", "my step.ambiton"]).unwrap(),
            both
        );
        assert_eq!(
            parse(&["my step.ambiton", "--profile", "a.trace"]).unwrap(),
            both
        );
        assert_eq!(
            parse(&["--profile", "live"]).unwrap().profile,
            Some(Target::Live)
        );
        assert!(parse(&["--profile"]).is_err());
        assert!(parse(&["--profile", "my step.ambiton"]).is_err());
        let two = parse(&["a.ambiton", "b.ambiton"]).unwrap();
        assert_eq!(two.preset, Some("a.ambiton".into()));
    }
}
