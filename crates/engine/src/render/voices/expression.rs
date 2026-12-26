use super::{Contributions, Voice};
use crate::schedule::{Event, NoteKey, expression::Prepared};
use diva_domain::ExpressionLane as Lane;

const CHANNEL: [Lane; 4] = [
    Lane::Sustain,
    Lane::PitchBend,
    Lane::Modulation,
    Lane::ChannelPressure,
];

fn lanes() -> impl Iterator<Item = Lane> {
    CHANNEL.into_iter().chain((0..=127).map(Lane::NotePressure))
}

fn slot(lane: Lane) -> usize {
    match lane {
        Lane::Sustain => 0,
        Lane::PitchBend => 1,
        Lane::Modulation => 2,
        Lane::ChannelPressure => 3,
        Lane::NotePressure(pitch) => 4 + usize::from(pitch),
    }
}

pub(super) struct Controllers {
    pub track: Prepared,
    values: [Option<u16>; 132],
    pending: [Option<NoteKey>; 128],
    sounding: u128,
    chase: bool,
    touched: bool,
}

impl Controllers {
    pub fn new(track: Prepared) -> Self {
        Self {
            chase: !track.events().is_empty(),
            track,
            values: [None; 132],
            pending: [None; 128],
            sounding: 0,
            touched: false,
        }
    }

    pub fn reset(&mut self) {
        self.chase = !self.track.events().is_empty();
        if std::mem::take(&mut self.touched) {
            self.values.fill(None);
            self.pending.fill(None);
        }
        self.sounding = 0;
    }

    pub fn adopt(&mut self, old: &Self, notes: &Contributions, at: u64, synth: &mut Voice) {
        self.sounding = old.sounding;
        if old.touched {
            self.values = old.values;
            self.pending = old.pending;
            self.touched = true;
            self.chase = true;
            let orphaned = self
                .pending
                .iter()
                .enumerate()
                .fold(0u128, |mask, (pitch, key)| {
                    if key.is_some_and(|key| !notes.has_ended(key, pitch as u8, at)) {
                        mask | 1 << pitch
                    } else {
                        mask
                    }
                });
            if orphaned != 0 {
                // A native patch can react to CC64 itself. Send pedal-up
                // around missing notes before restoring the active pedal.
                synth.expression(0, Lane::Sustain, 0);
                for pitch in 0..=127 {
                    if orphaned & (1u128 << pitch) != 0 {
                        self.off(0, pitch, synth);
                    }
                }
                synth.expression(
                    0,
                    Lane::Sustain,
                    self.values[slot(Lane::Sustain)].unwrap_or(0),
                );
            }
        }
    }

    pub fn chase(&mut self, start: u64, synth: &mut Voice) {
        if std::mem::take(&mut self.chase) {
            for lane in lanes() {
                let previous = self.track.before(lane, start);
                if let Some(value) =
                    previous.or_else(|| self.values[slot(lane)].map(|_| lane.neutral()))
                {
                    self.apply(0, lane, value, synth);
                }
            }
        }
    }

    pub fn apply(&mut self, offset: usize, lane: Lane, value: u16, synth: &mut Voice) {
        let v = &mut self.values[slot(lane)];
        if *v == Some(value) {
            return;
        }
        *v = Some(value);
        self.touched = true;
        if let Lane::NotePressure(pitch) = lane
            && self.sounding & (1u128 << pitch) == 0
        {
            return;
        }
        synth.expression(offset, lane, value);
        if lane == Lane::Sustain && value == 0 {
            self.flush(offset, synth);
        }
    }

    pub fn key_released(&mut self, offset: usize, event: Event, synth: &mut Voice) {
        if self.values[slot(Lane::Sustain)] == Some(127) {
            self.pending[usize::from(event.pitch)] = Some(event.key);
        } else {
            self.off(offset, event.pitch, synth);
        }
    }

    pub fn before_attack(&mut self, offset: usize, pitch: u8, synth: &mut Voice) {
        if self.pending[usize::from(pitch)].is_some() {
            self.off(offset, pitch, synth);
        }
    }

    pub fn after_attack(&mut self, offset: usize, pitch: u8, synth: &mut Voice) {
        self.sounding |= 1u128 << pitch;
        let lane = Lane::NotePressure(pitch);
        if let Some(pressure) = self.values[slot(lane)] {
            synth.expression(offset, lane, pressure);
        }
    }

    pub fn off(&mut self, offset: usize, pitch: u8, synth: &mut Voice) {
        self.pending[usize::from(pitch)] = None;
        self.sounding &= !(1u128 << pitch);
        synth.note_off(offset, pitch);
    }

    fn flush(&mut self, offset: usize, synth: &mut Voice) {
        for pitch in 0..=127 {
            if self.pending[usize::from(pitch)].is_some() {
                self.off(offset, pitch, synth);
            }
        }
    }

    pub fn release(&mut self, synth: &mut Voice) {
        if self.touched {
            for lane in lanes() {
                if self.values[slot(lane)].is_some() {
                    self.apply(0, lane, lane.neutral(), synth);
                }
            }
        }
    }
}
