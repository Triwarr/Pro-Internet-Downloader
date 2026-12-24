//! 0.5.0: optional action when the queue is finished: sleep or shut down, after a countdown that
//! can be cancelled. The choice is used once and is never saved, so a shutdown cannot surprise
//! anyone the next day.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use egui::{RichText, vec2};

use super::*;
use crate::theme::*;

const COUNTDOWN: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum After {
    #[default]
    Nothing,
    Sleep,
    ShutDown,
}

impl After {
    pub(crate) const ALL: [After; 3] = [After::Nothing, After::Sleep, After::ShutDown];

    pub(crate) fn label(self) -> &'static str {
        match self {
            After::Nothing => "Do nothing",
            After::Sleep => "Sleep",
            After::ShutDown => "Shut down",
        }
    }
}

#[derive(Default)]
pub(crate) struct Power {
    after: After,
    /// Downloads that ran since the choice was made (or since the last pause).
    ran: HashSet<u64>,
    countdown: Option<Instant>,
    result: Arc<Mutex<Option<Result<After, String>>>>,
}

#[derive(Debug, PartialEq)]
enum Queue {
    Busy,
    /// Everything that ran is finished or failed.
    Finished,
    /// Stopped by the user or the scheduler, or nothing ran.
    Stopped,
}

/// `jobs`: (id, status); `queue_runs`: queued downloads start by themselves.
fn queue_state(jobs: &[(u64, Status)], ran: &HashSet<u64>, queue_runs: bool) -> Queue {
    if jobs.iter().any(|(_, s)| *s == Status::Downloading || (*s == Status::Queued && queue_runs)) {
        return Queue::Busy;
    }
    let mut mine = jobs.iter().filter(|(id, _)| ran.contains(id)).map(|(_, s)| *s).peekable();
    if mine.peek().is_some() && mine.all(|s| matches!(s, Status::Done | Status::Error)) { Queue::Finished } else { Queue::Stopped }
}

impl App {
    pub(crate) fn after_queue(&self) -> After {
        self.power.after
    }

    pub(crate) fn set_after_queue(&mut self, after: After) {
        if self.power.after == after {
            return;
        }
        pimlog::info(format!("When the queue finishes: {}", after.label()));
        self.power.after = after;
        self.power.ran.clear();
        self.power.countdown = None;
    }

    /// Runs every frame, also while the window is hidden.
    pub(crate) fn power_step(&mut self) {
        let result = self.power.result.lock().unwrap_or_else(|e| e.into_inner()).take();
        match result {
            // Close normally, so the app never holds up the shutdown.
            Some(Ok(After::ShutDown)) => self.exit_now = true,
            Some(Err(error)) => {
                pimlog::error(&error);
                self.status = error;
            }
            _ => {}
        }
        // The preview only shows the choice.
        if self.power.after == After::Nothing || autostart::is_demo() {
            return;
        }
        let jobs: Vec<(u64, Status)> = self.jobs.iter().map(|j| (j.id, j.status())).collect();
        self.power.ran.extend(jobs.iter().filter(|(_, s)| *s == Status::Downloading).map(|(id, _)| *id));
        let threads = ACTIVE_DOWNLOADS.load(std::sync::atomic::Ordering::SeqCst) > 0;
        let hashing = self.jobs.iter().any(|j| matches!(verify::get(&j.hash), verify::Hash::Running(..)));
        let state = if threads || hashing { Queue::Busy } else { queue_state(&jobs, &self.power.ran, self.auto_start) };
        if let Some(since) = self.power.countdown {
            if state != Queue::Finished {
                pimlog::info("When the queue finishes: countdown stopped, the queue changed.");
                self.power.countdown = None;
            } else if since.elapsed() >= COUNTDOWN {
                self.power_now();
            }
            return;
        }
        match state {
            Queue::Busy => {}
            Queue::Stopped => self.power.ran.clear(),
            Queue::Finished => {
                pimlog::info(format!("Queue finished: {} in {} s", self.power.after.label(), COUNTDOWN.as_secs()));
                self.power.countdown = Some(Instant::now());
                crate::tray::show_main();
            }
        }
    }

    fn power_now(&mut self) {
        let after = self.power.after;
        self.set_after_queue(After::Nothing);
        pimlog::info(format!("Queue finished: {} now", after.label()));
        let result = self.power.result.clone();
        thread::spawn(move || {
            let done = platform::power(after == After::ShutDown).map(|()| after).map_err(|e| format!("{} did not work: {e}", after.label()));
            *result.lock().unwrap_or_else(|e| e.into_inner()) = Some(done);
        });
    }

    /// The three choices (Downloads menu and Options > Scheduler).
    pub(crate) fn after_queue_choices(&mut self, ui: &mut egui::Ui) -> bool {
        let mut clicked = false;
        for after in After::ALL {
            if ui.radio(self.power.after == after, RichText::new(after.label()).color(TEXT())).clicked() {
                self.set_after_queue(after);
                clicked = true;
            }
        }
        clicked
    }

    pub(crate) fn power_window(&mut self, ctx: &egui::Context) {
        let Some(since) = self.power.countdown else { return };
        let left = COUNTDOWN.saturating_sub(since.elapsed()).as_secs_f32().ceil() as u32;
        let down = self.power.after == After::ShutDown;
        let (mut cancel, mut now) = (false, false);
        egui::Window::new(RichText::new("All downloads are finished").family(semibold()).size(15.0).color(TEXT()))
            .order(egui::Order::Foreground)
            .collapsible(false)
            .resizable(false)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .frame(Self::modal_frame())
            .show(ctx, |ui| {
                ui.set_width(380.0);
                ui.label(RichText::new(format!("This computer {} in {left} s", if down { "shuts down" } else { "goes to sleep" })).family(semibold()).size(18.0).color(ACCENT()));
                ui.add_space(4.0);
                if down {
                    ui.label(RichText::new("Save your work in other apps, or cancel.").color(TEXT()));
                }
                ui.add_space(8.0);
                let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 16.0), egui::Sense::hover());
                paint_progress(ui, area, Some(left as f32 / COUNTDOWN.as_secs() as f32), &format!("{left} s"));
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    cancel = action_button(ui, "Cancel", true).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape));
                    now = action_button(ui, if down { "Shut down now" } else { "Sleep now" }, false).clicked();
                });
            });
        if cancel {
            self.set_after_queue(After::Nothing);
            self.status = "Cancelled. The computer stays on.".into();
        } else if now {
            self.power_now();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue() {
        let ran = HashSet::from([1, 2]);
        let state = |jobs: &[(u64, Status)], auto| queue_state(jobs, &ran, auto);
        assert_eq!(state(&[(1, Status::Done), (2, Status::Downloading)], true), Queue::Busy);
        assert_eq!(state(&[(1, Status::Done), (3, Status::Queued)], true), Queue::Busy);
        assert_eq!(state(&[(1, Status::Done), (3, Status::Queued)], false), Queue::Finished);
        assert_eq!(state(&[(1, Status::Done), (2, Status::Error)], true), Queue::Finished);
        assert_eq!(state(&[(1, Status::Done), (2, Status::Paused)], true), Queue::Stopped);
        assert_eq!(state(&[(1, Status::Done), (2, Status::Done), (3, Status::Paused)], true), Queue::Finished);
        assert_eq!(state(&[(3, Status::Done)], true), Queue::Stopped);
        assert_eq!(state(&[], true), Queue::Stopped);
    }
}
