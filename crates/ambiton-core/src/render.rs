//! Offline rendering. Allocates, so never call it from the audio thread.

use crate::patch::Patch;
use crate::voice::Voice;

/// No one-shot may exceed this, whatever a generator claims.
const MAX_SECONDS: f32 = 30.0;

pub fn render(patch: &Patch, sample_rate: f32) -> Vec<[f32; 2]> {
    let mut voice = Voice::new(patch, sample_rate);
    let limit = (MAX_SECONDS * sample_rate) as usize;
    let mut frames = Vec::new();
    while !voice.is_finished() && frames.len() < limit {
        frames.push(voice.next_frame());
    }
    frames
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
