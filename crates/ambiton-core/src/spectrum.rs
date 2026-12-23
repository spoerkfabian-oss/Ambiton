//! The frequency content of a rendered sound, for drawing. Allocates, so never
//! call it from the audio thread.

use realfft::RealFftPlanner;
use std::f32::consts::TAU;

pub const LOWEST_HZ: f32 = 30.0;
pub const HIGHEST_HZ: f32 = 20_000.0;
/// Level shown for silence.
pub const FLOOR_DB: f32 = -90.0;
const WINDOW: usize = 4_096;

/// The loudest level in each of `bands`, in dB relative to a full-scale sine.
/// Bands are spaced evenly in pitch from [`LOWEST_HZ`] to [`HIGHEST_HZ`].
pub fn spectrum(frames: &[[f32; 2]], sample_rate: f32, bands: usize) -> Vec<f32> {
    let fft = RealFftPlanner::<f32>::new().plan_fft_forward(WINDOW);
    let mut input = fft.make_input_vec();
    let mut bins = fft.make_output_vec();
    let mut peaks = vec![0.0_f32; bins.len()];
    let hann: Vec<f32> = (0..WINDOW)
        .map(|i| 0.5 - 0.5 * (TAU * i as f32 / WINDOW as f32).cos())
        .collect();
    // Starting half a window early puts the attack where the window is open.
    let hop = WINDOW / 4;
    for start in (0..frames.len() + WINDOW / 2).step_by(hop) {
        for (i, (x, w)) in input.iter_mut().zip(&hann).enumerate() {
            let frame = (start + i)
                .checked_sub(WINDOW / 2)
                .and_then(|n| frames.get(n));
            *x = frame.map_or(0.0, |[l, r]| 0.5 * (l + r) * w);
        }
        // Fails only for wrong buffer sizes, and these come from the plan.
        if fft.process(&mut input, &mut bins).is_ok() {
            for (peak, bin) in peaks.iter_mut().zip(&bins) {
                *peak = peak.max(bin.norm());
            }
        }
    }

    let bin_of = |band: usize| {
        let hz = LOWEST_HZ * (HIGHEST_HZ / LOWEST_HZ).powf(band as f32 / bands as f32);
        hz * WINDOW as f32 / sample_rate
    };
    // A full-scale sine reaches a quarter of the window length.
    let full_scale = WINDOW as f32 / 4.0;
    (0..bands)
        .map(|band| {
            let first = (bin_of(band).round() as usize).min(peaks.len());
            let end = (bin_of(band + 1).round() as usize).clamp(first, peaks.len());
            // Low bands can be narrower than one bin: use the nearest.
            let range = &peaks[first..end.max((first + 1).min(peaks.len()))];
            let peak = range.iter().fold(0.0_f32, |a, &b| a.max(b));
            (20.0 * (peak / full_scale).max(1.0e-9).log10()).max(FLOOR_DB)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sine_shows_up_at_its_pitch_and_level() {
        let sine: Vec<_> = (0..20_000)
            .map(|i| [0.5 * (TAU * 1_000.0 * i as f32 / 48_000.0).sin(); 2])
            .collect();
        let bands = spectrum(&sine, 48_000.0, 100);
        let (loudest, level) = bands
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .unwrap();
        let hz = LOWEST_HZ * (HIGHEST_HZ / LOWEST_HZ).powf((loudest as f32 + 0.5) / 100.0);
        assert!((900.0..1_100.0).contains(&hz), "{hz}");
        assert!((level - -6.0).abs() < 1.0, "{level}");
        // The sine starts abruptly, which spreads a little energy everywhere.
        assert!(bands[10] < level - 25.0, "{}", bands[10]);
    }

    #[test]
    fn silence_and_low_rates_are_handled() {
        assert!(spectrum(&[], 48_000.0, 50).iter().all(|&v| v == FLOOR_DB));
        // The highest bands lie above what this rate can hold.
        let bands = spectrum(&[[1.0; 2]; 10], 8_000.0, 50);
        assert_eq!(bands.len(), 50);
        assert_eq!(bands[49], FLOOR_DB);
    }
}
