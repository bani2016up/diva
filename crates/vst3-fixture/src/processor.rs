use super::*;
use controller::{MIDI, read_state, write_state};
use std::cell::{Cell, RefCell};
use vst3::{ComPtr, ComRef};

const AUDIO: i32 = MediaTypes_::kAudio as i32;
const EVENT: i32 = MediaTypes_::kEvent as i32;
const IN: i32 = BusDirections_::kInput as i32;
const OUT: i32 = BusDirections_::kOutput as i32;

pub(super) struct Processor<const COMBINED: bool> {
    pub(super) controller: Controller,
    kind: usize,
    host: RefCell<Option<ComPtr<IHostApplication>>>,
    linked: Cell<bool>,
    gain: Cell<u8>,
    latency: Cell<usize>,
    setup: Cell<Option<ProcessSetup>>,
    active: Cell<bool>,
    buses: Cell<u32>,
    running: Cell<bool>,
    memory: RefCell<Memory>,
}

struct Memory {
    voices: [f32; 128],
    pressure: [f32; 128],
    midi: [f32; 4],
    sustained: u128,
    failed_once: bool,
    delay: [[f32; 2]; 7],
    cursor: usize,
}

impl Memory {
    fn new() -> Self {
        Self {
            voices: [0.; 128],
            pressure: [0.; 128],
            midi: [0., 0.5, 0., 0.],
            sustained: 0,
            failed_once: false,
            delay: [[0.; 2]; 7],
            cursor: 0,
        }
    }
}

impl<const COMBINED: bool> Processor<COMBINED> {
    pub(super) fn new(kind: usize) -> Self {
        Self {
            controller: Controller::default(),
            kind,
            host: RefCell::new(None),
            linked: Cell::new(false),
            gain: Cell::new(50),
            latency: Cell::new(3),
            setup: Cell::new(None),
            active: Cell::new(false),
            buses: Cell::new(0),
            running: Cell::new(false),
            memory: RefCell::new(Memory::new()),
        }
    }

    fn mono(&self, dir: i32, index: i32) -> bool {
        cfg!(feature = "instrument-timing") && self.kind == DRUMS && dir == OUT && index == 2
    }

    fn count(&self, media: i32, dir: i32) -> i32 {
        match (media, dir, self.kind) {
            (AUDIO, OUT, DRUMS) => 3,
            (AUDIO, OUT, CV_AUX) => 2,
            (AUDIO, OUT, _) => 1,
            (AUDIO, IN, ECHO | CV_INPUT) => 2,
            (AUDIO, IN, HYBRID | CV_MAIN | CV_AUX) => 1,
            (EVENT, IN, PULSE | DRUMS | HYBRID | CV_MAIN | CV_AUX | CV_INPUT) => 1,
            (EVENT, OUT, HYBRID) => 1,
            _ => 0,
        }
    }
}

impl Class for Processor<true> {
    type Interfaces = (IComponent, IAudioProcessor, IEditController, IMidiMapping);
}

impl Class for Processor<false> {
    type Interfaces = (IComponent, IAudioProcessor, IConnectionPoint);
}

impl<const COMBINED: bool> IPluginBaseTrait for Processor<COMBINED> {
    unsafe fn initialize(&self, context: *mut FUnknown) -> tresult {
        let Some(host) =
            (unsafe { ComRef::from_raw(context) }).and_then(|host| host.cast::<IHostApplication>())
        else {
            return kInvalidArgument;
        };
        if self.host.replace(Some(host)).is_some() {
            return kResultFalse;
        }
        INITIALIZED.fetch_add(1, Ordering::Relaxed);
        kResultOk
    }

    unsafe fn terminate(&self) -> tresult {
        if self.controller.attached()
            || self.linked.get()
            || self.active.get()
            || self.running.get()
            || self.buses.get() != 0
        {
            return kResultFalse;
        }
        self.host.take();
        INITIALIZED.fetch_sub(1, Ordering::Relaxed);
        kResultOk
    }
}

