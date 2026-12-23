//! The window for choosing where and how sound is played.

use crate::audio::{DeviceName, Output, output_devices};
use eframe::egui::{self, ComboBox};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

/// Windows never calls more often than its own period, so small sizes would do
/// nothing there.
const BUFFERS: &[u32] = if cfg!(windows) {
    &[1_024, 2_048, 4_096]
} else {
    &[64, 128, 256, 512, 1_024, 2_048]
};
const BUFFER_HINT: &str = if cfg!(windows) {
    "Automatic reacts fastest. A larger buffer avoids dropouts."
} else {
    "A smaller buffer reacts faster, a larger one avoids dropouts."
};

#[derive(Default)]
pub struct AudioWindow {
    open: bool,
    devices: Vec<DeviceName>,
    /// Asking the system can take a while, so a thread does it.
    search: Option<Receiver<Vec<DeviceName>>>,
}

impl AudioWindow {
    pub fn open(&mut self, ctx: &egui::Context) {
        self.open = true;
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            // Fails only if the app is closing.
            let _ = tx.send(output_devices());
            ctx.request_repaint();
        });
        self.search = Some(rx);
    }

    /// Returns whether `output` was changed.
    pub fn show(&mut self, ctx: &egui::Context, output: &mut Output) -> bool {
        match self.search.as_ref().map(Receiver::try_recv) {
            Some(Ok(devices)) => {
                self.devices = devices;
                self.search = None;
            }
            Some(Err(TryRecvError::Disconnected)) => self.search = None,
            Some(Err(TryRecvError::Empty)) | None => {}
        }
        let before = output.clone();
        egui::Window::new("Audio settings")
            .open(&mut self.open)
            .collapsible(false)
            .resizable(false)
            .default_pos([330.0, 200.0])
            .show(ctx, |ui| {
                ui.set_width(400.0);
                egui::Grid::new("audio settings")
                    .num_columns(2)
                    .spacing([16.0, 10.0])
                    .show(ui, |ui| {
                        ui.label("Output");
                        device_box(ui, &self.devices, &mut output.device);
                        if self.search.is_some() {
                            ui.spinner();
                        }
                        ui.end_row();
                        ui.label("Buffer");
                        buffer_box(ui, &mut output.buffer);
                        ui.end_row();
                    });
                ui.weak(BUFFER_HINT);
            });
        *output != before
    }
}

fn device_box(ui: &mut egui::Ui, devices: &[DeviceName], chosen: &mut Option<DeviceName>) {
    let text = match chosen {
        Some(device) => device.name.clone(),
        None => "System default".into(),
    };
    ComboBox::from_id_salt("output device")
        .width(280.0)
        .truncate()
        .selected_text(text)
        .show_ui(ui, |ui| {
            ui.selectable_value(chosen, None, "System default");
            for device in devices {
                ui.selectable_value(chosen, Some(device.clone()), &device.name)
                    .on_hover_text(&device.id);
            }
        });
}

fn buffer_box(ui: &mut egui::Ui, chosen: &mut Option<u32>) {
    let name = |buffer: Option<u32>| match buffer {
        Some(frames) => format!("{frames} samples"),
        None => "Automatic".into(),
    };
    ComboBox::from_id_salt("buffer")
        .width(280.0)
        .selected_text(name(*chosen))
        .show_ui(ui, |ui| {
            for buffer in std::iter::once(None).chain(BUFFERS.iter().copied().map(Some)) {
                ui.selectable_value(chosen, buffer, name(buffer));
            }
        });
}
