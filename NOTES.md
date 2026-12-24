# Notes

## Decisions

- 2026-12-22 **Weight is filtered noise, not a falling sine.** The owner heard the first Footstep and Stone as kick drum and retro game punch, and that sine was the cause.
- 2026-12-22 **Solid materials get 14 to 32 inharmonic modes.** With 12 modes and a dominant lowest one, Wood sounded like hollow plastic and Metal like a cowbell.
- 2026-12-22 **Glass is frozen**, and since 2026-12-23 Metal too. The owner approved both by ear.
- 2026-12-22 **A new hit waits until the old one has faded (8 ms).** Overlapping hits exceeded full scale and crackled when a slider changed. 8 ms is too short to notice as delay.
- 2026-12-22 **Self-update works like Musiton's** (owner request): every push to `main` is an update.
- 2026-12-22 **CI uses `actions/checkout` v7.** This repository has SHA-256 commit ids, which v5 and older cannot check out.
- 2026-12-23 **Presets store sounds by name and carry a version.** Files from a newer version are refused with a hint to update. Reordering variants is safe, renaming one breaks old presets.
- 2026-12-23 **Exports never replace files.** They use the next free number instead.
- 2026-12-23 **Footstep and Stone got their own models** after tuning failed three times. Research (abstracts and search summaries, not full papers) agrees on the causes:
  - A step is mostly friction noise shaped by the foot's force curve, plus a short knock. The ball of the foot swells, it does not strike. Based on Farnell's three force curves (https://arxiv.org/pdf/2303.02396) and on resonances measured on concrete (https://www.researchgate.net/figure/FFT-of-a-sound-of-footstep-on-a-concrete-floor_fig3_236117174).
  - Stone is mostly the contact itself, well under a millisecond, with resonances of a few milliseconds and quick bounces. The contact force follows van den Doel's FoleyAutomatic (http://www.cs.ubc.ca/~kvdoel/publications/foleyautomatic.pdf).
  - Levels, bounce timing and echo times are our own estimates.
- 2026-12-24 **Timesaver is built into every release and on by default** (`profiling.rs`, owner decision), with a switch in the settings. It connects to port 47800 on this computer. Without a viewer it cost about 20 ns per audio callback and 0.4 % of one core (measured on the development machine). `--profile <file>` records into a file instead.
  - The audio thread belongs to cpal, so its buffer is prepared before the stream starts, so the recording must begin before that. Switching it on therefore waits for the next start. The buffer is entered in every callback. Measuring reads the clock while recording, the only exception to rule 3 of `CLAUDE.md`.
  - `trace-client` (and `trace-format`, for the tests) comes from the Timesaver repository at a fixed tag; keep both on the same one. Cargo reads it for every build, so that repository must stay public.
- 2026-12-23 **Presets end in `.ambiton`** so that a double-click opens them (owner decision). `ambiton <file>` opens a preset at start. The content is the same JSON as before, and `.json` presets still load.
- 2026-12-23 **Ungine Sound Cues** (`sound_cue.rs`) follow `engine/src/Audio/SoundCue.cpp` of Ungine at `cd14685`; its own loader read an exported cue correctly. The owner asked for a configurable template only if the format was unknown, so there is none. Mapping:
  - `variants`: file name relative to the cue, weight, volume and pitch 1. Weights are meant to be changed in Ungine.
  - `volumeMin` to `volumeMax`: 1 minus "Random volume" to 1, so nothing gets louder than exported.
  - `pitchMin` to `pitchMax`: 1 minus and plus "Random pitch".
  - `priority` and `maxInstances`: "Priority" and "At once". Loops get at least 192 and no limit, because Ungine does not restart one that had to give way. `noRepeat` is always true, `limitMode` always `steal`.
  - After Cancel or an error, the sounds of this export are deleted again. Loose WAV files stay.
- 2026-12-24 **Flat look shared with Musiton, but with Ambiton's own warm accent** (owner decision). Grays, spacing and the font Inter follow Musiton's `look.rs`. Every package must ship `LICENSE-INTER`.
- 2026-12-23 **`build.txt` lies next to the program** in every kind of install and holds only the build number (owner decision). The Creative Hub reads it.
- 2026-12-23 **All sounds are approved**, ambiences included (engines: see their own entries). An earlier set of engines (Car, Truck, Electric, Spaceship, Rumble) failed the owner's listening test and was dropped. Do not change how they sound without asking the owner.
- 2026-12-23 **A missing output device is an error, not a silent switch** to another one. The settings stay usable to pick a new one.
- 2026-12-23 **Stone no longer rings.** The owner heard wood twice. Colliding stones radiate mostly as rigid bodies, at about 4 kHz for 19 mm and 1 kHz for 75 mm spheres (Jonys 1976, as cited in https://hess.copernicus.org/articles/22/767/2018/, read as a search summary). That compact stones ring only above hearing is our own estimate. From prototypes the owner chose the flint, a little lower (Stone), and the soft one with chips (Rubble).
- 2026-12-23 **Whooshes after the first listening test.** Swipe and Heavy are approved, do not change them. Sword sounded like a stick, so it lost its low bands and gained singing steel. Fly-by was too gritty: narrow noise bands flutter by themselves, so they are wide now.
- 2026-12-23 **Footstep approved at Grit 0.2.** That sound is now the default: the slider is bent so that 0.4 gives it.
- 2026-12-23 **First listening test of the new models.** Footstep: Grit 0.4 was best, but the "dudu" at the start had to go, apart from that it sounded like walking on gravel or snow. The floor resonances are gone and the heel is a faint burst of noise; the friction noise is unchanged at the default Intensity, soft steps are a little louder. Stone: the largest size tested (0.75) was best, but sounded like dragging wood over stone. Its size is now the middle of the slider, there are two clearly weaker re-contacts instead of three bounces, chips fall only above Grit 0.6 and one by one, resonances below 1.5 kHz are weaker and shorter, and the echoes are half as loud. Grit also roughens the contact.
- 2026-12-23 **Footstep and Stone include quiet early echoes** (4 to 30 ms), because dry synthetic hits sound artificial. There is no switch for them yet.
- 2026-12-23 **Noise is scaled to match its level at 48 kHz.** Metal and Glass are unchanged there, but their noise differs slightly from before on devices with other rates.
- 2026-12-23 **Licensed MIT OR Apache-2.0** (owner decision): the same as Musiton, so code can move between the two.
- 2026-12-23 **A whoosh is noise in bands that follow one speed curve.** Vortex tones rise in proportion to the speed and get louder much faster (Strouhal rule), a sword has several tone sources along the blade, and the fly-by computes distance and Doppler shift from a straight path. Based on search summaries of the aeroacoustic models by Selfridge, Moffat and Reiss (https://pearl.plymouth.ac.uk/handle/10026.1/16546, https://napier-repository.worktribe.com/output/3025510/sound-synthesis-of-objects-swinging-through-air-using-physical-models); band frequencies and levels are our own.
- 2026-12-23 **UI pitches are C major pentatonic in 12-TET.** Size shifts by scale notes too, so no slider goes out of tune, and seeds only change the colour. Lengths stay within 30 to 400 ms. Short, gentle error sounds follow https://learn.microsoft.com/en-us/windows/win32/uxguide/vis-sound and https://m2.material.io/design/sound/applying-sound-to-ui.html (search summaries).
- 2026-12-23 **Sci-Fi uses sine FM with limited depth and polyBLEP pulses and saws** (https://mac.kaist.ac.kr/pubs/ValimakiPeknenNam-jasa2012.pdf, search summary). Oversampling was not needed for this.
- 2026-12-23 **An engine is a train of pressure pulses, not a sum of sines.** Each cylinder fires once per two turns into a pipe that reflects the pulse, with noise that follows the pressure. Sources:
  - Read in full: Doerfler and Wyse 2026, pulses, turbulence noise and feedback pipes (https://arxiv.org/abs/2603.09391), and their harmonic-plus-noise synthesizer (https://arxiv.org/abs/2603.07584).
  - Read in part: SonoDyno (https://arxiv.org/abs/2611.06262). Equal pulses give only the firing order and its multiples, differences between cylinders fill the half orders, and load adds mostly high frequencies.
  - Read as source code: https://github.com/DasEtwas/enginesound, which follows Baldan et al. 2015 (https://doi.org/10.1109/SIVE.2015.7361287). No code was copied.
  - Read in full later: Baldan et al. 2015. Their engine also lacked highs. It adds intake, block and a silencer of several reflecting pipes, as ours now does.
  - Read in part: https://arxiv.org/abs/2606.21521. Listeners rated harmonics alone at 35 of 100 for realism, with noise bands 61 to 71, recordings 61 to 76.
  - Read: https://nvhlab.com/learn/noise-sources/exhaust-orifice-noise. Above about 500 Hz the rushing gas is louder than the firing tones. Its power grows with about the 4.5th power of its speed. We use far less, or full throttle would only hiss.
  - Firing distances are those of common engines: cross-plane V8, V4 motorbike, even fours and sixes. Pipe lengths, pulse times, knock and levels are our own estimates, tuned by measured spectra.
- 2026-12-23 **What leaves the pipe is the change of pressure.** Without that high-pass the engines were a dull hum on the firing tone.
- 2026-12-23 **Rumble is low noise with swells, random lumps and light saturation.** The "Rumbler" of https://arxiv.org/abs/2204.08026 (read in part) also shapes low-passed noise by slow gain changes. The overtones from saturation are for small speakers.
- 2026-12-23 **Loops of engines hold whole cycles.** The speed is rounded to fit, by at most half a cycle over the whole file, its drift returns to its start, and equal parts are blended at equal level.
- 2026-12-23 **Engines and Rumble share one loudness, -20 LUFS at default sliders, by a fixed gain each.** The owner heard Rumble as much too loud. An automatic level would pump and flatten Intensity.
- 2026-12-23 **Engines got rushing gas, intake, a ringing block and a silencer with two chambers.** The owner heard the first version as fake and the Motorbike as terrible. Measured, it had almost nothing above 1 kHz, and the Motorbike fell nearly silent between shots.
- 2026-12-23 **Car, Truck, Motorbike, Superbike and Rumble were approved by ear.** Do not change their output without asking. The Motorbike is a V4, which the owner chose as a mixture of a V-twin and an inline four.
- 2026-12-23 **V8 and Truck got softer pulses, less knock and fewer weak combustions.** The owner heard a building site in the V8 and found the Truck odd. The V8 also jumped between left and right, because each side had its own ear.
- 2026-12-23 **Superbike is modelled on a BMW S 1000 RR** (owner request): even firing, crankshaft with 180 degrees, up to 14,200 turns, four into two into one, and a flap in the exhaust that opens with the speed (https://www.press.bmwgroup.com, https://en.wikipedia.org/wiki/BMW_S1000RR, read as search summaries). Lengths and levels are our own estimates.
- 2026-12-23 **V8 revs to about 7,000 turns** (owner request). Its default speed rises only a little, because the burble that the owner liked blurs into a hum at higher speeds.
- 2026-12-23 **V8 with weaker echoes in its pipes** (0.6 to 0.4, silencer 0.4 to 0.3). The firing tone ran through peaks and notches of the pipes, so revving up made it up to 6 dB quieter. Correcting the gain by calculation was tried and made low speeds worse. The Superbike has a similar jump, from Pitch 0.75 to 0.9, but was approved by ear, so it stays until the owner decides.
- 2026-12-23 **The engines of build 14 are replaced** (owner decision). They were the first version, from before the owner's listening tests.
- 2026-12-23 **Wind is the calmer of two versions** (owner decision after comparing both). Its gusts are slow waves and swell by a factor, because an earlier hard floor in every lull sounded chopped. It lies at -26 LUFS, below the engines. Exported loops hold whole gusts: the slowest lasts 20 s, so 4 s loops of different seeds differed by up to 9 dB. The Wind of build 14 is gone.
- 2026-12-23 **Ambiences are wide noise, slow random curves and single events.** The owner dislikes gritty flutter, hard onsets and wooden resonances, so beds use wide bands, level changes come from curves below a few hertz, and every drop or crackle swells in. The curves (`Wander`) never repeat and start at rest, so a sound opens calmly. Events come from their own random streams with a fixed number of draws, so sliders do not reshuffle them. Sources, mostly read as search summaries, with our own values throughout:
  - Rain and wind built from noise, gusts and single drop impulses, as in Farnell's Designing Sound practicals (https://mitp-content-server.mit.edu/books/content/sectbyfn/books_pres_0/8375/designing_sound.zip/practical15.html, practical18.html).
  - Water drops as bubbles whose pitch rises while they fade, after van den Doel's liquid sounds, summarized in https://gamma.cs.unc.edu/SoundingLiquids/soundingliquids.pdf.
  - Howl pitch follows the wind speed, as vortex tones do (Strouhal rule, https://napier-repository.worktribe.com/output/3006170/physically-derived-synthesis-model-of-an-aeolian-tone). Each gap is a sine plus a noise band, because the sine alone sounded synthetic on paper and a narrow band alone flutters.
  - The cave's echoes are a small feedback delay network running near 12 kHz, so a voice stays well below 64 KB at any sample rate.

## Open issues

- The V8 with weaker echoes needs the owner's listening test. It still gets about 5 dB quieter between Pitch 0.6 and 0.9.
- Wind is about 7 dB quieter than Howl, Rain and Fire at default sliders. The owner decides whether they should match.
- Howl varies by 10 to 20 dB with its gusts, so a short exported loop may catch a lull or a surge.
- Early echoes should become switchable for games that add their own room.
- Playing the same Footstep repeatedly sounds mechanical, because Play keeps the seed. Randomize and batch export give natural variation.
- On Linux without a desktop portal and without zenity, file dialogs do not open and nothing explains why. The packages recommend both.
- File dialogs are untested on real Windows and Linux desktops.
- Choosing another output device and buffer size is untested on real hardware.
- Losing and reconnecting the audio device is untested on real hardware.

## Known limits

- Removing Ambiton on Windows leaves the `.ambiton` file type registered: the uninstaller template of cargo-packager 0.11.8 looks for a field that does not exist.
- Every double-click on a preset opens another window. All windows share their settings, the last one closed wins. The Windows setup closes all of them during an update, which can cut off an export.
- Very short loops of slow engines change their speed noticeably, a slow Truck in a 1 s loop by up to 14 %.
- Wind loops of 1 or 2 s pump, because their slowest gust has to fit in. From 4 s on they are calm.
- Above 192 kHz, the exhaust pipes of large engines are cut short and sound smaller.
- The dropout counter in the status bar works on Linux only. cpal does not report playback dropouts on Windows.
- The soft clipper is not oversampled, so high Grit on bright materials aliases slightly.
- polyBLEP reduces aliasing but does not remove it; the highest Charge pitches keep a little.
- If the output device disappears, cpal itself may free its error value on the audio thread. Playback has already ended by then.
