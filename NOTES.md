# Notes

## Decisions

- 2026-12-22 **Weight is filtered noise, not a falling sine.** The owner heard the first Footstep and Stone as kick drum and retro game punch, and that sine was the cause.
- 2026-12-22 **Solid materials get 14 to 32 inharmonic modes.** With 12 modes and a dominant lowest one, Wood sounded like hollow plastic and Metal like a cowbell.
- 2026-12-22 **Glass is frozen**, and since 2026-12-23 Metal too. The owner approved both by ear.
- 2026-12-23 **Stone moved mostly above 2 kHz, Footstep became softer and duller.** The owner heard wood on stone, and steps that were too gritty and punchy. Much of that grit was hiss leaking through the thud's shallow filter, so Footstep filters it twice.
- 2026-12-22 **A new hit waits until the old one has faded (8 ms).** Overlapping hits exceeded full scale and crackled when a slider changed. 8 ms is too short to notice as delay.
- 2026-12-22 **Self-update works like Musiton's** (owner request): every push to `main` is an update.
- 2026-12-22 **CI uses `actions/checkout` v7.** This repository has SHA-256 commit ids, which v5 and older cannot check out.
- 2026-12-23 **Noise is scaled to match its level at 48 kHz.** Metal and Glass are unchanged there, but their noise differs slightly from before on devices with other rates.
- 2026-12-23 **Licensed MIT OR Apache-2.0** (owner decision): the same as Musiton, so code can move between the two.

## Open issues

- The rebuilt materials need the owner's listening test.
- Losing and reconnecting the audio device is untested on real hardware.

## Known limits

- The dropout counter in the status bar works on Linux only. cpal does not report playback dropouts on Windows.
- The soft clipper is not oversampled, so high Grit on bright materials aliases slightly.
- If the output device disappears, cpal itself may free its error value on the audio thread. Playback has already ended by then.
