# Ambiton Roadmap

Ambiton generates game and film sound effects procedurally, without samples.
Targets: Windows 10/11 and Linux.

How the code is built: `ARCHITECTURE.md`. Decisions, known limits and open issues: `NOTES.md`.

## Phases

### Phase 1: Core and first generator (this phase)

- [x] Workspace, CI on Linux and Windows, `CLAUDE.md`
- [x] Real-time engine with lock-free commands, voice stealing and choke fades
- [x] Tests that prove zero allocations and that playback equals the offline render
- [x] Footsteps / Impacts generator: Footstep, Wood, Metal, Stone, Glass
- [x] UI: category picker, five macro sliders, Play / Stop, waveform, volume, device reconnect
- [x] Self-update like Musiton's: setup, portable zip, `.deb` and `.rpm`, published on every push to `main`
- [ ] Listening test on real Windows and Linux hardware

### Phase 2: From sound to file

- [x] Randomize button that draws from curated ranges
- [x] WAV export, 16 and 24 bit, stereo or mono
- [x] Batch export of N variations to a folder, with progress, cancel and no silent overwriting
- [x] JSON presets with a version field and validation on load
- [x] Spectrum preview

### Phase 3: One-shot generators

- [x] Whooshes / Swipes
- [x] UI Clicks / Beeps, with pitches snapped to a scale
- [x] Sci-Fi / Lasers, with anti-aliased oscillators

### Phase 4: Sustained generators

- [x] Smoothed live macros and note-off
- [x] Wind / Ambience: Wind, Howl, Rain, Fire, Cave
- [x] Engines / Rumbles: Car, V8, Truck, Motorbike, Superbike, Rumble
- [x] Seamless loop export

This completes the MVP.

### Phase 5: Polish and release

- [x] Undo / redo
- [x] Audio device and buffer size selection
- [x] Remember settings between starts
- [x] Export as Ungine Sound Cue
- [x] Open presets by double-click, with an extension of their own
- [x] Record traces for the Timesaver profiler
- [x] Send them live to Timesaver, built into every release
- [x] A/B compare
- [x] Factory presets (not yet heard by the owner)
- [ ] Factory presets for Engines / Rumbles, once their sound is approved
- [ ] Oversampled saturation
- [x] License: MIT OR Apache-2.0
