use super::*;
use crate::audio::Request;
use rune::el;

impl Workspace {
    pub fn pause(&mut self) {
        self.send_audio(Request::Pause);
        self.status.playing = false;
        self.flush_activity();
    }

    fn stop(&mut self) {
        self.status.playing = false;
        self.seek(Time::ZERO);
        self.clear_clip_display();
        self.send_audio(Request::Stop);
    }

    pub(super) fn play_pause(&mut self) {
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
        let song = self.project();
        let cursor = self.transport.cursor;
        let region = song.loop_range;
        if region.enabled && !(region.start..region.end).contains(&cursor) {
            self.seek(region.start);
        } else if cursor >= song.length {
            self.seek(Time::ZERO);
        }
        if self.transport.follow {
            self.piano
                .reveal(self.session.project(), self.transport.cursor);
        }
        if self.recover_audio() {
            self.status.playing = true;
            self.send_audio(Request::Play);
        }
    }

    pub fn flush_activity(&mut self) {
        self.status.voices.clear();
        self.status.midi.clear();
        for reading in
            std::iter::once(&mut self.status.master).chain(self.status.signals.values_mut())
        {
            reading.peak_db = [f32::NEG_INFINITY; 2];
            reading.waveform.clear();
            reading.spectrum_db.clear();
        }
    }

    pub(super) fn playback_controls(&self) -> El {
        let (key, title, glyph) = if self.status.playing {
            ("pause", "Pause (Space)", PAUSE)
        } else {
            ("play", "Play (Space)", PLAY)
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
                    .on_press(|s: &mut Workspace, tx: &mut Tx| {
                        tx.instant();
                        s.play_pause()
                    }),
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
