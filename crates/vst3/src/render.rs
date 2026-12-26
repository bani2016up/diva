use crate::{
    Direction, Installed, Media, Role,
    activation::{Active, Control},
    events::Events,
};
use objc2::MainThreadMarker;
use std::ptr;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use vst3::{ComWrapper, Steinberg::Vst::*, Steinberg::*};

use diva_domain::{Id, Requirement};

type Frame = [f32; 2];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mode {
    Live,
    Offline,
}

#[derive(Clone, Copy, Debug)]
pub struct Setup {
    pub role: Role,
    pub mode: Mode,
    pub sample_rate: u32,
    pub max_frames: usize,
}

#[derive(Clone, Copy, Debug)]
pub struct Transport {
    pub position: u64,
    pub tempo: f64,
    pub numerator: u8,
    pub denominator: u8,
    pub playing: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Note {
    pub offset: usize,
    pub pitch: u8,
    /// MIDI velocity. Zero releases a held pitch.
    pub velocity: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Tail {
    Frames(u32),
    Infinite,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Fault {
    #[error("Invalid VST3 block size, input or transport")]
    Block,
    #[error("Invalid VST3 note timing, pitch, velocity or event capacity")]
    Event,
    #[error("VST3 setProcessing failed ({0})")]
    Processing(i32),
    #[error("VST3 audio processing failed ({0})")]
    Process(i32),
    #[error("Nonfinite VST3 output")]
    NonFinite,
    #[error("VST3 technical latency changed")]
    LatencyChanged,
}

impl Mode {
    pub(super) fn raw(self) -> i32 {
        match self {
            Self::Live => ProcessModes_::kRealtime as i32,
            Self::Offline => ProcessModes_::kOffline as i32,
        }
    }
}

impl Transport {
    pub(super) fn quarters(self, rate: u32, offset: usize) -> f64 {
        let frame = self.position as f64 + if self.playing { offset as f64 } else { 0. };
        frame * self.tempo / (60. * f64::from(rate))
    }

    fn context(self, rate: u32) -> Result<ProcessContext, Fault> {
        use ProcessContext_::StatesAndFlags_::*;
        if self.position > i64::MAX as u64
            || !self.tempo.is_finite()
            || self.tempo <= 0.
            || !self.denominator.is_power_of_two()
            || self.numerator == 0
        {
            return Err(Fault::Block);
        }
        let quarters = self.quarters(rate, 0);
        let bar = 4. * f64::from(self.numerator) / f64::from(self.denominator);
        if !quarters.is_finite() {
            return Err(Fault::Block);
        }
        Ok(ProcessContext {
            state: kProjectTimeMusicValid
                | kTempoValid
                | kTimeSigValid
                | kBarPositionValid
                | if self.playing { kPlaying } else { 0 },
            sampleRate: rate.into(),
            projectTimeSamples: self.position as i64,
            projectTimeMusic: quarters,
            barPositionMusic: (quarters / bar).floor() * bar,
            tempo: self.tempo,
            timeSigNumerator: self.numerator.into(),
            timeSigDenominator: self.denominator.into(),
            ..unsafe { std::mem::zeroed() }
        })
    }
}

/// Read-only invalidation token shared by the graph compiler and processor.
#[derive(Clone, Default)]
pub struct LatencyChange(Arc<AtomicBool>);

impl LatencyChange {
    pub fn pending(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }

    pub(super) fn acknowledge(&self) {
        self.0.store(false, Ordering::Release);
    }

    pub(super) fn invalidate(&self) {
        self.0.store(true, Ordering::Release);
    }
}

/// A prepared instance has one mutable owner. Transfer to the renderer, then
/// return it to a control worker for retirement outside the audio callback.
pub struct Instance {
    node: Id,
    setup: Setup,
    control: Control,
    latency: u32,
    change: LatencyChange,
    tail: Tail,
    events: Option<ComWrapper<Events>>,
    inputs: Buffers,
    outputs: Buffers,
    main: Vec<Vec<Frame>>,
    valid: usize,
}

impl Installed {
    /// Load only a trusted, explicitly selected class. This runs native code
    /// in process on the main thread. A successful scan is not a sandbox.
    pub fn prepare(&self, node: Id, setup: Setup) -> Result<Instance, String> {
        self.prepare_with(node, setup, None)
    }

    /// Reject mismatched project state before loading the local module.
    pub fn restore(
        &self,
        node: Id,
        setup: Setup,
        requirement: &Requirement,
    ) -> Result<Instance, String> {
        let state = self.class.decode(node, setup.role, requirement)?;
        self.prepare_with(node, setup, Some(state))
    }

    fn prepare_with(
        &self,
        node: Id,
        setup: Setup,
        state: Option<crate::state::Decoded>,
    ) -> Result<Instance, String> {
        let main = MainThreadMarker::new().ok_or("Prepare VST3 on the macOS main thread")?;
        if !(8000..=384_000).contains(&setup.sample_rate)
            || !(1..=16_384).contains(&setup.max_frames)
        {
            return Err("Invalid VST3 sample rate or maximum block size".into());
        }
        let active = Active::prepare(self, setup, state, main)?;
        let outputs = Buffers::new(self, Direction::Output, setup.max_frames);
        Ok(Instance {
            node,
            setup,
            latency: active.latency,
            change: active.plugin.latency_change.clone(),
            tail: active.tail,
            control: Control::new(active, main),
            events: self.class.event_input().map(Events::new),
            inputs: Buffers::new(self, Direction::Input, setup.max_frames),
            main: vec![vec![[0.; 2]; setup.max_frames]; outputs.data.len()],
            outputs,
            valid: 0,
        })
    }
}

impl Instance {
    /// Capture while the main thread has exclusive ownership of the instance.
    pub fn requirement(&mut self) -> Result<Requirement, String> {
        let main = MainThreadMarker::new().ok_or("Capture VST3 state on the macOS main thread")?;
        let active = self.control.active(main);
        active
            .plugin
            .snapshot(&active.class, self.node, self.setup.role)
    }

    pub fn node(&self) -> Id {
        self.node
    }
    pub fn latency(&self) -> u32 {
        self.latency
    }
    pub fn latency_change(&self) -> LatencyChange {
        self.change.clone()
    }
    pub fn tail(&self) -> Tail {
        self.tail
    }

    /// The last successful block, by VST3 audio output bus index.
    pub fn output(&self, bus: usize) -> Option<&[Frame]> {
        if self.setup.role == Role::Effect && self.outputs.buses.get(bus)?.auxiliary {
            return None;
        }
        self.main
            .get(bus)
            .filter(|_| self.valid > 0)
            .map(|samples| &samples[..self.valid])
    }

    pub fn reset(&mut self) -> Result<(), Fault> {
        self.valid = 0;
        self.control.processing(false)
    }

    /// Deliver one block to the processor. Inputs are already mixed by Diva.
    /// The host performs no allocation, file access or locking in this method.
    pub fn process(
        &mut self,
        time: Transport,
        frames: usize,
        input: Option<&[Frame]>,
        notes: &[Note],
    ) -> Result<(), Fault> {
        self.valid = 0;
        if self.change.pending() {
            return Err(Fault::LatencyChanged);
        }
        if frames == 0
            || frames > self.setup.max_frames
            || input.is_some() != (self.setup.role == Role::Effect)
            || input.is_some_and(|samples| samples.len() != frames)
        {
            return Err(Fault::Block);
        }
        let mut context = time.context(self.setup.sample_rate)?;
        let events = if let Some(list) = &self.events {
            list.fill(notes, frames, time, self.setup.sample_rate)?;
            list.as_com_ref::<IEventList>().unwrap().as_ptr()
        } else if notes.is_empty() {
            ptr::null_mut()
        } else {
            return Err(Fault::Event);
        };

        self.control.processing(true)?;
        // Descriptor and channel pointer lifetimes cover exactly this call.
        let mut input_channels = [[ptr::null_mut(); 2]; 128];
        let mut output_channels = [[ptr::null_mut(); 2]; 128];
        self.inputs.bind(&mut input_channels, frames, input);
        self.outputs.bind(&mut output_channels, frames, None);
        let mut data = ProcessData {
            processMode: self.setup.mode.raw(),
            symbolicSampleSize: SymbolicSampleSizes_::kSample32 as i32,
            numSamples: frames as i32,
            numInputs: self.inputs.data.len() as i32,
            numOutputs: self.outputs.data.len() as i32,
            inputs: self.inputs.pointer(),
            outputs: self.outputs.pointer(),
            inputEvents: events,
            outputEvents: ptr::null_mut(),
            inputParameterChanges: ptr::null_mut(),
            outputParameterChanges: ptr::null_mut(),
            processContext: &mut context,
        };
        let code = unsafe { self.control.audio().process(&mut data) };
        if self.change.pending() {
            return Err(Fault::LatencyChanged);
        }
        if code != kResultOk {
            return Err(Fault::Process(code));
        }
        for (samples, bus) in self.main.iter_mut().zip(&self.outputs.buses) {
            if self.setup.role == Role::Effect && bus.auxiliary {
                continue;
            }
            let right = bus.channels - 1;
            for (i, sample) in samples.iter_mut().take(frames).enumerate() {
                *sample = [bus.samples[0][i], bus.samples[right][i]];
                if !sample[0].is_finite() || !sample[1].is_finite() {
                    return Err(Fault::NonFinite);
                }
            }
        }
        self.valid = frames;
        Ok(())
    }
}

struct Planar {
    channels: usize,
    auxiliary: bool,
    samples: [Vec<f32>; 2],
}

struct Buffers {
    direction: Direction,
    buses: Vec<Planar>,
    data: Vec<AudioBusBuffers>,
}

impl Buffers {
    fn new(plugin: &Installed, direction: Direction, capacity: usize) -> Self {
        let buses = plugin
            .class
            .buses
            .iter()
            .filter(|b| b.media == Media::Audio && b.direction == direction)
            .map(|b| Planar {
                channels: b.channels as usize,
                auxiliary: b.auxiliary,
                samples: [vec![0.; capacity], vec![0.; capacity]],
            })
            .collect::<Vec<_>>();
        let data = vec![unsafe { std::mem::zeroed() }; buses.len()];
        Self {
            direction,
            buses,
            data,
        }
    }

    fn pointer(&mut self) -> *mut AudioBusBuffers {
        if self.data.is_empty() {
            ptr::null_mut()
        } else {
            self.data.as_mut_ptr()
        }
    }

    fn bind(&mut self, channels: &mut [[*mut f32; 2]], frames: usize, input: Option<&[Frame]>) {
        for ((bus, data), pointers) in self.buses.iter_mut().zip(&mut self.data).zip(channels) {
            for (index, ptr) in pointers.iter_mut().enumerate().take(bus.channels) {
                let samples = &mut bus.samples[index][..frames];
                if let Some(input) = input.filter(|_| !bus.auxiliary) {
                    for (dst, src) in samples.iter_mut().zip(input) {
                        *dst = if bus.channels == 1 {
                            (src[0] + src[1]) * 0.5
                        } else {
                            src[index]
                        };
                    }
                } else {
                    samples.fill(0.);
                }
                *ptr = samples.as_mut_ptr();
            }
            *data = AudioBusBuffers {
                numChannels: bus.channels as i32,
                silenceFlags: if self.direction == Direction::Input
                    && (input.is_none() || bus.auxiliary)
                {
                    (1 << bus.channels) - 1
                } else {
                    0
                },
                __field0: AudioBusBuffers__type0 {
                    channelBuffers32: pointers.as_mut_ptr(),
                },
            };
        }
    }
}
