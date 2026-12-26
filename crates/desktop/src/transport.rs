//! Musical position entry, tap tempo and transport controls live outside project history.

use crate::Workspace;
use crate::layout::Layout;
use crate::ui::*;
use diva_domain::{Command, LoopRange, Meter, Rhythm, Time};

mod music;
mod playback;
use playback::PlaybackOrigin;
use rune::{El, Key, KeyEvent, Mods, TextStyle, Tx};
use std::collections::VecDeque;

pub struct Transport {
    pub cursor: Time,
    /// Only explicit navigation changes this. Audio clock updates advance the cursor.
    pub start_marker: Time,
    pub follow: bool,
    editing: Option<FieldEdit>,
    taps: TapTempo,
}

impl Default for Transport {
    fn default() -> Self {
        Self {
            cursor: Time::ZERO,
            start_marker: Time::ZERO,
            follow: true,
            editing: None,
            taps: TapTempo::default(),
        }
    }
}

/// A scrub can start with the live playhead far away from its next restart point.
#[derive(Clone, Copy)]
pub struct TransportPosition {
    cursor: Time,
    start_marker: Time,
}

impl Transport {
    pub fn position(&self) -> TransportPosition {
        TransportPosition {
            cursor: self.cursor,
            start_marker: self.start_marker,
        }
    }
}

pub fn pulses(meter: Meter, rhythm: Rhythm) -> usize {
    let count = usize::from(meter.beats);
    let ticks = 16 / usize::from(meter.denominator);
    match rhythm {
        Rhythm::Auto => count,
        Rhythm::Eighths => count * ticks / 2,
        Rhythm::Sixteenths => count * ticks,
    }
}

pub fn position(time: Time, meter: Meter) -> String {
    let per_bar = pulses(meter, Rhythm::Sixteenths) as i128;
    let per_beat = per_bar / i128::from(meter.beats);
    let ticks = i128::from(time.num()) * per_bar / i128::from(time.den());
    format!(
        "{:03}.{:02}.{:02}",
        ticks / per_bar + 1,
        ticks % per_bar / per_beat + 1,
        ticks % per_beat + 1
    )
}

pub fn parse_position(value: &str, meter: Meter, length: Time) -> Option<Time> {
    let per_beat = 16 / i64::from(meter.denominator);
    let mut fields = value.trim().split('.');
    let bar = fields.next()?.parse::<i64>().ok()?;
    let beat = fields.next().unwrap_or("1").parse::<i64>().ok()?;
    let tick = fields.next().unwrap_or("1").parse::<i64>().ok()?;
    if fields.next().is_some()
        || bar < 1
        || !(1..=meter.beats.into()).contains(&beat)
        || !(1..=per_beat).contains(&tick)
    {
        return None;
    }
    let fraction = Time::new(
        (beat - 1) * per_beat + tick - 1,
        pulses(meter, Rhythm::Sixteenths) as i64,
    );
    Time::bars(bar - 1)
        .checked_add(fraction)
        .ok()
        .filter(|time| *time < length)
}

#[derive(Default)]
pub struct TapTempo(VecDeque<f64>);

impl TapTempo {
    pub fn push(&mut self, now: f64) -> Option<f64> {
        if self
            .0
            .back()
            .is_some_and(|last| now - last >= 2. || now < *last)
        {
            self.0.clear();
        }
        if self.0.len() == 8 {
            self.0.pop_front();
        }
        self.0.push_back(now);
        let elapsed = now - self.0[0];
        (elapsed > 0.).then(|| {
            let bpm = 60. * (self.0.len() - 1) as f64 / elapsed;
            (bpm * 10.).round().clamp(400., 2400.) / 10.
        })
    }
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum Field {
    Position,
    Tempo,
    LoopStart,
    LoopLength,
}

struct FieldEdit {
    field: Field,
    initial: String,
}

enum Completion {
    Submit,
    Blur,
}

impl Field {
    fn label(self) -> (&'static str, &'static str) {
        match self {
            Self::Position => ("position", "Bar.beat.sixteenth"),
            Self::Tempo => ("bpm", "Tempo in beats per minute"),
            Self::LoopStart => ("loop-start", "Loop start in bars"),
            Self::LoopLength => ("loop-length", "Loop length in bars"),
        }
    }