impl<const COMBINED: bool> IComponentTrait for Processor<COMBINED> {
    unsafe fn getControllerClassId(&self, result: *mut TUID) -> tresult {
        if self.host.borrow().is_some() {
            return kInvalidArgument;
        }
        if COMBINED {
            return kResultFalse;
        }
        unsafe { *result = id(CONTROLLER) };
        kResultOk
    }
    unsafe fn setIoMode(&self, _: IoMode) -> tresult {
        kNotImplemented
    }
    unsafe fn getBusCount(&self, media: i32, dir: i32) -> i32 {
        self.count(media, dir)
    }
    unsafe fn getBusInfo(&self, media: i32, dir: i32, index: i32, out: *mut BusInfo) -> tresult {
        if !(0..self.count(media, dir)).contains(&index) {
            return kInvalidArgument;
        }
        let out = unsafe { &mut *out };
        out.mediaType = media;
        out.direction = dir;
        out.busType = if index == 0 {
            BusTypes_::kMain
        } else {
            BusTypes_::kAux
        } as i32;
        out.flags = u32::from(index == 0);
        if media == AUDIO
            && matches!(
                (self.kind, dir, index),
                (CV_MAIN, OUT, 0) | (CV_AUX, OUT, 1) | (CV_INPUT, IN, 1)
            )
        {
            out.flags |= BusInfo_::BusFlags_::kIsControlVoltage;
        }
        out.channelCount = match (media, self.kind) {
            (EVENT, _) => 16,
            (AUDIO, SURROUND) => 6,
            (AUDIO, _) if self.mono(dir, index) => 1,
            _ => 2,
        };
        let name = match (media, dir, self.kind, index) {
            (EVENT, IN, _, _) => "Notes",
            (EVENT, OUT, _, _) => "Events",
            (AUDIO, OUT, CV_AUX, 1) => "Modulation",
            (AUDIO, OUT, DRUMS, n) => ["Kick", "Snare", "Overheads"][n as usize],
            (AUDIO, IN, _, 0) => "Input",
            (AUDIO, IN, _, _) => "Sidechain",
            _ => "Main",
        };
        wide(&mut out.name, name);
        kResultOk
    }

    unsafe fn getRoutingInfo(&self, _: *mut RoutingInfo, _: *mut RoutingInfo) -> tresult {
        kNotImplemented
    }
    unsafe fn activateBus(&self, media: i32, dir: i32, index: i32, active: TBool) -> tresult {
        if !(0..self.count(media, dir)).contains(&index) {
            return kInvalidArgument;
        }
        let bit = 1 << (media * 8 + dir * 4 + index);
        self.buses.set(if active != 0 {
            self.buses.get() | bit
        } else {
            self.buses.get() & !bit
        });
        kResultOk
    }
    unsafe fn setActive(&self, state: TBool) -> tresult {
        if state != 0 && self.setup.get().is_none() {
            return kResultFalse;
        }
        if state != 0 && self.kind == ECHO {
            self.latency
                .set(ECHO_LATENCY.load(Ordering::Relaxed) as usize);
        }
        self.active.set(state != 0);
        kResultOk
    }
    unsafe fn setState(&self, stream: *mut IBStream) -> tresult {
        read_state(stream, 0xff, &self.gain)
    }
    unsafe fn getState(&self, stream: *mut IBStream) -> tresult {
        write_state(stream, 0xff, self.gain.get())
    }
}

