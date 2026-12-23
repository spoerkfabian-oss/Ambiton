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
- 2026-12-23 **All one-shot sounds are approved** (Impacts, Whooshes, UI, Sci-Fi). Do not change how they sound without asking the owner.
- 2026-12-23 **A missing output device is an error, not a silent switch** to another one. Audio settings stays usable to pick a new one.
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
  - Firing distances are those of common engines: cross-plane V8, 45 degree V-twin, even fours and sixes. Pipe lengths, pulse times, knock and levels are our own estimates, tuned by measured spectra.
- 2026-12-23 **What leaves the pipe is the change of pressure.** Without that high-pass the engines were a dull hum on the firing tone.
- 2026-12-23 **Rumble is low noise with swells, random lumps and light saturation.** The "Rumbler" of https://arxiv.org/abs/2204.08026 (read in part) also shapes low-passed noise by slow gain changes. The overtones from saturation are for small speakers.
- 2026-12-23 **Loops of engines hold whole cycles.** The speed is rounded to fit, by at most half a cycle over the whole file, its drift returns to its start, and equal parts are blended at equal level.
- 2026-12-23 **Engines and Rumble share one loudness, -20 LUFS at default sliders, and Wind lies at -26, by a fixed gain each.** The owner heard Wind and Rumble as much too loud; they were 12 and 7 dB above the engines. An automatic level would pump and flatten Intensity.
- 2026-12-23 **Engines got rushing gas, intake, a ringing block and a silencer with two chambers.** The owner heard the first version as fake and the Motorbike as terrible. Measured, it had almost nothing above 1 kHz, and the Motorbike fell nearly silent between shots.
- 2026-12-23 **Car, Truck, Motorbike, Superbike and Rumble were approved by ear.** Do not change their output without asking. The Motorbike is a V4, which the owner chose as a mixture of a V-twin and an inline four.
- 2026-12-23 **V8 and Truck got softer pulses, less knock and fewer weak combustions.** The owner heard a building site in the V8 and found the Truck odd. The V8 also jumped between left and right, because each side had its own ear.
- 2026-12-23 **Superbike is modelled on a BMW S 1000 RR** (owner request): even firing, crankshaft with 180 degrees, up to 14,200 turns, four into two into one, and a flap in the exhaust that opens with the speed (https://www.press.bmwgroup.com, https://en.wikipedia.org/wiki/BMW_S1000RR, read as search summaries). Lengths and levels are our own estimates.
- 2026-12-23 **V8 revs to about 7,000 turns** (owner request). Its default speed rises only a little, because the burble that the owner liked blurs into a hum at higher speeds.
- 2026-12-23 **Gusts of Wind are slower and swell by a factor.** The old speed ran into a hard floor in every lull, which sounded chopped.
- 2026-12-23 **Ungine Sound Cues follow the engine's own code** (`engine/src/Audio/SoundCue.cpp`, `docs/audio.md`, commit `cd14685` of Ungine). The owner wanted an adjustable JSON template only if the format was unknown, so there is none. If Ungine changes the format, change `cue.rs` and its test.

  | Field | What Ambiton writes |
  | --- | --- |
  | `version` | 1 |
  | `variants[].sound` | File name next to the cue. Ungine reads paths from the folder of the cue, not from the project, so `Content/...` would not be found. |
  | `variants[].weight` | 1.5 for the original sound, 1 for the others |
  | `variants[].volume`, `.pitch` | 1 |
  | `volumeMin` to `volumeMax`, `pitchMin` to `pitchMax` | Impacts and Whooshes 0.85 to 1 and 0.94 to 1.06, Sci-Fi 0.9 to 1 and 0.97 to 1.03, UI 0.95 to 1 and 0.995 to 1.005, loops always 1. Our own estimates. |
  | `noRepeat` | true |
  | `priority` | 64, 128 or 192. 128 is Ungine's default. Always 192 for loops, for the same reason as below. |
  | `maxInstances` | 0 to 32, 0 for any number. Always 0 for loops, because one that is cut off does not come back. |
  | `limitMode` | `steal` |

- 2026-12-23 **A cue is written completely or not at all.** It comes last and lists only files that exist. After Cancel or an error, the sounds of this export are removed. An existing cue is never replaced. UI variations keep Pitch and Size, or they would land on other notes.
- 2026-12-23 **`build.txt` next to the program holds only the build number**, in every kind of package. The owner's launcher (Creative-Hub, a project of its own) reads it to see whether an update is due. Ambiton itself uses the number compiled into it. Copies installed earlier do not have the file until their next update.
- 2026-12-23 **V8 with weaker echoes in its pipes** (0.6 to 0.4, silencer 0.4 to 0.3). The firing tone ran through peaks and notches of the pipes, so revving up made it up to 6 dB quieter. Correcting the gain by calculation was tried and made low speeds worse. The Superbike has a similar jump, from Pitch 0.75 to 0.9, but was approved by ear, so it stays until the owner decides.
- 2026-12-23 **Exported Wind loops hold whole gusts.** The slowest gust lasts 20 s, so 4 s loops of different seeds differed by up to 9 dB.

## Open issues

- Nobody has opened an exported cue in Ungine yet. Try 16 and 24 bit, and judge the pitch and volume ranges by ear.
- The faster V8 and the smoother Wind need the owner's next listening test.

- Whooshes, UI and Sci-Fi sounds have only been measured, not heard. They need the owner's listening test.

- Early echoes should become switchable for games that add their own room.
- Playing the same Footstep repeatedly sounds mechanical, because Play keeps the seed. Randomize and batch export give natural variation.
- On Linux without a desktop portal and without zenity, file dialogs do not open and nothing explains why. The packages recommend both.
- File dialogs are untested on real Windows and Linux desktops.
- Choosing another output device and buffer size is untested on real hardware.
- Losing and reconnecting the audio device is untested on real hardware.

## Known limits

- Very short loops of slow engines change their speed noticeably, a slow Truck in a 1 s loop by about 7 %.
- Above 192 kHz, the exhaust pipes of large engines are cut short and sound smaller.
- The dropout counter in the status bar works on Linux only. cpal does not report playback dropouts on Windows.
- The soft clipper is not oversampled, so high Grit on bright materials aliases slightly.
- polyBLEP reduces aliasing but does not remove it; the highest Charge pitches keep a little.
- If the output device disappears, cpal itself may free its error value on the audio thread. Playback has already ended by then.
