# Ambiton Architecture

```
 UI thread (egui)                                     Audio thread (cpal callback)
 ┌──────────────────────┐   lock-free SPSC queue     ┌──────────────────────────┐
 │ App: edits a Patch   │ ── Play / Tune / Stop ────▶ │ Engine: 8 voice slots    │
 │                      │ ── atomic volume ────────▶ │  └ Voice → Generator     │
 └───┬──────────────▲───┘ ◀─ atomic "device lost" ── └──────────────────────────┘
     │ Patch        │ waveform, spectrum
 ┌───▼──────────────┴───┐
 │ Preview worker       │   Offline render of the same Voice code.
 └──────────────────────┘
```

Each export runs on its own worker thread, and so does each open file dialog.

| Crate | Role |
| --- | --- |
| `ambiton-core` | Patches, generators, engine, offline renderer. No I/O and no UI, so it is tested without a sound card. |
| `ambiton` (`crates/ambiton-app`) | egui interface, cpal output, preview worker, export, file dialogs, self-update. |

## Principles

- **One synthesis path.** Playback, preview and export all run `Voice`. A patch at a given sample rate always gives the same samples.
- **A `Patch` is plain `Copy` data:** category, variant, five macros in 0..1 and a seed. It crosses the queue without allocation, is stored in presets by name, and a variation is a new seed plus small macro offsets.
- **Voices are allocated once.** Generators are fixed-size structs behind an enum in a buffer created with the engine, so starting or stealing a voice overwrites a slot and never touches the heap.
- **Triggering chokes the previous sound.** It fades out within 8 ms and the new one starts after that. Overlapping them would exceed full scale and crackle.
- **Stereo inside, mono on demand.** The two channels are kept mono-compatible, so mono export for 3D-positioned game audio does not cancel.
- **One-shots read the macros once, sustained sounds follow them.** A category is one or the other (`Category::is_sustained`). `Voice` smooths the sliders of a sustained sound and hands them to `tune` every 32 samples. It also fades the sound in, and the engine lets it die away after Stop.
- **Files of sustained sounds are seamless loops.** What would follow the end is blended into the start (`render_loop`). Engines bend their speed a little for this, so that whole cycles fit into the file, and Wind fits whole gusts in the same way.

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
| Self-update | `ureq`, `sha2`, `zip`, `serde_json` | 1 | Fetch, verify and unpack releases. |
| File dialogs | `rfd` | 2 | Native dialogs on both platforms. |

`symphonia` is not used: it only decodes audio, and Ambiton never reads audio files.

## Layers

Dependencies point one way, from bottom to top:

| Layer | Where |
| --- | --- |
| Core | `ambiton-core`: `dsp`, `strike` (contacts, resonating bodies, echoes), `generators` |
| Model | `ambiton-core`: `patch`, `voice`, `engine`, `render`, `spectrum`, `variation`, `preset`, `factory` |
| Services | `ambiton-app`: `audio`, `preview`, `export`, `sound_cue`, `dialogs`, `history`, `compare`, `settings`, `args`, `profiling`, `update` |
| Interface and app | `ambiton-app`: `app`, `look`, `drawing`, `settings_window`, `export_window`, `presets`, `main` |

`generators` reads its macros from `patch`, which itself depends on nothing.
