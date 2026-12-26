use super::*;
use crate::audio::Request;
use rune::el;

pub(super) enum PlaybackOrigin {
    Marker,
    Resume,
}

impl Workspace {
    pub fn pause(&mut self) {
        self.cancel_write();
        self.send_audio(Request::Pause);
        self.status.playing = false;
        self.flush_activity();
    }

    fn stop(&mut self) {
        self.cancel_write();
        self.status.playing = false;
        // Stop rewinds the engine itself. A separate seek would erase
        // the completed Master reading before the musician can inspect it.
        self.display_position(TransportPosition {
            cursor: Time::ZERO,
            start_marker: Time::ZERO,
        });
        self.clear_clip_display();
        self.send_audio(Request::Stop);
    }

    /// Loop constraints affect playback without moving the user's start marker.
    pub fn playback_start(&self) -> Time {
        self.bounded_start(self.transport.start_marker)
    }

    fn bounded_start(&self, at: Time) -> Time {
        let song = self.project();
        let region = song.loop_range;
        if region.enabled && !(region.start..region.end).contains(&at) {
            region.start
        } else if at >= song.length {
            Time::ZERO
        } else {
            at
        }
    }

    pub(super) fn play_pause(&mut self, origin: PlaybackOrigin) {
        if self.status.playing {
            self.pause();
            return;
        }
        if !self.check_live_schedule() {
            return;
        }
        if self.output.suspended() {
            self.notice = Some("Choose an audio output in Audio Settings.".into());
            return;
        }
        if !self.files.ready() {
            self.notice = Some("Resolve project dependencies before playback.".into());
            return;
        }
        if self.audio.is_some() && self.status.device.is_none() && self.status.error.is_some() {
            self.notice = self.status.error.clone();
            return;
        }
        if !self.recover_audio() {
            return;
        }
        let (start, request) = match origin {
            PlaybackOrigin::Marker => {
                let start = self.playback_start();
                (start, Request::PlayFrom(start))
            }
            // The engine owns the exact paused frame. The displayed cursor can lag one report.
            PlaybackOrigin::Resume => (self.bounded_start(self.transport.cursor), Request::Play),
        };
        self.status.playing = true;
        self.send_audio(request);
        if self.status.playing {
            self.transport.cursor = start;
            self.flush_activity();
            if self.transport.follow {
                self.piano.reveal(self.session.project(), start);
            }
        }
    }

    pub fn flush_activity(&mut self) {
        self.status.envelopes.clear();
        self.status.voices.clear();
        self.status.triggered_layers.clear();
        self.status.midi.clear();
        self.status.equalizer = None;
        for reading in
            std::iter::once(&mut self.status.master).chain(self.status.signals.values_mut())
        {
            reading.peak_db = [f32::NEG_INFINITY; 2];
            reading.waveform.clear();
            reading.spectrum_db.clear();
        }
    }

    pub(crate) fn toggle_marker_playback(&mut self, tx: &mut Tx) {
        tx.instant();
        self.play_pause(PlaybackOrigin::Marker);
    }

    pub(super) fn playback_controls(&self) -> El {
        let (key, title, glyph) = if self.status.playing {
            ("pause", "Pause (Space)", PAUSE)
        } else {
            (
                "play",
                "Play from marker (Space) · Resume (Shift+Space)",
                PLAY,
            )
        };
        el().size(80., 28.)
            .child(tool("stop", "Stop and rewind", STOP, false).on_press(
                |s: &mut Workspace, tx: &mut Tx| {
                    tx.instant();
                    s.stop()
                },
            ))
            .child(
                primary_button(key, title)
                    .absolute(36., 0.)
                    .size(44., 28.)
                    .child(icon(glyph, 18., rgb(WELL)))
                    .on_press(Self::toggle_marker_playback),
            )
    }

    pub(super) fn pulse_indicator(&self, width: f32, height: f32) -> El {
        let project = self.project();
        let count = pulses(project.meter, project.metronome.rhythm);
        let index = (self.transport.cursor.as_f64().fract() * count as f64) as usize;
        let step = width / count as f32;
        let mut row = el().size(width, height);
        for n in 0..count {
            let lit = project.metronome.enabled && self.status.playing && index == n;
            let color = match (lit, n) {
                (true, 0) => ACCENT,
                (true, _) => TEXT,
                _ => HOVER,
            };
            let cell = el()
                .absolute(n as f32 * step, 0.)
                .size((step - 1.).max(1.), height)
                .fill(rgb(color));
            row = row.child(if lit {
                cell.key(format!("pulse-lit-{n}"))
            } else {
                cell
            });
        }
        row
    }
}
