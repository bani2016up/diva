use crate::{Fault, Note, Transport};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use vst3::{Class, ComWrapper, Steinberg::Vst::*, Steinberg::*};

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
            entries: (0..4096)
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
        frames: usize,
        transport: Transport,
        rate: u32,
    ) -> Result<(), Fault> {
        if notes.len() > self.entries.len() {
            return Err(Fault::Event);
        }
        let mut previous = 0;
        for (
            entry,
            &Note {
                offset,
                pitch,
                velocity,
            },
        ) in self.entries.iter().zip(notes)
        {
            if offset < previous || offset >= frames || pitch > 127 || velocity > 127 {
                return Err(Fault::Event);
            }
            previous = offset;
            // Setup caps the block at 16,384 frames, leaving 16 bits for MIDI.
            entry.note.store(
                (offset as u32) << 16 | u32::from(pitch) << 8 | u32::from(velocity),
                Relaxed,
            );
            let ppq = transport.quarters(rate, offset);
            entry.ppq.store(ppq.to_bits(), Relaxed);
        }
        self.live.store(u32::from(!transport.playing), Relaxed);
        self.len.store(notes.len() as u32, Relaxed);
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
        let pitch = ((packed >> 8) & 255) as i16;
        let velocity = (packed & 255) as f32 / 127.;
        let mut event = Event {
            busIndex: self.bus,
            sampleOffset: (packed >> 16) as i32,
            ppqPosition: f64::from_bits(entry.ppq.load(Relaxed)),
            flags: self.live.load(Relaxed) as u16 * Event_::EventFlags_::kIsLive as u16,
            ..unsafe { std::mem::zeroed() }
        };
        if velocity == 0. {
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
