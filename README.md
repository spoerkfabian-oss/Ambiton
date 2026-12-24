# Ambiton

Procedural sound-design and foley synthesizer for game and film SFX. No samples, everything is synthesized. Windows 10/11 and Linux.

**Status:** Footsteps / Impacts, Whooshes, UI sounds, Sci-Fi / Lasers, Wind / Ambience and Engines / Rumbles work, with randomize, WAV and batch export, and presets. What is next: [ROADMAP.md](ROADMAP.md).

## Install

Every change on `main` is published under [Releases](https://github.com/spoerkfabian-oss/Ambiton/releases):

- **Windows:** `Ambiton-setup.exe`, or `Ambiton-portable.zip` to run without installing.
- **Zorin, Ubuntu, Mint, Debian:** `sudo apt install ./Ambiton-linux-amd64.deb`
- **Fedora:** `sudo dnf install ./Ambiton-linux-x86_64.rpm`
- **Other Linux:** unpack `Ambiton-linux-x86_64.tar.gz` and start `Ambiton/ambiton`. This copy does not update itself.

The setup and the Linux packages add Ambiton to the start menu.

**Updates:** installed copies ask GitHub for a newer build at every start. "Download update" fetches and verifies it, "Restart and update" installs it and starts Ambiton again. Linux asks for your password. "Check for updates" in the status bar does the same on demand. Copies you build yourself never check on their own.

## Build from source

Install Rust with [rustup](https://rustup.rs). It fetches the pinned version by itself. On Linux, also run `sudo apt install libasound2-dev pkg-config`.

```
cargo run --release
```

## Use

- Pick a sound, move the sliders. **Space** plays it.
- **Randomize** (R) gives a new sound of the same kind, **Undo** and **Redo** (Ctrl+Z, Ctrl+Y) go back and forth.
- **Wind / Ambience** and **Engines / Rumbles** play until you press Space again, and follow the sliders while they play. They are exported as seamless loops.
- For engines, Pitch is the speed, Intensity the load, Size the size of the engine and Motion how unevenly it runs. For Rumble, Motion sets the swells.
- **Export** writes the current sound, or up to 500 variations of it, in 16 or 24 bit, stereo or mono. Existing files are never replaced.
- **Export as Ungine Sound Cue** writes variations and a `.ucue` file into a folder inside `Content` of an Ungine project. The game then plays one of them at random, with slightly different volume and pitch.
- **Ready-made** offers finished sounds for each category except Engines / Rumbles.
- **Compare** keeps two sounds, A and B. Press C to switch between them. Each has its own undo history.
- **Presets** are small `.ambiton` files you can share. After installing with the setup or a Linux package, a double-click opens them. Older `.json` presets still load.

### Install your own build

On Zorin, Ubuntu, Mint and Debian, this puts it into the start menu:

```
cargo build --release
scripts/make-linux-packages.sh 0
sudo apt install ./target/packages/Ambiton-linux-amd64.deb
```

## Find stutters with Timesaver

Open [Timesaver](https://github.com/spoerkfabian-oss/Timesaver) on the same computer and wait there for a live connection. While both are open, Ambiton sends it how long audio blocks, window frames, previews and exports take. Nothing leaves the computer, and nothing is recorded while Timesaver is closed.

This is on from the start. Turn it off with "Let Timesaver measure Ambiton" in the settings.

To record into a file instead, start Ambiton with `ambiton --profile ambiton.trace`, use it, and close it. The window only redraws when something changes, so long gaps between frames are normal.

## License

Ambiton is licensed under either [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option. The built-in font Inter is under the [SIL Open Font License](LICENSE-INTER).

Sounds you make with Ambiton are yours. Use them however you like, including commercially, with no credit required.

Contributions you submit for inclusion are licensed the same way, without additional terms.
