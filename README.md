# Ambiton

Procedural sound-design and foley synthesizer for game and film SFX. No samples, everything is synthesized. Windows 10/11 and Linux.

**Status:** Phase 1. The Footsteps / Impacts generator works. Other categories, randomize, WAV export and presets follow, see [ROADMAP.md](ROADMAP.md).

## Run

Install [Rust](https://rustup.rs) 1.95 or newer. On Linux, also run `sudo apt install libasound2-dev pkg-config`.

```
cargo run --release
```

Pick a material, move the sliders, press Space to play.
