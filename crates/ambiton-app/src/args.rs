//! The command line: `ambiton [--profile <file>] [preset]`.

use anyhow::{Context, bail};
use std::ffi::OsString;
use std::path::PathBuf;

#[derive(Debug, Default, PartialEq)]
pub struct Args {
    /// Where to record a trace for Timesaver.
    pub profile: Option<PathBuf>,
    /// Opened instead of the last sound. File managers pass it.
    pub preset: Option<PathBuf>,
}

impl Args {
    pub fn parse(args: impl IntoIterator<Item = OsString>) -> anyhow::Result<Self> {
        let mut parsed = Self::default();
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            if arg == "--profile" {
                let file = args.next().context("--profile needs a file name")?;
                parsed.profile = Some(file.into());
            } else if parsed.preset.is_none() {
                parsed.preset = Some(arg.into());
            } else {
                bail!("usage: ambiton [--profile <file>] [preset]");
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
            profile: Some("a.trace".into()),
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
        assert!(parse(&["--profile"]).is_err());
        assert!(parse(&["a", "b"]).is_err());
    }
}
