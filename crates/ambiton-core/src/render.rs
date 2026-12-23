//! Offline rendering. Allocates, so never call it from the audio thread.

use crate::patch::Patch;
use crate::voice::Voice;
use std::f32::consts::FRAC_PI_2;

/// No one-shot may exceed this, whatever a generator claims.
const MAX_SECONDS: f32 = 30.0;

/// Length of a sustained sound where nobody asked for a particular one.
pub const LOOP_SECONDS: f32 = 4.0;
/// Lets filters and fades settle before a loop is cut out.
const WARM_UP_SECONDS: f32 = 0.5;
const LONGEST_CROSSFADE_SECONDS: f32 = 0.5;

/// The whole sound. A sustained one gives a loop of [`LOOP_SECONDS`].
pub fn render(patch: &Patch, sample_rate: f32) -> Vec<[f32; 2]> {
    if patch.category.is_sustained() {
        return render_loop(patch, sample_rate, LOOP_SECONDS);
    }
    let mut voice = Voice::new(patch, sample_rate);
    let limit = (MAX_SECONDS * sample_rate) as usize;
    let mut frames = Vec::new();
    while !voice.is_finished() && frames.len() < limit {
        frames.push(voice.next_frame());
    }
    frames
}

/// A piece of a sustained sound that repeats without a seam: what would come
/// after the end is blended into the start.
pub fn render_loop(patch: &Patch, sample_rate: f32, seconds: f32) -> Vec<[f32; 2]> {
    let mut voice = Voice::new(patch, sample_rate);
    let frames = |seconds: f32| (seconds * sample_rate) as usize;
    for _ in 0..frames(WARM_UP_SECONDS) {
        voice.next_frame();
    }
    let length = frames(seconds).max(2);
    let crossfade = frames(LONGEST_CROSSFADE_SECONDS).min(length / 2);
    let mut out: Vec<_> = (0..length).map(|_| voice.next_frame()).collect();
    for (i, start) in out.iter_mut().take(crossfade).enumerate() {
        let after_end = voice.next_frame();
        // Equal power, because the two parts are unrelated noise.
        let (rise, fall) = (FRAC_PI_2 * i as f32 / crossfade as f32).sin_cos();
        for (a, b) in start.iter_mut().zip(after_end) {
            *a = (*a * rise + b * fall).clamp(-1.0, 1.0);
        }
    }
    out
}

/// Per-column (min, max) of the mono mix, for drawing. Returns at most
/// `columns` entries, fewer if there are fewer frames.
pub fn waveform(frames: &[[f32; 2]], columns: usize) -> Vec<(f32, f32)> {
    let columns = columns.min(frames.len());
    (0..columns)
        .map(|i| {
            let start = i * frames.len() / columns;
            let end = (i + 1) * frames.len() / columns;
            frames[start..end]
                .iter()
                .map(|[l, r]| 0.5 * (l + r))
                .fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)))
        })
        .collect()
}

pub fn peak(frames: &[[f32; 2]]) -> f32 {
    frames.iter().flatten().fold(0.0, |m, v| m.max(v.abs()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waveform_covers_every_frame_and_handles_edges() {
        assert!(waveform(&[], 10).is_empty());
        let mut frames = vec![[0.0; 2]; 1_001];
        frames[1_000] = [1.0, 1.0];
        frames[0] = [-1.0, -1.0];
        let w = waveform(&frames, 7);
        assert_eq!(w.len(), 7);
        assert_eq!(w[0].0, -1.0);
        assert_eq!(w[6].1, 1.0);
    }
}
