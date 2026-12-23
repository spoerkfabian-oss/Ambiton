//! Records where time goes, for the Timesaver profiler. Only builds with the
//! feature `profiling` can do it; in all others, everything here is empty.

/// Measures from here to the end of the surrounding block. Safe on the audio thread.
macro_rules! zone {
    ($name:expr) => {
        #[cfg(feature = "profiling")]
        trace_client::zone!($name);
    };
}

/// Marks the end of one round of work that repeats, such as a window frame.
macro_rules! frame_mark {
    ($name:expr) => {
        #[cfg(feature = "profiling")]
        trace_client::frame_mark!($name);
    };
}

/// Records a number that changes over time.
macro_rules! counter {
    ($name:expr, $value:expr) => {
        #[cfg(feature = "profiling")]
        trace_client::counter!($name, $value);
    };
}

pub(crate) use {counter, frame_mark, zone};

#[cfg(feature = "profiling")]
mod recording {
    use anyhow::Context;
    use std::path::Path;
    use std::sync::OnceLock;
    use trace_client::{Handle, Session};

    static HANDLE: OnceLock<Handle> = OnceLock::new();

    /// Recording goes on until this is finished.
    pub struct Recording(Session);

    impl Recording {
        /// Records into this file and replaces it if it exists. Works once per
        /// start of the app.
        pub fn start(path: &Path) -> anyhow::Result<Self> {
            let session = Session::start(path)
                .with_context(|| format!("could not record to {}", path.display()))?;
            HANDLE.get_or_init(|| session.handle().clone());
            Ok(Self(session))
        }

        pub fn finish(self) -> anyhow::Result<()> {
            self.0.finish().context("the recording is incomplete")
        }
    }

    /// Lets this thread record under `name`. Allocates.
    pub fn register_thread(name: &str) {
        if let Some(handle) = HANDLE.get() {
            handle.register_thread(name);
        }
    }
}

#[cfg(not(feature = "profiling"))]
mod recording {
    use anyhow::bail;
    use std::path::Path;

    pub struct Recording;

    impl Recording {
        pub fn start(_: &Path) -> anyhow::Result<Self> {
            bail!(
                "this build cannot record, start it with: cargo run --release --features profiling"
            )
        }

        pub fn finish(self) -> anyhow::Result<()> {
            Ok(())
        }
    }

    #[inline]
    pub fn register_thread(_: &str) {}
}

pub use recording::{Recording, register_thread};

#[cfg(all(test, feature = "profiling"))]
mod tests {
    use super::*;

    #[test]
    fn records_to_a_file_without_allocating_on_the_way() {
        let path = std::env::temp_dir().join(format!("ambiton-{}.trace", std::process::id()));
        let recording = Recording::start(&path).unwrap();
        register_thread("Test");
        assert_no_alloc::assert_no_alloc(|| {
            for _ in 0..1_000 {
                zone!("Work");
                counter!("Number", 7.0);
                frame_mark!("Round");
            }
        });
        recording.finish().unwrap();
        let trace = std::fs::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert!(trace.len() > 1_000, "{} bytes", trace.len());
    }
}