    fn value(self, s: &Workspace) -> String {
        match self {
            Self::Position => position(s.transport.cursor, s.project().meter),
            Self::Tempo => s.project().bpm.to_string(),
            Self::LoopStart => bar_number(s.project().loop_range.start),
            Self::LoopLength => decimal(s.project().loop_range.end - s.project().loop_range.start),
        }
    }

    fn show(self, s: &Workspace, width: f32) -> El {
        let (key, title) = self.label();
        let style = TextStyle::new(13., 500.).mono();
        if s.transport
            .editing
            .as_ref()
            .is_some_and(|e| e.field == self)
        {
            field_view(&s.input, style)
                .key("transport-input")
                .label(title)
                .size(width, 28.)
                .px(6.)
                .autofocus()
                .on_edit(|s: &mut Workspace| &mut s.input)
                .on_submit(move |s: &mut Workspace, tx| {
                    self.finish(s, Completion::Submit);
                    tx.blur();
                    tx.instant();
                })
                .on_focus_change(move |s: &mut Workspace, focused, _| {
                    if !focused {
                        self.finish(s, Completion::Blur);
                    }
                })
        } else {
            button(key, title)
                .size(width, 28.)
                .fill(rgb(WELL))
                .child(mono(self.value(s)).font(style))
                .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                    let initial = self.value(s);
                    s.input = field(initial.clone());
                    s.transport.editing = Some(FieldEdit {
                        field: self,
                        initial,
                    });
                    s.input.set_selection(0, s.input.text.len());
                    tx.focus("transport-input", false);
                    tx.instant();
                })
        }
    }

    fn finish(self, s: &mut Workspace, completion: Completion) {
        let Some(edit) = s.transport.editing.take_if(|e| e.field == self) else {
            return;
        };
        // The playhead can advance while this field has focus. Only Return confirms
        // an unchanged position as the next start marker.
        let confirmed_position = matches!((self, completion), (Self::Position, Completion::Submit));
        if edit.initial == s.input.text && !confirmed_position {
            return;
        }
        match self {
            Self::Tempo => {
                if let Ok(bpm) = s.input.text.trim().parse::<f64>() {
                    s.apply(Command::SetTempo(bpm));
                } else {
                    s.notice = Some("Enter a tempo between 40 and 240 BPM.".into());
                }
            }
            Self::LoopStart | Self::LoopLength => {
                if let Some(range) = edited_range(s, self) {
                    s.apply(Command::SetLoop(range));
                } else {
                    s.notice = Some("Enter a positive number of bars inside the song.".into());
                }
            }
            Self::Position => {
                if let Some(time) =
                    parse_position(&s.input.text, s.project().meter, s.project().length)
                {
                    s.seek(time);
                } else {
                    s.notice = Some(format!(
                        "Enter a bar from 1 to {} or a bar.beat.sixteenth position.",
                        s.project().length.floor()
                    ));
                }
            }
        }
    }
}

// Adding one for display can exceed the manifest's fraction range.
pub(crate) fn bar_number(time: Time) -> String {
    time.checked_add(Time::ONE)
        .map(decimal)
        .unwrap_or_else(|_| format!("{:.6}", time.as_f64() + 1.))
}

pub fn decimal(time: Time) -> String {
    format!("{:.6}", time.as_f64())
        .trim_end_matches('0')
        .trim_end_matches('.')
        .into()
}

pub(crate) fn positive_bars(source: &str) -> Option<Time> {
    let (whole, fraction) = source.split_once('.').unwrap_or((source, ""));
    let digits = format!("{whole}{fraction}");
    if !digits.bytes().all(|b| b.is_ascii_digit()) || fraction.len() > 6 {
        return None;
    }
    let value = Time::checked(digits.parse().ok()?, 10_i64.pow(fraction.len() as u32)).ok()?;
    (value > Time::ZERO).then_some(value)
}