impl<const COMBINED: bool> IAudioProcessorTrait for Processor<COMBINED> {
    unsafe fn setBusArrangements(
        &self,
        inputs: *mut u64,
        ins: i32,
        outputs: *mut u64,
        outs: i32,
    ) -> tresult {
        if ins != self.count(AUDIO, IN)
            || outs != self.count(AUDIO, OUT)
            || (0..ins).any(|n| unsafe { *inputs.add(n as usize) != SpeakerArr::kStereo })
            || (0..outs).any(|n| unsafe {
                *outputs.add(n as usize)
                    != if self.mono(OUT, n) {
                        SpeakerArr::kMono
                    } else {
                        SpeakerArr::kStereo
                    }
            })
            || self.kind == SURROUND
        {
            return kResultFalse;
        }
        kResultOk
    }
    unsafe fn getBusArrangement(&self, dir: i32, index: i32, out: *mut u64) -> tresult {
        if !(0..self.count(AUDIO, dir)).contains(&index) {
            return kInvalidArgument;
        }
        unsafe {
            *out = if self.kind == SURROUND {
                SpeakerArr::k51
            } else if self.mono(dir, index) {
                SpeakerArr::kMono
            } else {
                SpeakerArr::kStereo
            }
        };
        kResultOk
    }
    unsafe fn canProcessSampleSize(&self, size: i32) -> tresult {
        if size == SymbolicSampleSizes_::kSample32 as i32 {
            kResultOk
        } else {
            kResultFalse
        }
    }
    unsafe fn getLatencySamples(&self) -> u32 {
        match self.kind {
            ECHO => self.latency.get() as u32,
            PULSE if cfg!(feature = "instrument-timing") => 3,
            DRUMS
                if cfg!(feature = "instrument-timing")
                    && self.setup.get().is_some_and(|s| s.sampleRate == 192000.) =>
            {
                1 << 20
            }
            HYBRID if cfg!(feature = "instrument-timing") => u32::MAX,
            _ => 0,
        }
    }
    unsafe fn getTailSamples(&self) -> u32 {
        match self.kind {
            ECHO => 4,
            HYBRID => kInfiniteTail,
            _ => kNoTail,
        }
    }
    unsafe fn setupProcessing(&self, setup: *mut ProcessSetup) -> tresult {
        SETUPS.fetch_add(1, Ordering::Relaxed);
        let setup = unsafe { *setup };
        if self.active.get()
            || setup.maxSamplesPerBlock < 1
            || unsafe { self.canProcessSampleSize(setup.symbolicSampleSize) } != kResultOk
        {
            return kInvalidArgument;
        }
        self.setup.set(Some(setup));
        kResultOk
    }
    unsafe fn setProcessing(&self, state: TBool) -> tresult {
        if !self.active.get() {
            return kResultFalse;
        }
        // Exercise both the SDK default and a real processor refusal.
        if self
            .setup
            .get()
            .is_some_and(|setup| setup.sampleRate == 8_000.)
        {
            return kResultFalse;
        }
        self.running.set(state != 0);
        if state == 0 && !(cfg!(feature = "instrument-failure") && self.kind == DRUMS) {
            *self.memory.borrow_mut() = Memory::new();
        }
        if self.kind == DRUMS {
            kNotImplemented
        } else {
            kResultOk
        }
    }
    unsafe fn process(&self, data: *mut ProcessData) -> tresult {
        PROCESSES.fetch_add(1, Ordering::Relaxed);
        let data = unsafe { &*data };
        let Some(setup) = self.setup.get() else {
            return kResultFalse;
        };
        let Some(context) = (unsafe { data.processContext.as_ref() }) else {
            return kInvalidArgument;
        };
        let required = match self.kind {
            PULSE => 0x110,
            DRUMS => 0x170,
            ECHO => 0x11,
            HYBRID => 0x111,
            _ => 0,
        };
        if !self.running.get()
            || self.buses.get() != required
            || data.processMode != setup.processMode
            || context.sampleRate != setup.sampleRate
            || data.numSamples > setup.maxSamplesPerBlock
            || data.numOutputs != self.count(AUDIO, OUT)
            || data.numInputs != self.count(AUDIO, IN)
        {
            return kResultFalse;
        }
        if self.kind == ECHO {
            let aux = unsafe { &*data.inputs.add(1) };
            if aux.numChannels != 2 || aux.silenceFlags != 3 {
                return kInvalidArgument;
            }
            for channel in 0..2 {
                let samples = unsafe { *aux.__field0.channelBuffers32.add(channel) };
                if unsafe { std::slice::from_raw_parts(samples, data.numSamples as usize) }
                    .iter()
                    .any(|&sample| sample != 0.)
                {
                    return kInvalidArgument;
                }
            }
        }
        let events = unsafe { ComRef::from_raw(data.inputEvents) };
        let count = events.map_or(0, |list| unsafe { list.getEventCount() });
        let mut next = 0;
        let mut memory = self.memory.borrow_mut();
        let mut queues = [None; 5];
        if let Some(list) = unsafe { ComRef::from_raw(data.inputParameterChanges) } {
            for index in 0..unsafe { list.getParameterCount() } {
                let Some(queue) = (unsafe { ComRef::from_raw(list.getParameterData(index)) })
                else {
                    continue;
                };
                let id = unsafe { queue.getParameterId() };
                if id == 7 {
                    queues[4] = Some(queue);
                } else if let Some(index) = MIDI.iter().position(|&mapped| id == mapped) {
                    queues[index] = Some(queue);
                }
            }
        }
        let mut next_parameter = [0; 5];
        let mut corrupt = false;
        for i in 0..data.numSamples as usize {
            for (slot, (points, index)) in queues.iter().zip(&mut next_parameter).enumerate() {
                let Some(points) = points else { continue };
                while *index < unsafe { points.getPointCount() } {
                    let mut offset = 0;
                    let mut value = 0.;
                    if unsafe { points.getPoint(*index, &mut offset, &mut value) } != kResultOk
                        || !(0. ..=1.).contains(&value)
                    {
                        return kInvalidArgument;
                    }
                    if offset != i as i32 {
                        break;
                    }
                    if slot == 4 {
                        self.gain.set((value * 100.).round() as u8);
                    } else {
                        memory.midi[slot] = value as f32;
                        if slot == 0 && value < 0.5 {
                            let mut sustained = std::mem::take(&mut memory.sustained);
                            while sustained != 0 {
                                memory.voices[sustained.trailing_zeros() as usize] = 0.;
                                sustained &= sustained - 1;
                            }
                        }
                    }
                    *index += 1;
                }
            }
            let gain = f32::from(self.gain.get()) / 100.;
            while next < count {
                let mut event = unsafe { std::mem::zeroed() };
                if unsafe { events.unwrap().getEvent(next, &mut event) } != kResultOk {
                    return kResultFalse;
                }
                if event.sampleOffset != i as i32 {
                    break;
                }
                if event.r#type == Event_::EventTypes_::kNoteOnEvent as u16 {
                    let note = unsafe { event.__field0.noteOn };
                    memory.voices[note.pitch as usize] = note.velocity;
                    memory.pressure[note.pitch as usize] = 0.;
                    memory.sustained &= !(1u128 << note.pitch);
                    // Consume an attack, fail once and keep the voice through
                    // setProcessing(false) until the host sends Note Off.
                    if cfg!(feature = "instrument-failure")
                        && self.kind == DRUMS
                        && !memory.failed_once
                    {
                        memory.failed_once = true;
                        if note.pitch == 63 {
                            return kResultFalse;
                        }
                        corrupt = true;
                    }
                } else if event.r#type == Event_::EventTypes_::kPolyPressureEvent as u16 {
                    let pressure = unsafe { event.__field0.polyPressure };
                    if pressure.channel != 0
                        || pressure.noteId != i32::from(pressure.pitch)
                        || !(0..=127).contains(&pressure.pitch)
                        || !(0. ..=1.).contains(&pressure.pressure)
                    {
                        return kInvalidArgument;
                    }
                    memory.pressure[pressure.pitch as usize] = pressure.pressure;
                } else {
                    let pitch = unsafe { event.__field0.noteOff.pitch } as usize;
                    if memory.midi[0] >= 0.5 {
                        memory.sustained |= 1u128 << pitch;
                    } else {
                        memory.voices[pitch] = 0.;
                    }
                }
                next += 1;
            }
            let mut mixed = [0.; 3];
            let [sustain, bend, mod_wheel, pressure] = memory.midi;
            let response = 1. + 0.25 * sustain + (bend - 0.5) + mod_wheel + pressure;
            for (note, &voice) in memory.voices.iter().enumerate() {
                mixed[note % data.numOutputs as usize] +=
                    voice * gain * (response + memory.pressure[note]);
            }
            if corrupt {
                mixed[0] = f32::NAN;
                corrupt = false;
            }
            let cursor = memory.cursor;
            for channel in 0..2 {
                let input = if data.numInputs == 0 {
                    0.
                } else {
                    unsafe { *(*(*data.inputs).__field0.channelBuffers32.add(channel)).add(i) }
                };
                for (n, voice) in mixed.iter().enumerate().take(data.numOutputs as usize) {
                    if self.mono(OUT, n as i32) && channel != 0 {
                        continue;
                    }
                    let value = match self.kind {
                        PULSE if cfg!(feature = "instrument-timing") => {
                            let delayed = memory.delay[(cursor + 4) % 7][channel];
                            memory.delay[cursor][channel] = *voice;
                            delayed
                        }
                        ECHO => {
                            let latency = self.latency.get();
                            let wet = memory.delay[(cursor + 7 - latency) % 7][channel]
                                + memory.delay[(cursor + 3 - latency) % 7][channel] * 0.5;
                            memory.delay[cursor][channel] = input * gain;
                            wet
                        }
                        HYBRID if channel == 0 => input + voice,
                        HYBRID => {
                            context.projectTimeMusic as f32
                                + context.tempo as f32
                                + data.processMode as f32
                        }
                        _ => *voice,
                    };
                    let output = unsafe { (*data.outputs.add(n)).__field0.channelBuffers32 };
                    unsafe { *(*output.add(channel)).add(i) = value };
                }
            }
            memory.cursor = (cursor + 1) % 7;
        }
        if next == count {
            kResultOk
        } else {
            kResultFalse
        }
    }
}

