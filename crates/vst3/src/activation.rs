use crate::{
    Bus, Class, Direction, Fault, Installed, Media, Role, Setup, Tail,
    module::{Component, Module, check},
    state::Decoded,
};
use dispatch2::{DispatchQueue, MainThreadBound};
use objc2::MainThreadMarker;
use vst3::{
    ComPtr,
    Steinberg::{Vst::*, kNotImplemented, kResultOk},
};

/// The renderer has its own IAudioProcessor reference. UI lifecycle operations
/// and the last COM release stay on the main thread, including on early errors.
pub(super) struct Control {
    refs: Option<(ComPtr<IAudioProcessor>, MainThreadBound<Active>)>,
    running: bool,
}

impl Control {
    pub fn new(active: Active, main: MainThreadMarker) -> Self {
        Self {
            refs: Some((
                active.plugin.audio.clone(),
                MainThreadBound::new(active, main),
            )),
            running: false,
        }
    }

    pub fn audio(&self) -> &ComPtr<IAudioProcessor> {
        &self.refs.as_ref().unwrap().0
    }

    pub fn active(&self, main: MainThreadMarker) -> &Active {
        self.refs.as_ref().unwrap().1.get(main)
    }

    pub fn processing(&mut self, running: bool) -> Result<(), Fault> {
        if self.running != running {
            let code = unsafe { self.audio().setProcessing(running.into()) };
            // The SDK's default AudioEffect does not need this notification.
            if code != kResultOk && code != kNotImplemented {
                return Err(Fault::Processing(code));
            }
            self.running = running;
        }
        Ok(())
    }
}

impl Drop for Control {
    fn drop(&mut self) {
        let refs = self.refs.take().unwrap();
        let running = self.running;
        let retire = move || {
            if running {
                unsafe {
                    refs.0.setProcessing(0);
                }
            }
            drop(refs);
        };
        if MainThreadMarker::new().is_some() {
            retire();
        } else {
            // A control worker may retire a plan while the UI waits for it.
            // Avoid synchronously waiting on the UI queue in that situation.
            DispatchQueue::main().exec_async(retire);
        }
    }
}

pub(super) struct Active {
    pub plugin: Component,
    pub class: Class,
    pub latency: u32,
    pub tail: Tail,
    buses: Vec<Bus>,
    active: bool,
}

impl Active {
    pub fn prepare(
        installed: &Installed,
        setup: Setup,
        state: Option<Decoded>,
        main: MainThreadMarker,
    ) -> Result<Self, String> {
        let class = &installed.class;
        class.supports_mode(setup.role, setup.mode)?;
        let module = Module::open(&installed.module, main)?;
        let product = module
            .products()?
            .classes
            .into_iter()
            .find(|p| p.id() == class.id)
            .ok_or("VST3 class is no longer installed")?;
        let mut plugin = Component::open(module, &product)?;
        plugin.attach_controller()?;
        let verify = || -> Result<(), String> {
            let current = plugin.inspect(&product)?;
            current.supports_mode(setup.role, setup.mode)?;
            if current != *class {
                return Err("VST3 class or bus layout changed. Rescan before preparing it.".into());
            }
            Ok(())
        };
        verify()?;
        if let Some(state) = state {
            plugin.restore(state)?;
            verify()?;
        }
        let layouts = |direction| {
            class
                .buses
                .iter()
                .filter(|bus| bus.direction == direction)
                .filter_map(|bus| bus.arrangement)
                .collect::<Vec<_>>()
        };
        let mut inputs = layouts(Direction::Input);
        let mut outputs = layouts(Direction::Output);
        check(
            unsafe {
                plugin.audio.setBusArrangements(
                    inputs.as_mut_ptr(),
                    inputs.len() as i32,
                    outputs.as_mut_ptr(),
                    outputs.len() as i32,
                )
            },
            "setBusArrangements",
        )?;
        verify()?;
        let mut config = ProcessSetup {
            processMode: setup.mode.raw(),
            symbolicSampleSize: SymbolicSampleSizes_::kSample32 as i32,
            maxSamplesPerBlock: setup.max_frames as i32,
            sampleRate: setup.sample_rate.into(),
        };
        check(
            unsafe { plugin.audio.setupProcessing(&mut config) },
            "setupProcessing",
        )?;
        let mut result = Self {
            class: class.clone(),
            plugin,
            latency: 0,
            tail: Tail::Frames(0),
            active: false,
            buses: Vec::new(),
        };
        for bus in &class.buses {
            // One event feed, one main audio mix, and every audio output.
            let enabled = match (bus.media, bus.direction) {
                (Media::Audio, Direction::Output) => {
                    setup.role == Role::Instrument || !bus.auxiliary
                }
                (Media::Audio, Direction::Input) => !bus.auxiliary,
                (Media::Event, Direction::Input) => Some(bus.index) == class.event_input(),
                (Media::Event, Direction::Output) => false,
            };
            check(
                unsafe {
                    result.plugin.component.activateBus(
                        bus.media as i32,
                        bus.direction as i32,
                        bus.index as i32,
                        enabled.into(),
                    )
                },
                "activateBus",
            )?;
            if enabled {
                result.buses.push(bus.clone());
            }
        }
        check(unsafe { result.plugin.component.setActive(1) }, "setActive")?;
        result.active = true;
        // A notification during initial state restore is already accounted for
        // by the first activation. Later changes invalidate this plan snapshot.
        result.plugin.latency_change.acknowledge();
        let latency = unsafe { result.plugin.audio.getLatencySamples() };
        // One aligned stereo signal at the limit needs 8 MiB of delay storage.
        if latency > 1_048_576 {
            return Err(format!(
                "Unsupported VST3 {:?} latency of {latency} frames. Maximum 1,048,576 frames.",
                setup.role
            ));
        }
        let samples = unsafe { result.plugin.audio.getTailSamples() };
        result.latency = latency;
        result.tail = if samples == kInfiniteTail {
            Tail::Infinite
        } else {
            Tail::Frames(samples)
        };
        Ok(result)
    }
}

impl Drop for Active {
    fn drop(&mut self) {
        unsafe {
            if self.active {
                self.plugin.component.setActive(0);
            }
            for bus in self.buses.iter().rev() {
                self.plugin.component.activateBus(
                    bus.media as i32,
                    bus.direction as i32,
                    bus.index as i32,
                    0,
                );
            }
        }
    }
}

impl crate::Class {
    pub(super) fn event_input(&self) -> Option<u32> {
        self.buses
            .iter()
            .find(|b| b.media == Media::Event && b.direction == Direction::Input && !b.auxiliary)
            .map(|b| b.index)
    }
}
