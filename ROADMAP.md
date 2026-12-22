# Ambiton Roadmap

Ambiton generates game and film sound effects procedurally, without samples.
Targets: Windows 10/11 and Linux.

## Architecture

```
 UI thread (egui)                                     Audio thread (cpal callback)
 ┌──────────────────────┐   lock-free SPSC queue     ┌──────────────────────────┐
 │ App: edits a Patch   │ ── Play(Patch) / Stop ───▶ │ Engine: 8 voice slots    │
 │                      │ ── atomic volume ────────▶ │  └ Voice → Generator     │
 └───┬──────────────▲───┘ ◀─ atomic "device lost" ── └──────────────────────────┘
     │ Patch        │ waveform
 ┌───▼──────────────┴───┐
 │ Preview worker       │   Offline render of the same Voice code.
 └──────────────────────┘   Phase 2 adds an export worker built the same way.
```

| Crate | Role |
| --- | --- |
| `ambiton-core` | Patches, generators, engine, offline renderer. No I/O and no UI, so it is tested without a sound card. |
| `ambiton` (`crates/ambiton-app`) | egui interface, cpal output, preview worker. |

Decisions:

- **One synthesis path.** Playback, preview and export all run `Voice`. A patch at a given sample rate always gives the same samples.
- **A `Patch` is plain `Copy` data:** category, variant, five macros in 0..1 and a seed. It crosses the queue without allocation, becomes the preset format, and a variation is a new seed plus small macro offsets.
- **Voices are stored inline.** Generators are fixed-size structs behind an enum, so starting or stealing a voice never touches the heap.
- **Triggering chokes the previous sound** with a 5 ms fade, which suits auditioning.
- **Stereo inside, mono on demand.** The two channels are kept mono-compatible, so mono export for 3D-positioned game audio does not cancel.
- **Macros are read at trigger time** in Phases 1 to 3. Sustained sounds in Phase 4 add live, smoothed macros.

## Crates

| Purpose | Crate | Phase | Why |
| --- | --- | --- | --- |
| UI | `eframe` / `egui` (glow backend) | 1 | One portable binary, immediate mode suits live previews. |
| Audio output | `cpal` | 1 | WASAPI and ALSA behind one API. |
| Command queue | `rtrb` | 1 | Wait-free single-producer, single-consumer ring buffer. |
| Allocation guard | `assert_no_alloc` | 1 | Debug builds abort if the callback allocates. No cost in release builds. |
| WAV export | `hound` | 2 | Small writer for 16 and 24 bit. |
| Presets | `serde`, `serde_json` | 2 | Versioned JSON. |
| Spectrum | `realfft` | 2 | Fast FFT for real input, runs on the preview worker. |
| File dialogs | `rfd` | 2 | Native dialogs on both platforms. |

`symphonia` is not used: it only decodes audio, and Ambiton never reads audio files.

## Phases

### Phase 1: Core and first generator (this phase)

- [x] Workspace, CI on Linux and Windows, `CLAUDE.md`
- [x] Real-time engine with lock-free commands, voice stealing and choke fades
- [x] Tests that prove zero allocations and that playback equals the offline render
- [x] Footsteps / Impacts generator: Footstep, Wood, Metal, Stone, Glass
- [x] UI: category picker, five macro sliders, Play / Stop, waveform, volume, device reconnect
- [ ] Listening test on real Windows and Linux hardware

### Phase 2: From sound to file

- [ ] Randomize button that draws from curated ranges per variant
- [ ] WAV export, 16 and 24 bit, stereo or mono
- [ ] Batch export of N variations to a folder, with progress, cancel and no silent overwriting
- [ ] JSON presets with a version field and validation on load
- [ ] Spectrum preview

### Phase 3: One-shot generators

- [ ] Whooshes / Swipes
- [ ] UI Clicks / Beeps, with pitches snapped to a scale
- [ ] Sci-Fi / Lasers, with anti-aliased oscillators

### Phase 4: Sustained generators

- [ ] Smoothed live macros and note-off
- [ ] Wind / Ambience
- [ ] Engines / Rumbles
- [ ] Seamless loop export

This completes the MVP.

### Phase 5: Polish and release

- [ ] Undo / redo, A/B compare, factory presets
- [ ] Audio device and buffer size selection
- [ ] Oversampled saturation
- [ ] Windows and Linux release builds, license

## Known limits

- The soft clipper is not oversampled, so high Grit on bright materials aliases slightly.
- If the output device disappears, cpal itself may free its error value on the audio thread. Playback has already ended by then.
