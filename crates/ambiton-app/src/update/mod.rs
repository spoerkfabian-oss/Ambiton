//! Self-update, working like Musiton's. Every push to `main` publishes a GitHub
//! release `build-<n>`. Ambiton compares its own build number with the newest
//! release and guides the user through download and restart.

mod install;
mod release;
#[cfg(test)]
mod test_release;

use anyhow::Context;
use eframe::egui;
use install::{Install, Ready, failed_marker, launch, prepare, remove_leftovers, work_dir};
use release::{Progress, Release, fetch_latest};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, SystemTime};

/// CI build number, set by `release.yml`. Copies built by hand have none and
/// never contact GitHub on their own.
const BUILD: Option<&str> = option_env!("AMBITON_BUILD");

fn current_build() -> Option<u64> {
    BUILD?.parse().ok()
}

#[derive(Default)]
enum State {
    #[default]
    Idle,
    Message(String),
    Checking {
        result: Receiver<anyhow::Result<Release>>,
        manual: bool,
    },
    Offer(Release),
    Downloading {
        result: Receiver<anyhow::Result<Ready>>,
        progress: Arc<Progress>,
    },
    Ready(Ready),
}

#[derive(Default)]
pub struct Updater {
    state: State,
}

impl Updater {
    pub fn build_label() -> String {
        BUILD.map_or_else(|| "Local build".into(), |b| format!("Build {b}"))
    }

    /// The check at program start. It only speaks up if there is news.
    pub fn check_at_start(&mut self) {
        let (Some(current), Ok(work)) = (current_build(), work_dir()) else {
            return;
        };
        if std::fs::remove_file(failed_marker(&work)).is_ok() {
            self.state = State::Message(
                "The last update was not installed. The password dialog was closed or the \
                 package manager reported an error. Use \"Check for updates\" to try again."
                    .into(),
            );
            return;
        }
        remove_leftovers(&work, current, SystemTime::now());
        if Install::detect().is_some() {
            self.start_check(false);
        }
    }

    /// The check started by the user, which always reports a result.
    pub fn check_now(&mut self) {
        if current_build().is_none() {
            self.state = State::Message(
                "This copy was built by hand and does not update itself. Install a package \
                 from the Releases page on GitHub to get updates."
                    .into(),
            );
        } else if Install::detect().is_none() {
            self.state = State::Message(
                "This copy does not update itself. Install the .deb or .rpm from the \
                 Releases page on GitHub to get updates."
                    .into(),
            );
        } else {
            self.check_visibly();
        }
    }

    /// Starts a check, or makes the silent one that is already running visible.
    fn check_visibly(&mut self) {
        match &mut self.state {
            State::Checking { manual, .. } => *manual = true,
            State::Idle | State::Message(_) => self.start_check(true),
            State::Offer(_) | State::Downloading { .. } | State::Ready(_) => {}
        }
    }

    fn start_check(&mut self, manual: bool) {
        let (tx, result) = channel();
        std::thread::spawn(move || tx.send(fetch_latest()));
        self.state = State::Checking { result, manual };
    }

    fn start_download(release: Release) -> anyhow::Result<State> {
        let install = Install::detect().context("this copy does not update itself")?;
        let work = work_dir()?;
        let progress = Arc::new(Progress::default());
        let shared = Arc::clone(&progress);
        let (tx, result) = channel();
        std::thread::spawn(move || tx.send(prepare(&release, install, &work, &shared)));
        Ok(State::Downloading { result, progress })
    }

    /// Takes over the results of background work.
    fn poll(&mut self) {
        let next = match &self.state {
            State::Checking { result, manual } => match receive(result) {
                Some(Ok(r)) => after_check(r, current_build(), Install::detect(), *manual),
                Some(Err(e)) if *manual => {
                    State::Message(format!("Could not check for updates: {e}"))
                }
                Some(Err(_)) => State::Idle,
                None => return,
            },
            State::Downloading { result, progress } => match receive(result) {
                Some(Ok(ready)) => State::Ready(ready),
                Some(Err(_)) if progress.cancel.load(Ordering::Relaxed) => State::Idle,
                Some(Err(e)) => State::Message(format!("The update failed: {e}")),
                None => return,
            },
            _ => return,
        };
        self.state = next;
    }

