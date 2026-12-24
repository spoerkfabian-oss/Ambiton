//! Ambiton's synthesis core: patches, generators, the real-time engine and the
//! offline renderer. This crate performs no I/O, so all of it can be tested
//! without an audio device.
//!
//! Preview, playback and export all run the same [`voice::Voice`] code. A patch
//! rendered twice at the same sample rate is bit-identical.

pub mod dsp;
pub mod engine;
pub mod factory;
pub mod generators;
pub mod patch;
pub mod preset;
pub mod render;
pub mod spectrum;
pub mod strike;
pub mod variation;
pub mod voice;
