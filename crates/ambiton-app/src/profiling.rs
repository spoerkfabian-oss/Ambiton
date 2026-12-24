//! Records where time goes, for the Timesaver profiler.

use anyhow::Context;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::Path;
use std::sync::OnceLock;
use trace_client::{Config, DEFAULT_PORT, Handle, Session, ThreadScope, ThreadToken};

/// `zone!` measures from here to the end of the surrounding block, `frame_mark!` ends one
/// round of work that repeats, and `counter!` records a number that changes over time.
/// All of them are safe on the audio thread, and do nothing while nobody records.
pub(crate) use trace_client::{counter, frame_mark, zone};

/// Far more than a thread records before its buffer is emptied. Takes 0.5 MB per thread.
const EVENTS_PER_THREAD: usize = 16_384;

static HANDLE: OnceLock<Handle> = OnceLock::new();

/// Recording goes on until this is finished or dropped. Only the first one of a
/// program run gets measurements, so start it before all other threads.
pub struct Recording(Session);

impl Recording {
    /// Sends to Timesaver whenever it is open on this computer, and rests otherwise.
    pub fn live() -> anyhow::Result<Self> {
        let config = Config {
            events_per_thread: EVENTS_PER_THREAD,
        };
        let timesaver = SocketAddr::from((Ipv4Addr::LOCALHOST, DEFAULT_PORT));
        Ok(Self::begin(Session::connect(timesaver, config)?))
    }

    /// Replaces the file if it exists.
    pub fn to_file(path: &Path) -> anyhow::Result<Self> {
        let session = Session::start(path)
            .with_context(|| format!("could not record to {}", path.display()))?;
        Ok(Self::begin(session))
    }

    fn begin(session: Session) -> Self {
        HANDLE.get_or_init(|| session.handle().clone());
        Self(session)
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

#[cfg(test)]
mod tests {
    use super::*;
    use trace_format::{Chunk, Ending, EventKind, TraceReader};

    #[test]
    fn records_to_a_file_without_allocating_on_the_way() {
        let path = std::env::temp_dir().join(format!("ambiton-{}.trace", std::process::id()));
        let recording = Recording::to_file(&path).unwrap();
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
        let mut this_thread = None;
        let [mut begins, mut ends, mut counters, mut frames] = [0; 4];
        while let Some(chunk) = reader.next_chunk().unwrap() {
            let block = match chunk {
                Chunk::Threads(threads) => {
                    let found = threads.iter().find(|thread| thread.name == "Test");
                    this_thread = this_thread.or(found.map(|thread| thread.id));
                    continue;
                }
                // Other tests that run at the same time may record too.
                Chunk::Events(block) if Some(block.thread) == this_thread => block,
                _ => continue,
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