fn edited_range(s: &Workspace, field: Field) -> Option<LoopRange> {
    let value = positive_bars(s.input.text.trim())?;
    let mut range = s.project().loop_range;
    if matches!(field, Field::LoopStart) {
        let duration = range.end - range.start;
        range.start = value - Time::ONE;
        range.end = range
            .start
            .checked_add(duration)
            .ok()?
            .min(s.project().length);
    } else {
        range.end = range.start.checked_add(value).ok()?;
    }
    Some(range)
}

impl Workspace {
    fn toggle_loop(&mut self) {
        let range = self.project().loop_range;
        self.apply(Command::SetLoop(LoopRange {
            enabled: !range.enabled,
            ..range
        }));
    }

    fn loop_selection(&mut self) {
        let (start, end) = self
            .project()
            .selection_span(&self.selected)
            .unwrap_or((Time::ZERO, self.project().length));
        self.apply(Command::SetLoop(LoopRange {
            enabled: true,
            start,
            end,
        }));
    }

    pub fn seek(&mut self, time: Time) {
        self.restore_position(TransportPosition {
            cursor: time,
            start_marker: time,
        });
    }

    pub(crate) fn seek_cursor(&mut self, time: Time) {
        self.restore_position(TransportPosition {
            cursor: time,
            ..self.transport.position()
        });
    }

    pub fn restore_position(&mut self, position: TransportPosition) {
        self.cancel_write();
        self.display_position(position);
        self.send_audio(crate::audio::Request::Seek(self.transport.cursor));
    }

    fn display_position(&mut self, position: TransportPosition) {
        let length = self.project().length;
        self.transport.cursor = position.cursor.clamp(Time::ZERO, length);
        self.transport.start_marker = position.start_marker.clamp(Time::ZERO, length);
        self.flush_activity();
        if !self.status.playing || self.transport.follow {
            self.piano
                .reveal(self.session.project(), self.transport.cursor);
        }
    }

    pub fn transport_key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        if self.transport.editing.is_some() {
            if event.key == Key::Escape {
                self.transport.editing = None;
                tx.instant();
                tx.blur();
                return true;
            }
            return false;
        }
        if tx.text_focused() {
            return false;
        }
        if matches!(&event.key, Key::Text(c) if c == " ") {
            if event.mods == Mods::NONE
                && tx.focused().is_some_and(|key| {
                    key.starts_with("utility-listen-") || key.starts_with("gate-listen-")
                })
            {
                return false;
            }
            let origin = match event.mods {
                Mods::NONE => PlaybackOrigin::Marker,
                Mods::SHIFT => PlaybackOrigin::Resume,
                _ => return false,
            };
            if !tx.key_repeat() {
                tx.instant();
                self.play_pause(origin);
            }
            return true;
        }
        if event.is_command('l') {
            self.loop_selection();
            return true;
        }
        if matches!(&event.key,Key::Text(c) if c.eq_ignore_ascii_case("l")) {
            self.toggle_loop();
            return true;
        }
        if event.key == Key::Home {
            self.seek(Time::ZERO);
            return true;
        }
        false
    }

    pub fn transport_bar(&self, layout: Layout) -> El {
        let x = layout.width / 2. - 132.;
        layout
            .transport()
            .child(self.music_controls(layout))
            .child(self.loop_controls(layout))
            .child(
                tool("home", "Beginning (Home)", START, false)
                    .absolute(x, 8.)
                    .on_press(|s: &mut Workspace| s.seek(Time::ZERO)),
            )
            .child(self.playback_controls().absolute(x + 36., 8.))
            .child(Field::Position.show(self, 104.).absolute(x + 125., 8.))
            .child(
                tool("follow", "Follow playback", FOLLOW, self.transport.follow)
                    .absolute(x + 233., 8.)
                    .on_press(|s: &mut Workspace, tx: &mut Tx| {
                        tx.instant();
                        s.transport.follow = !s.transport.follow;
                        if s.status.playing && s.transport.follow {
                            s.piano.reveal(s.session.project(), s.transport.cursor);
                        }
                    }),
            )
    }
}
