# Notes

## Decisions

- 2026-12-22 **Weight is filtered noise, not a falling sine.** The owner heard the first Footstep and Stone as kick drum and retro game punch, and that sine was the cause.
- 2026-12-22 **Solid materials get 14 to 32 inharmonic modes.** With 12 modes and a dominant lowest one, Wood sounded like hollow plastic and Metal like a cowbell.
- 2026-12-22 **Glass is frozen**, and since 2026-12-23 Metal too. The owner approved both by ear.
- 2026-12-22 **A new hit waits until the old one has faded (8 ms).** Overlapping hits exceeded full scale and crackled when a slider changed. 8 ms is too short to notice as delay.
- 2026-12-22 **Self-update works like Musiton's** (owner request): every push to `main` is an update.
- 2026-12-22 **CI uses `actions/checkout` v7.** This repository has SHA-256 commit ids, which v5 and older cannot check out.
- 2026-12-23 **Footstep and Stone got their own models** after tuning failed three times. Research (abstracts and search summaries, not full papers) agrees on the causes:
  - A step is mostly friction noise shaped by the foot's force curve, plus a short knock. The ball of the foot swells, it does not strike. Based on Farnell's three force curves (https://arxiv.org/pdf/2303.02396) and on resonances measured on concrete (https://www.researchgate.net/figure/FFT-of-a-sound-of-footstep-on-a-concrete-floor_fig3_236117174).
  - Stone is mostly the contact itself, well under a millisecond, with resonances of a few milliseconds and quick bounces. The contact force follows van den Doel's FoleyAutomatic (http://www.cs.ubc.ca/~kvdoel/publications/foleyautomatic.pdf).
  - Levels, bounce timing and echo times are our own estimates.
- 2026-12-23 **Footstep and Stone include quiet early echoes** (4 to 30 ms), because dry synthetic hits sound artificial. There is no switch for them yet.
- 2026-12-23 **Noise is scaled to match its level at 48 kHz.** Metal and Glass are unchanged there, but their noise differs slightly from before on devices with other rates.
- 2026-12-23 **Licensed MIT OR Apache-2.0** (owner decision): the same as Musiton, so code can move between the two.
- 2026-12-23 **A whoosh is noise in bands that follow one speed curve.** Vortex tones rise in proportion to the speed and get louder much faster (Strouhal rule), a sword has several tone sources along the blade, and the fly-by computes distance and Doppler shift from a straight path. Based on search summaries of the aeroacoustic models by Selfridge, Moffat and Reiss (https://pearl.plymouth.ac.uk/handle/10026.1/16546, https://napier-repository.worktribe.com/output/3025510/sound-synthesis-of-objects-swinging-through-air-using-physical-models); band frequencies and levels are our own.
- 2026-12-23 **UI pitches are C major pentatonic in 12-TET.** Size shifts by scale notes too, so no slider goes out of tune, and seeds only change the colour. Lengths stay within 30 to 400 ms. Short, gentle error sounds follow https://learn.microsoft.com/en-us/windows/win32/uxguide/vis-sound and https://m2.material.io/design/sound/applying-sound-to-ui.html (search summaries).
- 2026-12-23 **Sci-Fi uses sine FM with limited depth and polyBLEP pulses and saws** (https://mac.kaist.ac.kr/pubs/ValimakiPeknenNam-jasa2012.pdf, search summary). Oversampling was not needed for this.

## Open issues

- Whooshes, UI and Sci-Fi sounds have only been measured, not heard. They need the owner's listening test.
- "Adding a generator" in `CLAUDE.md` still says to copy the checks of `tests/impacts.rs`. They now live in `tests/common/mod.rs`.

- Early echoes should become switchable for games that add their own room.
- Playing the same Footstep repeatedly sounds mechanical, because the seed stays the same until Randomize exists (Phase 2).
- The rebuilt materials need the owner's listening test.
- Losing and reconnecting the audio device is untested on real hardware.

## Known limits

- The dropout counter in the status bar works on Linux only. cpal does not report playback dropouts on Windows.
- The soft clipper is not oversampled, so high Grit on bright materials aliases slightly.
- polyBLEP reduces aliasing but does not remove it; the highest Charge pitches keep a little.
- If the output device disappears, cpal itself may free its error value on the audio thread. Playback has already ended by then.
