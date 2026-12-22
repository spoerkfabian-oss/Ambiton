# Ambiton

Procedural SFX synthesizer in Rust, for Windows 10/11 and Linux. See `ROADMAP.md` for architecture, crate choices and phases.

- `crates/ambiton-core`: patches, generators, engine, offline render. No I/O, no UI.
- `crates/ambiton-app`: egui interface, cpal output, preview worker. The package is named `ambiton`.

UI text, docs and code comments are in English.

## Real-time audio rules

These apply to everything reachable from the cpal callback: `fill` in `audio.rs`, `Engine::process`, `Voice::new`, `Voice::next_frame` and every generator.

1. **No heap.** No `Box`, `Vec`, `String`, `format!`, `Arc` creation or final `Arc` drop. This includes freeing memory.
2. **No locks or waiting.** No `Mutex`, `RwLock`, `mpsc`, sleeps or spin loops. Talk to other threads through `rtrb` and atomics only.
3. **No I/O or syscalls.** No files, logging, `println!` or clock reads.
4. **No panics.** No `unwrap` or `expect`, no indexing that input can push out of range, no division by a value that can be zero.
5. **Bounded work.** Every loop has a fixed upper limit. Commands per block are capped.
6. **Only `Copy`, heap-free data crosses the command queue.** Anything needing allocation is prepared before it is sent.
7. **Flush decaying state with `dsp::flush`.** This covers envelopes, one-pole smoothers, resonators and filter state. Denormals made one sound render about six times slower.
8. **No clicks.** Sounds start and end near zero. Smooth any gain that changes while sounding.
9. **Clamp the output.** `Engine::process` replaces non-finite samples with silence and limits to ±1.
10. **The stream error callback follows the same rules.** It sets an atomic flag and the UI does the reporting.

Rendering for preview or export happens on worker threads, never on the UI or audio thread.

## Sound invariants

- Same patch and sample rate means identical output. All randomness comes from `Patch::seed`.
- Draw random numbers in a fixed order, even for parts that are skipped, so moving a slider does not reshuffle the sound.
- Every slider combination is finite, audible, within ±1 and survives a mono mixdown.
- Read macros with `Patch::get`, which sanitizes them.

## Adding a generator

1. Create `src/generators/<name>.rs` with a fixed-size struct offering `new(&Patch, f32)`, `next_frame` and `is_finished`.
2. Add it to `Generator` in `voice.rs`, and its flavours to `Category::variants`.
3. Copy the checks in `tests/impacts.rs`, and make `engine_never_allocates` cover the new category.
4. Tick it off in `ROADMAP.md`.

## Build and test checklist

Linux needs `sudo apt install libasound2-dev pkg-config`. Run from the repository root before every push:

1. [ ] `cargo fmt --all --check`
2. [ ] `cargo clippy --workspace --all-targets -- -D warnings`
3. [ ] `cargo test --workspace --release`
4. [ ] `cargo test -p ambiton`, which keeps the debug-only allocation guard compiled in
5. [ ] After changes to audio or UI: `cargo run` (a debug build, which aborts on any allocation in the callback). Play every variant, retrigger quickly, press Stop mid-sound.
6. [ ] Listen with `cargo run --release` at low volume first. Tests cannot tell whether it sounds good.
7. [ ] CI is green on Linux and Windows.
