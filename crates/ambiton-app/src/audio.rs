//! Connects the core engine to the default output device.

use ambiton_core::engine::{Controller, Engine, engine};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, FromSample, SampleFormat, SizedSample};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

/// Frames mixed at a time. The buffer lives inside the callback closure.
const BLOCK: usize = 128;

/// Set by the stream's error callback, read by the UI.
#[derive(Default)]
struct Health {
    lost: AtomicBool,
    dropouts: AtomicU32,
}

pub struct Audio {
    pub controller: Controller,
    pub description: String,
    health: Arc<Health>,
    /// Dropping the stream stops playback.
    _stream: cpal::Stream,
}

impl Audio {
    pub fn open(volume: f32) -> Result<Self, String> {
        let device = cpal::default_host()
            .default_output_device()
            .ok_or("No audio output device found")?;
        let supported = device.default_output_config().map_err(|e| e.to_string())?;
        let format = supported.sample_format();
        let config: cpal::StreamConfig = supported.into();

        let (controller, engine) = engine(config.sample_rate as f32, volume);
        let health = Arc::new(Health::default());
        let build = match format {
            SampleFormat::F32 => build::<f32>,
            SampleFormat::F64 => build::<f64>,
            SampleFormat::I8 => build::<i8>,
            SampleFormat::I16 => build::<i16>,
            SampleFormat::I24 => build::<cpal::I24>,
            SampleFormat::I32 => build::<i32>,
            SampleFormat::U8 => build::<u8>,
            SampleFormat::U16 => build::<u16>,
            SampleFormat::U32 => build::<u32>,
            other => return Err(format!("Unsupported sample format {other}")),
        };
        let stream =
            build(&device, config, engine, Arc::clone(&health)).map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;

        Ok(Self {
            controller,
            description: format!("{} Hz, {} ch", config.sample_rate, config.channels),
            health,
            _stream: stream,
        })
    }

    /// True once the device has gone away and the stream must be reopened.
    pub fn is_lost(&self) -> bool {
        self.health.lost.load(Ordering::Relaxed)
    }

    /// How often the device ran out of samples, each time an audible crackle.
    /// Linux only: cpal does not report this for playback on Windows.
    pub fn dropouts(&self) -> u32 {
        self.health.dropouts.load(Ordering::Relaxed)
    }
}

fn build<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    mut engine: Engine,
    health: Arc<Health>,
) -> Result<cpal::Stream, cpal::Error> {
    let channels = usize::from(config.channels);
    let mut block = [[0.0_f32; 2]; BLOCK];
    device.build_output_stream(
        config,
        move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
            assert_no_alloc::assert_no_alloc(|| fill(data, channels, &mut engine, &mut block));
        },
        // May run on the audio thread: touch atomics only, never log or lock.
        move |err: cpal::Error| match err.kind() {
            ErrorKind::Xrun => {
                health.dropouts.fetch_add(1, Ordering::Relaxed);
            }
            ErrorKind::DeviceChanged | ErrorKind::RealtimeDenied => {}
            _ => health.lost.store(true, Ordering::Relaxed),
        },
        None,
    )
}

/// Runs on the audio thread.
fn fill<T: SizedSample + FromSample<f32>>(
    data: &mut [T],
    channels: usize,
    engine: &mut Engine,
    block: &mut [[f32; 2]; BLOCK],
) {
    for chunk in data.chunks_mut(BLOCK * channels) {
        let frames = &mut block[..chunk.len() / channels];
        engine.process(frames);
        for (out, &[left, right]) in chunk.chunks_exact_mut(channels).zip(frames.iter()) {
            match out {
                [mono] => *mono = T::from_sample(0.5 * (left + right)),
                [l, r, rest @ ..] => {
                    *l = T::from_sample(left);
                    *r = T::from_sample(right);
                    rest.fill(T::EQUILIBRIUM);
                }
                [] => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ambiton_core::patch::Patch;

    fn filled<T: SizedSample + FromSample<f32>>(channels: usize, frames: usize) -> Vec<T> {
        let (mut controller, mut engine) = engine(48_000.0, 1.0);
        controller.play(Patch::default());
        let mut data = vec![T::EQUILIBRIUM; channels * frames];
        fill(&mut data, channels, &mut engine, &mut [[0.0; 2]; BLOCK]);
        data
    }

    #[test]
    fn channel_layouts_agree() {
        let stereo = filled::<f32>(2, 1_000);
        let mono = filled::<f32>(1, 1_000);
        let surround = filled::<f32>(6, 1_000);
        assert!(stereo.iter().any(|v| v.abs() > 0.1));
        for i in 0..1_000 {
            let (l, r) = (stereo[i * 2], stereo[i * 2 + 1]);
            assert_eq!(mono[i], 0.5 * (l + r));
            assert_eq!(surround[i * 6..i * 6 + 6], [l, r, 0.0, 0.0, 0.0, 0.0]);
        }
    }

    #[test]
    fn unsigned_silence_is_centred() {
        assert!(
            filled::<u16>(4, 300)
                .chunks(4)
                .all(|f| f[2..] == [32_768; 2])
        );
    }
}