    /// Draws the update window, if there is anything to show.
    pub fn show(&mut self, ctx: &egui::Context) {
        self.poll();
        let title = match &self.state {
            State::Idle | State::Checking { manual: false, .. } => return,
            State::Message(_) | State::Checking { .. } => "Updates",
            State::Offer(_) => "Update available",
            State::Downloading { .. } => "Downloading update",
            State::Ready(_) => "Update ready",
        };
        let mut next = None;
        egui::Window::new(title)
            .id(egui::Id::unique("updates"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(360.0);
                next = self.contents(ui);
            });
        if let Some(state) = next {
            self.state = state;
        }
        if matches!(
            self.state,
            State::Checking { .. } | State::Downloading { .. }
        ) {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }

    /// Returns the state to switch to after a click.
    fn contents(&self, ui: &mut egui::Ui) -> Option<State> {
        let mut next = None;
        match &self.state {
            State::Idle => {}
            State::Checking { .. } => {
                ui.label("Checking for updates…");
            }
            State::Message(text) => {
                ui.label(text);
                if ui.button("OK").clicked() {
                    next = Some(State::Idle);
                }
            }
            State::Offer(release) => {
                ui.label(format!(
                    "Build {} is out. You have build {}.",
                    release.build,
                    BUILD.unwrap_or("?")
                ));
                ui.weak(&release.notes);
                ui.horizontal(|ui| {
                    if ui.button("Download update").clicked() {
                        next = Some(or_message(Self::start_download(release.clone())));
                    }
                    if ui.button("Later").clicked() {
                        next = Some(State::Idle);
                    }
                });
            }
            State::Downloading { progress, .. } => {
                let done = progress.done.load(Ordering::Relaxed);
                let total = progress.total.load(Ordering::Relaxed);
                ui.add(
                    egui::ProgressBar::new(done as f32 / total.max(1) as f32)
                        .text(format!("{:.1} MB", done as f32 / 1.0e6)),
                );
                if ui.button("Cancel").clicked() {
                    progress.cancel.store(true, Ordering::Relaxed);
                }
            }
            State::Ready(ready) => {
                ui.label(match ready.install {
                    Install::Portable => "Ambiton closes, replaces its files and starts again.",
                    Install::Setup => "Ambiton closes, installs the update and starts again.",
                    Install::Deb | Install::Rpm => {
                        "Ambiton closes, asks for your password to install the update and \
                         starts again. This can take a minute."
                    }
                });
                ui.horizontal(|ui| {
                    if ui.button("Restart and update").clicked() {
                        next = Some(or_message(launch(ready).map(|()| {
                            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                            State::Idle
                        })));
                    }
                    if ui.button("Later").clicked() {
                        next = Some(State::Idle);
                    }
                });
            }
        }
        next
    }
}

fn or_message(result: anyhow::Result<State>) -> State {
    result.unwrap_or_else(|e| State::Message(format!("The update failed: {e}")))
}

/// `None` while the worker is still busy. A worker that died counts as an error.
fn receive<T>(result: &Receiver<anyhow::Result<T>>) -> Option<anyhow::Result<T>> {
    match result.try_recv() {
        Ok(r) => Some(r),
        Err(TryRecvError::Empty) => None,
        Err(TryRecvError::Disconnected) => Some(Err(anyhow::anyhow!("internal error"))),
    }
}

fn after_check(
    release: Release,
    current: Option<u64>,
    install: Option<Install>,
    manual: bool,
) -> State {
    let newer = current.is_some_and(|c| release.build > c);
    let fits = install.is_some_and(|i| release.asset(i.asset()).is_some());
    match (newer, fits) {
        (true, true) => State::Offer(release),
        _ if !manual => State::Idle,
        (true, false) => State::Message(format!(
            "Build {} is out, but it has no package for this system yet.",
            release.build
        )),
        (false, _) => State::Message("Ambiton is up to date.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::test_release::release;
    use super::*;

    #[test]
    fn offers_only_newer_builds_that_fit() {
        let r = || release(Install::Deb, b"x");
        let deb = Some(Install::Deb);
        assert!(matches!(
            after_check(r(), Some(8), deb, false),
            State::Offer(_)
        ));
        assert!(matches!(after_check(r(), Some(9), deb, false), State::Idle));
        assert!(matches!(
            after_check(r(), Some(9), deb, true),
            State::Message(_)
        ));
        assert!(matches!(after_check(r(), None, deb, false), State::Idle));
        let rpm = Some(Install::Rpm);
        assert!(matches!(after_check(r(), Some(8), rpm, false), State::Idle));
        assert!(matches!(
            after_check(r(), Some(8), rpm, true),
            State::Message(_)
        ));
    }

    #[test]
    fn a_click_makes_the_silent_check_visible() {
        let (tx, result) = channel();
        let mut updater = Updater {
            state: State::Checking {
                result,
                manual: false,
            },
        };
        updater.check_visibly();
        tx.send(Err(anyhow::anyhow!("offline"))).unwrap();
        updater.poll();
        assert!(matches!(updater.state, State::Message(m) if m.contains("offline")));
    }
}
