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
    use crate::args::Target;
    use anyhow::Context;
    use std::sync::OnceLock;
    use trace_client::{Handle, Session, ThreadScope, ThreadToken};

    static HANDLE: OnceLock<Handle> = OnceLock::new();

    /// Recording goes on until this is finished.
    pub struct Recording(Session);

    impl Recording {
        /// Works once per start of the app. A file that exists is replaced. Live, it
        /// records whenever Timesaver is listening on this computer.
        pub fn start(target: &Target) -> anyhow::Result<Self> {
            let session = match target {
                Target::Live => Session::live().context("could not start recording")?,
                Target::File(path) => Session::start(path)
                    .with_context(|| format!("could not record to {}", path.display()))?,
            };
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

    /// Lets a thread record that a library has started, such as the audio thread.
    pub struct BorrowedThread(Option<ThreadToken>);

    impl BorrowedThread {
        /// Allocates, so call it before the thread runs.
        pub fn new(name: &str) -> Self {
            Self(HANDLE.get().map(|handle| handle.prepare_thread(name)))
        }

        /// The thread records until the result is dropped. Safe on the audio thread.
        pub fn enter(&mut self) -> Option<ThreadScope<'_>> {
            self.0.as_mut().map(ThreadToken::enter)
        }
    }
}

#[cfg(not(feature = "profiling"))]
mod recording {
    use crate::args::Target;
    use anyhow::bail;

    pub struct Recording;

    impl Recording {
        pub fn start(_: &Target) -> anyhow::Result<Self> {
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

    pub struct BorrowedThread;
    pub struct Scope;

    impl BorrowedThread {
        pub fn new(_: &str) -> Self {
            Self
        }

        #[inline]
        pub fn enter(&mut self) -> Scope {
            Scope
        }
    }
}

pub use recording::{BorrowedThread, Recording, register_thread};

#[cfg(all(test, feature = "profiling"))]
mod tests {
    use super::*;
    use crate::args::Target;
    use trace_format::{Chunk, Ending, EventKind, TraceReader};

    #[test]
    fn records_to_a_file_without_allocating_on_the_way() {
        let path = std::env::temp_dir().join(format!("ambiton-{}.trace", std::process::id()));
        let recording = Recording::start(&Target::File(path.clone())).unwrap();
        let mut thread = BorrowedThread::new("Test");
        assert_no_alloc::assert_no_alloc(|| {
            let _scope = thread.enter();
            for _ in 0..1_000 {
                zone!("Work");
                counter!("Number", 7.0);
                frame_mark!("Round");
            }
        });
        recording.finish().unwrap();
        let trace = std::fs::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();

        // Counted, because the size says little: the file is compressed.
        let mut reader = TraceReader::new(trace.as_slice()).unwrap();
        let [mut begins, mut ends, mut counters, mut frames] = [0; 4];
        while let Some(chunk) = reader.next_chunk().unwrap() {
            let Chunk::Events(block) = chunk else {
                continue;
            };
            assert_eq!(block.dropped, 0);
            for event in block.events {
                match event.kind {
                    EventKind::ZoneBegin { .. } => begins += 1,
                    EventKind::ZoneEnd => ends += 1,
                    EventKind::Counter { .. } => counters += 1,
                    EventKind::FrameMark { .. } => frames += 1,
                }
            }
        }
        assert_eq!([begins, ends, counters, frames], [1_000; 4]);
        assert_eq!(reader.ending(), Some(Ending::Clean));
    }
}
