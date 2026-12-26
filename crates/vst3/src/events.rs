use crate::{Fault, Note, NotePressure, Transport};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use vst3::{Class, ComWrapper, Steinberg::Vst::*, Steinberg::*};

pub(super) const NOTE_LIMIT: usize = 4096;
// Leave room for sustain releases, transport resets and note-pressure chase.
const EVENT_LIMIT: usize = NOTE_LIMIT + 3 * 128;

// IEventList is a shared COM reference. The audio thread owns all writes and
// the processor reads the list during process(). No callbacks borrow Rust slices.
struct Entry {
    note: AtomicU32,
    ppq: AtomicU64,
}

pub(super) struct Events {
    bus: i32,
    entries: Vec<Entry>,
    len: AtomicU32,
    live: AtomicU32,
}

impl Class for Events {
    type Interfaces = (IEventList,);
}

impl Events {
    pub fn new(bus: u32) -> ComWrapper<Self> {
        ComWrapper::new(Self {
            bus: bus as i32,
            entries: (0..EVENT_LIMIT)
                .map(|_| Entry {
                    note: 0.into(),
                    ppq: 0.into(),
                })
                .collect(),
            len: 0.into(),
            live: 0.into(),
        })
    }

    pub fn fill(
        &self,
        notes: &[Note],
        pressure: &[NotePressure],
        limit: usize,
        frames: usize,
        transport: Transport,
        rate: u32,
    ) -> Result<(), Fault> {
        let count = notes.len().saturating_add(pressure.len());
        if count > self.entries.len().min(limit) {
            return Err(Fault::Event);
        }
        let mut notes = notes.iter().peekable();
        let mut pressure = pressure.iter().peekable();
        let mut previous = 0;
        for entry in &self.entries[..count] {
            let (offset, pitch, value, poly) = match (notes.peek(), pressure.peek()) {
                (Some(note), Some(pressure)) if note.offset <= pressure.offset => {
                    let note = notes.next().expect("next note");
                    (note.offset, note.pitch, note.velocity, false)
                }
                (_, Some(_)) => {
                    let point = pressure.next().expect("next pressure event");
                    (point.offset, point.pitch, point.pressure, true)
                }
                (Some(_), None) => {
                    let note = notes.next().expect("next note");
                    (note.offset, note.pitch, note.velocity, false)
                }
                (None, None) => unreachable!("event count includes both lists"),
            };
            if offset < previous || offset >= frames || pitch > 127 || value > 127 {
                return Err(Fault::Event);
            }
            previous = offset;
            entry.note.store(
                (offset as u32) << 16
                    | u32::from(poly) << 15
                    | u32::from(pitch) << 8
                    | u32::from(value),
                Relaxed,
            );
            let ppq = transport.quarters(rate, offset);
            entry.ppq.store(ppq.to_bits(), Relaxed);
        }
        self.live.store(u32::from(!transport.playing), Relaxed);
        self.len.store(count as u32, Relaxed);
        Ok(())
    }
}

impl IEventListTrait for Events {
    unsafe fn getEventCount(&self) -> i32 {
        self.len.load(Relaxed) as i32
    }

    unsafe fn getEvent(&self, index: i32, out: *mut Event) -> tresult {
        if index as u32 >= self.len.load(Relaxed) || out.is_null() {
            return kInvalidArgument;
        }
        let entry = &self.entries[index as usize];
        let packed = entry.note.load(Relaxed);
        let pitch = ((packed >> 8) & 127) as i16;
        let velocity = (packed & 255) as f32 / 127.;
        let mut event = Event {
            busIndex: self.bus,
            sampleOffset: (packed >> 16) as i32,
            ppqPosition: f64::from_bits(entry.ppq.load(Relaxed)),
            flags: self.live.load(Relaxed) as u16 * Event_::EventFlags_::kIsLive as u16,
            ..unsafe { std::mem::zeroed() }
        };
        if packed & (1 << 15) != 0 {
            event.r#type = Event_::EventTypes_::kPolyPressureEvent as u16;
            event.__field0.polyPressure = PolyPressureEvent {
                channel: 0,
                pitch,
                pressure: velocity,
                noteId: pitch.into(),
            };
        } else if velocity == 0. {
            event.r#type = Event_::EventTypes_::kNoteOffEvent as u16;
            event.__field0.noteOff = NoteOffEvent {
                channel: 0,
                pitch,
                tuning: 0.,
                velocity,
                noteId: pitch.into(),
            };
        } else {
            event.r#type = Event_::EventTypes_::kNoteOnEvent as u16;
            event.__field0.noteOn = NoteOnEvent {
                channel: 0,
                pitch,
                tuning: 0.,
                velocity,
                length: 0,
                noteId: pitch.into(),
            };
        }
        unsafe {
            out.write(event);
        }
        kResultOk
    }

    unsafe fn addEvent(&self, _: *mut Event) -> tresult {
        kNotImplemented
    }
}