impl IConnectionPointTrait for Processor<false> {
    unsafe fn connect(&self, other: *mut IConnectionPoint) -> tresult {
        let Some(other) = (unsafe { ComRef::from_raw(other) }) else {
            return kInvalidArgument;
        };
        let host = self.host.borrow();
        let Some(host) = host.as_ref() else {
            return kResultFalse;
        };
        let (mut class_id, mut interface_id) = (IMessage_iid, IMessage_iid);
        let mut ptr = std::ptr::null_mut();
        unsafe {
            let code = host.createInstance(&mut class_id, &mut interface_id, &mut ptr);
            if code != kResultOk {
                return code;
            }
            let Some(message) = ComPtr::<IMessage>::from_raw(ptr.cast()) else {
                return kResultFalse;
            };
            message.setMessageID(c"ready".as_ptr());
            let Some(attrs) = ComRef::from_raw(message.getAttributes()) else {
                return kResultFalse;
            };
            if attrs.setInt(c"channels".as_ptr(), 2) != kResultOk
                || other.notify(message.as_ptr()) != kResultOk
            {
                return kResultFalse;
            }
        }
        self.linked.set(true);
        kResultOk
    }

    unsafe fn disconnect(&self, _: *mut IConnectionPoint) -> tresult {
        self.linked.set(false);
        kResultOk
    }

    unsafe fn notify(&self, _: *mut IMessage) -> tresult {
        kNotImplemented
    }
}
