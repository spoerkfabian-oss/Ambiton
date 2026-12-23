//! Renders waveform previews on a worker thread, so slider drags stay smooth.

use crate::profiling;
use ambiton_core::patch::Patch;
use ambiton_core::render::{peak, render, waveform};
use ambiton_core::spectrum::spectrum;
use eframe::egui;
use std::sync::mpsc::{Receiver, Sender, channel};

const SAMPLE_RATE: f32 = 48_000.0;
const COLUMNS: usize = 1_024;
const BANDS: usize = 160;

#[derive(Default)]
pub struct Preview {
    pub columns: Vec<(f32, f32)>,
    /// Level per band in dB, see [`spectrum`].
    pub bands: Vec<f32>,
    pub seconds: f32,
    /// A sustained sound, shown as the loop an export would give.
    pub is_loop: bool,
    pub peak: f32,
}

pub struct PreviewWorker {
    requests: Sender<Patch>,
    results: Receiver<Preview>,
}

impl PreviewWorker {
    /// The worker exits by itself once this handle is dropped.
    pub fn spawn(ctx: egui::Context) -> Self {
        let (requests, request_rx) = channel::<Patch>();
        let (result_tx, results) = channel();
        std::thread::spawn(move || {
            profiling::register_thread("Preview");
            while let Ok(mut patch) = request_rx.recv() {
                // Only the newest request matters.
                while let Ok(newer) = request_rx.try_recv() {
                    patch = newer;
                }
                profiling::zone!("Preview");
                let frames = render(&patch, SAMPLE_RATE);
                let preview = Preview {
                    columns: waveform(&frames, COLUMNS),
                    bands: spectrum(&frames, SAMPLE_RATE, BANDS),
                    is_loop: patch.category.is_sustained(),
                    seconds: frames.len() as f32 / SAMPLE_RATE,
                    peak: peak(&frames),
                };
                if result_tx.send(preview).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
        Self { requests, results }
    }

    pub fn request(&self, patch: Patch) {
        // Fails only if the worker died, in which case the old preview stays.
        let _ = self.requests.send(patch);
    }

    pub fn latest(&self) -> Option<Preview> {
        self.results.try_iter().last()
    }
}
