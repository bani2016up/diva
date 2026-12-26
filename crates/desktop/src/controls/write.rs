//! Touch mode records the shared node and lane controls against the render clock.
//! The live preview is disposable. Only a successful release edits the document.
use super::*;
use diva_engine::{AutomationTake, CaptureStamp, EngineError};
use rune::el;

struct Take {
    revision: u64,
    target: Target,
    movement: bool,
    previous: f64,
    capture: AutomationTake,
}

#[derive(Default)]
pub(crate) struct AutomationWrite {
    armed: bool,
    owns_drag: bool,
    active: Option<Take>,
    #[cfg(test)]
    stamp: Option<CaptureStamp>,
}

impl Workspace {
    #[cfg(test)]
    pub(crate) fn set_capture_stamp(&mut self, stamp: CaptureStamp) {
        self.writing.stamp = Some(stamp);
    }

    pub(super) fn capture_stamp(&self) -> Option<CaptureStamp> {
        if !self.writing.armed || !self.status.playing || self.status.error.is_some() {
            return None;
        }
        #[cfg(test)]
        if let Some(stamp) = self.writing.stamp {
            return Some(stamp);
        }
        self.status.capture_clock.as_ref()?.read()
    }

    pub(crate) fn automation_arm(&self) -> El {
        let active = self.writing.active.is_some();
        let armed = self.writing.armed;
        let title = if active {
            "Writing automation. Release to keep this take or press Escape to cancel."
        } else if armed {
            "Disarm automation. Drag a dial or fader during playback to write a take."
        } else {
            "Arm automation. Drag a dial or fader during playback to write a take."
        };
        let color = rgb(if armed { 0xff6879 } else { MUTED });
        let mut dot = el()
            .absolute(17., 3.)
            .size(9., 9.)
            .radius(4.5)
            .border(1.5, color);
        if armed {
            dot = dot.fill(color);
        }
        button("automation-write", title)
            .absolute(280., 4.)
            .size(28., 28.)
            .fill(rgb(if active {
                0x67343c
            } else if armed {
                0x40252d
            } else {
                RAISED
            }))
            .child(icon(CURVE, 16., if armed { color } else { rgb(TEXT) }).absolute(4., 8.))
            .child(dot)
            .on_press(|s: &mut Workspace, tx: &mut Tx| {
                tx.instant();
                s.writing.armed = !s.writing.armed;
                s.cancel_write();
            })
    }

    pub(crate) fn cancel_write(&mut self) {
        if self.writing.active.take().is_some() && self.preview.take().is_some() {
            self.refresh_audio();
        }
    }

    // Once a drag starts in Write it never falls through to a manual override,
    // even when a transport action or a missing callback interrupts the take.
    pub(super) fn write_control(
        &mut self,
        target: Target,
        value: f64,
        resting: bool,
        d: &mut Drag,
        stamp: Option<CaptureStamp>,
    ) -> bool {
        if d.phase == Phase::Down {
            self.cancel_write();
            self.writing.owns_drag = self.writing.armed && self.status.playing;
        }
        if !self.writing.owns_drag {
            return false;
        }
        if d.phase == Phase::Up {
            self.writing.owns_drag = false;
        }
        if d.cancelled() || !self.writing.armed {
            self.cancel_write();
            return true;
        }
        if d.phase != Phase::Down && self.writing.active.is_none() {
            return true;
        }
        let result = self.capture_control(target, value, resting, d, stamp);
        if let Err(e) = result {
            self.cancel_write();
            self.notice = Some(e.to_string());
        }
        true
    }

    fn capture_control(
        &mut self,
        target: Target,
        value: f64,
        resting: bool,
        d: &mut Drag,
        stamp: Option<CaptureStamp>,
    ) -> Result<(), EngineError> {
        let stamp = stamp.ok_or(EngineError::Automation(
            "Automation cancelled. Playback stopped or the audio clock is unavailable.",
        ))?;
        let revision = self.session.revision();
        if d.phase == Phase::Down {
            let capture = AutomationTake::begin(self.session.project(), target, stamp, value)?;
            self.writing.active = Some(Take {
                target,
                revision,
                capture,
                previous: value,
                movement: false,
            });
        }
        let take = self.writing.active.as_mut().expect("active touch");
        if take.revision != revision || take.target != target {
            return Err(EngineError::Automation(
                "Automation cancelled. The edited project changed.",
            ));
        }
        take.movement |= !resting;
        if d.phase == Phase::Up && !take.movement {
            self.cancel_write();
            return Ok(());
        }
        if take.movement && (d.phase != Phase::Up || value != take.previous) {
            take.capture.push(stamp, value)?;
            take.previous = value;
        }
        if d.phase == Phase::Up {
            let take = self.writing.active.take().expect("active touch");
            self.preview = None;
            match take.capture.finish(stamp) {
                Ok(command) => {
                    if !self.apply(command) {
                        self.refresh_audio();
                    }
                }
                Err(error) => {
                    self.refresh_audio();
                    return Err(error);
                }
            }
        } else if d.phase == Phase::Down || take.movement {
            let command = self.control_scale(target).command(target, value);
            self.gesture(command, d);
            if self.preview.is_none() {
                return Err(EngineError::Automation(
                    "Automation cancelled. This control could not be previewed.",
                ));
            }
        }
        Ok(())
    }
}
