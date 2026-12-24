# Ambiton

Procedural SFX synthesizer in Rust, for Windows 10/11 and Linux. Follow `CODE_ORGANIZATION.md`. Architecture and crate choices are in `ARCHITECTURE.md`, phases in `ROADMAP.md`, decisions and open issues in `NOTES.md`.

- `crates/ambiton-core`: patches, generators, engine, offline render. No I/O, no UI.
- `crates/ambiton-app`: egui interface, cpal output, preview worker. The package is named `ambiton`.

UI text, docs and code comments are in English.

## Real-time audio rules

These apply to everything reachable from the cpal callback: `fill` in `audio.rs`, `Engine::process`, `Voice::new`, `Voice::next_frame` and every generator.

1. **No heap.** No `Box`, `Vec`, `String`, `format!`, `Arc` creation or final `Arc` drop. This includes freeing memory.
2. **No locks or waiting.** No `Mutex`, `RwLock`, `mpsc`, sleeps or spin loops. Talk to other threads through `rtrb` and atomics only.
3. **No I/O or syscalls.** No files, logging, `println!` or clock reads.
4. **No panics.** No `unwrap` or `expect`, no indexing that input can push out of range, no division by a value that can be zero.
5. **Small stack.** The Windows main thread has 1 MB. Keep large buffers out of values that are moved, and voices below 64 KB.
6. **Bounded work.** Every loop has a fixed upper limit. Commands per block are capped.
7. **Only `Copy`, heap-free data crosses the command queue.** Anything needing allocation is prepared before it is sent.
8. **Flush decaying state with `dsp::flush`.** This covers envelopes, one-pole smoothers, resonators and filter state. Denormals made one sound render about six times slower.
9. **No clicks.** Never let sounds overlap in the mix without headroom. Sounds start and end near zero. Smooth any gain that changes while sounding.
10. **Clamp the output.** `Engine::process` replaces non-finite samples with silence and limits to ±1.
11. **The stream error callback follows the same rules.** It sets an atomic flag and the UI does the reporting.

Rendering for preview or export happens on worker threads, never on the UI or audio thread.

## Sound invariants

- Same patch and sample rate means identical output. All randomness comes from `Patch::seed`.
- Draw random numbers in a fixed order, even for parts that are skipped, so moving a slider does not reshuffle the sound.
- Every slider combination is finite, audible, within ±1 and survives a mono mixdown.
- Constant saturation makes hits sound like game punches. Use `strike::limit`, which only bends peaks.
- No loud sine with a falling pitch: it turns any impact into a kick drum. Use filtered noise for weight, and many inharmonic modes for solid materials.
- Metal, Glass, Car, Truck, Motorbike, Superbike and Rumble were approved by ear. Do not change their output without asking.
- Read macros with `Patch::get`, which sanitizes them.

## Adding a generator

1. Create `src/generators/<name>.rs` with a fixed-size struct offering `new(&Patch, f32)`, `next_frame` and `is_finished`.
2. Add it to `Generator` in `voice.rs`, and its flavours to `Category::variants`.
3. Run the shared checks of `tests/common/mod.rs` on the new category, as `tests/oneshots.rs` does.
4. Tick it off in `ROADMAP.md`.

Sustained generators (Ambience, Engines) offer `tune(&Patch)` instead of `is_finished`, never end by themselves, and are checked by `tests/sustained.rs`. `generators/ambience/wind.rs` is the example. One with a rhythm or slow gusts also needs `fit_loop`, see `generators/motor.rs`. `Param::Decay` is their "Motion" slider.

## Agents

From `spoerkfabian-oss/ClaudeCode_Agents_Coding`, installed in `.claude/`. Change them there and rerun its `install.sh` with this repository's path.

- `planner` plans every non-trivial task before anyone codes. A new generator counts as one.
- One `code-reviewer` pass after each completed change. Its findings are fixed or answered before the push.
- `team-review` (three reviewers) only when the owner asks. `pair-coding` only for very big, difficult tasks or on request.
- Stop after two fix rounds and report what is left, instead of looping.

## Updates

- Every push to `main` publishes release `build-<run number>` through `release.yml`, and installed copies offer it. Only merge what users should get.
- `src/update/`, `release.yml` and `scripts/make-linux-packages.sh` share the asset names, `/opt/ambiton` and `build.txt`, which the Creative Hub reads. Change them together.
- The updater only installs files from this repository's releases whose SHA-256 matches the one GitHub publishes. Keep it that way.

## Build and test checklist

Linux needs `sudo apt install libasound2-dev pkg-config`. Run from the repository root before every commit:

1. [ ] `scripts/check.sh` ends with `ALLGREEN` (on Windows: Git Bash)
2. [ ] After changes to audio or UI: `cargo run` (a debug build, which aborts on any allocation in the callback). Play every variant, retrigger quickly, press Stop mid-sound.
3. [ ] Listen with `cargo run --release` at low volume first. Tests cannot tell whether it sounds good.
4. [ ] CI is green on Linux and Windows.
