//! The real-time mixer. [`Engine`] lives on the audio thread and [`Controller`]
//! on the UI thread. They share a lock-free queue and a few atomics.

use crate::patch::{PARAM_COUNT, Patch};
use crate::voice::Voice;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

const VOICES: usize = 8;
const QUEUE_CAPACITY: usize = 64;
/// Bounds the work a single callback spends on commands.
const MAX_COMMANDS_PER_BLOCK: usize = 8;
const CHOKE_SECONDS: f32 = 0.008;
/// How long a sustained sound takes to die away after Stop.
const RELEASE_SECONDS: f32 = 0.35;
const VOLUME_SMOOTH_SECONDS: f32 = 0.01;

#[derive(Clone, Copy, Debug)]
enum Command {
    Play(Patch),
    Tune([f32; PARAM_COUNT]),
    Stop,
}

struct Slot {
    voice: Voice,
    /// Samples of silence before the voice starts, while older ones fade out.
    /// Overlapping them instead would exceed full scale and crackle.
    delay: u32,
    gain: f32,
    /// Subtracted from `gain` every sample. Non-zero once the voice is choked.
    fade: f32,
}

pub struct Engine {
    sample_rate: f32,
    commands: rtrb::Consumer<Command>,
    volume_target: Arc<AtomicU32>,
    volume: f32,
    volume_coef: f32,
    /// On the heap, allocated once in [`engine`]: voices are too large for the
    /// 1 MB stack of the Windows main thread, where the engine is created.
    slots: Box<[Slot]>,
}

pub struct Controller {
    commands: rtrb::Producer<Command>,
    volume_target: Arc<AtomicU32>,
}

pub fn engine(sample_rate: f32, volume: f32) -> (Controller, Engine) {
    let (tx, rx) = rtrb::RingBuffer::new(QUEUE_CAPACITY);
    let volume_target = Arc::new(AtomicU32::new(volume.to_bits()));
    let engine = Engine {
        sample_rate,
        commands: rx,
        volume_target: Arc::clone(&volume_target),
        volume,
        volume_coef: 1.0 - (-1.0 / (VOLUME_SMOOTH_SECONDS * sample_rate)).exp(),
        slots: (0..VOICES)
            .map(|_| Slot {
                voice: Voice::silent(),
                delay: 0,
                gain: 0.0,
                fade: 0.0,
            })
            .collect(),
    };
    let controller = Controller {
        commands: tx,
        volume_target,
    };
    (controller, engine)
}

impl Controller {
    /// Starts `patch` and chokes whatever is playing. Returns false if the
    /// queue is full, which means that the audio thread is not running.
    pub fn play(&mut self, patch: Patch) -> bool {
        self.commands.push(Command::Play(patch)).is_ok()
    }

    /// Moves the sliders of the sustained sound that is playing.
    pub fn tune(&mut self, params: [f32; PARAM_COUNT]) -> bool {
        self.commands.push(Command::Tune(params)).is_ok()
    }

    /// One-shots end at once, sustained sounds die away.
    pub fn stop(&mut self) -> bool {
        self.commands.push(Command::Stop).is_ok()
    }

    pub fn set_volume(&self, volume: f32) {
        self.volume_target
            .store(volume.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }
}

impl Engine {
    /// Fills `out` with the next frames. Never allocates, locks or blocks.
    pub fn process(&mut self, out: &mut [[f32; 2]]) {
        for _ in 0..MAX_COMMANDS_PER_BLOCK {
            match self.commands.pop() {
                Ok(Command::Play(patch)) => self.start(&patch),
                Ok(Command::Tune(params)) => self.tune(params),
                Ok(Command::Stop) => {
                    self.fade_all(RELEASE_SECONDS);
                }
                Err(_) => break,
            }
        }

        out.fill([0.0; 2]);
        for slot in &mut self.slots {
            for frame in out.iter_mut() {
                if slot.gain <= 0.0 || slot.voice.is_finished() {
                    slot.gain = 0.0;
                    break;
                }
                if slot.delay > 0 {
                    slot.delay -= 1;
                    continue;
                }
                let [l, r] = slot.voice.next_frame();
                // Smoothstep: a straight fade has corners that can be heard.
                let gain = slot.gain * slot.gain * (3.0 - 2.0 * slot.gain);
                frame[0] += l * gain;
                frame[1] += r * gain;
                slot.gain -= slot.fade;
            }
        }

        let target = f32::from_bits(self.volume_target.load(Ordering::Relaxed));
        for frame in out {
            self.volume += self.volume_coef * (target - self.volume);
            for sample in frame {
                let v = *sample * self.volume;
                // Last line of defence for ears and speakers.
                *sample = if v.is_finite() {
                    v.clamp(-1.0, 1.0)
                } else {
                    0.0
                };
            }
        }
    }

    fn start(&mut self, patch: &Patch) {
        let audible = self.fade_all(CHOKE_SECONDS);
        // Prefer a free slot, otherwise steal the one that has faded furthest.
        let mut best = 0;
        for i in 1..VOICES {
            if self.slots[i].gain < self.slots[best].gain {
                best = i;
            }
        }
        self.slots[best] = Slot {
            voice: Voice::new(patch, self.sample_rate),
            delay: if audible {
                (CHOKE_SECONDS * self.sample_rate) as u32 + 1
            } else {
                0
            },
            gain: 1.0,
            fade: 0.0,
        };
    }

    fn tune(&mut self, params: [f32; PARAM_COUNT]) {
        for slot in self.slots.iter_mut() {
            // A sound that fades out keeps its last colour.
            if slot.gain > 0.0 && slot.fade == 0.0 {
                slot.voice.tune(params);
            }
        }
    }

    /// Fades out everything and drops voices that have not started yet.
    /// `sustained_seconds` is for sustained sounds, all others stop at once.
    /// Returns whether anything can still be heard.
    fn fade_all(&mut self, sustained_seconds: f32) -> bool {
        let mut audible = false;
        for slot in &mut self.slots {
            if slot.delay > 0 || slot.voice.is_finished() {
                slot.gain = 0.0;
            }
            let seconds = if slot.voice.is_sustained() {
                sustained_seconds
            } else {
                CHOKE_SECONDS
            };
            // Never slows down a fade that is already under way.
            slot.fade = slot.fade.max(1.0 / (seconds * self.sample_rate));
            audible |= slot.gain > 0.0;
        }
        audible
    }
}
