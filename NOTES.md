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
- 2026-12-23 **Footstep approved at Grit 0.2.** That sound is now the default: the slider is bent so that 0.4 gives it.
- 2026-12-23 **First listening test of the new models.** Footstep: Grit 0.4 was best, but the "dudu" at the start had to go, apart from that it sounded like walking on gravel or snow. The floor resonances are gone and the heel is a faint burst of noise; the friction noise is unchanged at the default Intensity, soft steps are a little louder. Stone: the largest size tested (0.75) was best, but sounded like dragging wood over stone. Its size is now the middle of the slider, there are two clearly weaker re-contacts instead of three bounces, chips fall only above Grit 0.6 and one by one, resonances below 1.5 kHz are weaker and shorter, and the echoes are half as loud. Grit also roughens the contact.
- 2026-12-23 **Footstep and Stone include quiet early echoes** (4 to 30 ms), because dry synthetic hits sound artificial. There is no switch for them yet.
- 2026-12-23 **Noise is scaled to match its level at 48 kHz.** Metal and Glass are unchanged there, but their noise differs slightly from before on devices with other rates.
- 2026-12-23 **Licensed MIT OR Apache-2.0** (owner decision): the same as Musiton, so code can move between the two.

## Open issues

- Early echoes should become switchable for games that add their own room.
- Playing the same Footstep repeatedly sounds mechanical, because Play keeps the seed. Randomize and batch export give natural variation.
- On Linux without a desktop portal and without zenity, file dialogs do not open and nothing explains why. The packages recommend both.
- File dialogs are untested on real Windows and Linux desktops.
- Stone still sounds like wood (second listening test). Compact stones hardly ring in the audible range, so the ringing modes are the likely cause. Prototypes without them await the owner's choice.
- Losing and reconnecting the audio device is untested on real hardware.

## Known limits

- The dropout counter in the status bar works on Linux only. cpal does not report playback dropouts on Windows.
- The soft clipper is not oversampled, so high Grit on bright materials aliases slightly.
- If the output device disappears, cpal itself may free its error value on the audio thread. Playback has already ended by then.
