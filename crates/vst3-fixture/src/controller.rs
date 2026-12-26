use super::*;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
use vst3::{ComPtr, ComRef};

// Three bytes exercise embedded NULs, non-UTF8 state and a non-default gain.
pub(super) fn write_state(stream: *mut IBStream, tag: u8, value: u8) -> tresult {
    let Some(stream) = (unsafe { ComRef::from_raw(stream) }) else {
        return kInvalidArgument;
    };
    let mut data = [tag, 0, value];
    unsafe { stream.write(data.as_mut_ptr().cast(), 3, std::ptr::null_mut()) }
}

pub(super) fn read_state(stream: *mut IBStream, tag: u8, value: &Cell<u8>) -> tresult {
    let Some(stream) = (unsafe { ComRef::from_raw(stream) }) else {
        return kInvalidArgument;
    };
    let mut data = [0u8; 3];
    let mut count = 0;
    if unsafe { stream.read(data.as_mut_ptr().cast(), 3, &mut count) } != kResultOk
        || count != 3
        || data[0] != tag
        || data[1] != 0
    {
        return kResultFalse;
    }
    // A reserved fixture byte simulates an unsupported mandatory stream.
    if data[2] == 255 {
        return kNotImplemented;
    }
    value.set(data[2]);
    kResultOk
}

pub(super) struct Controller {
    pub(super) gain: Rc<Cell<u8>>,
    pub(super) ui: Rc<Cell<u8>>,
    pub(super) mode: Rc<Cell<u8>>,
    pub(super) inventory: Rc<Cell<u8>>,
    handler: RefCell<Option<ComPtr<IComponentHandler>>>,
    linked: Cell<bool>,
    ready: Cell<bool>,
}

impl Default for Controller {
    fn default() -> Self {
        Self {
            gain: Rc::new(Cell::new(50)),
            ui: Rc::default(),
            mode: Rc::default(),
            inventory: Rc::default(),
            handler: RefCell::default(),
            linked: Cell::default(),
            ready: Cell::default(),
        }
    }
}

impl Controller {
    pub(super) fn attached(&self) -> bool {
        self.handler.borrow().is_some()
    }

    fn controls(&self) -> &Controller {
        self
    }

    fn install(&self, handler: Option<ComRef<'_, IComponentHandler>>) -> tresult {
        if let Some(handler) = handler {
            if self.attached() {
                return kResultFalse;
            }
            #[cfg(feature = "effect-latency")]
            RESTARTS.with_borrow_mut(|handlers| handlers.push(handler.to_com_ptr()));
            self.handler.replace(Some(handler.to_com_ptr()));
            HANDLERS.fetch_add(1, Ordering::Relaxed);
        } else if let Some(_handler) = self.handler.take() {
            #[cfg(feature = "effect-latency")]
            RESTARTS.with_borrow_mut(|handlers| {
                handlers.retain(|candidate| candidate.as_ptr() != _handler.as_ptr())
            });
            HANDLERS.fetch_sub(1, Ordering::Relaxed);
        }
        kResultOk
    }
}

impl Processor<true> {
    fn controls(&self) -> &Controller {
        &self.controller
    }
}

impl Class for Controller {
    type Interfaces = (IEditController, IConnectionPoint, IMidiMapping);
}

impl IPluginBaseTrait for Controller {
    unsafe fn initialize(&self, _: *mut FUnknown) -> tresult {
        self.ui.set(77);
        INITIALIZED.fetch_add(1, Ordering::Relaxed);
        kResultOk
    }
    unsafe fn terminate(&self) -> tresult {
        if self.attached() || self.linked.get() {
            return kResultFalse;
        }
        INITIALIZED.fetch_sub(1, Ordering::Relaxed);
        kResultOk
    }
}

// Exercise exactly the same controller contract on a separate object and on
// the processor itself. The latter must only be initialized and terminated once.
macro_rules! controller {
    ($target:ty) => {
        impl IEditControllerTrait for $target {
            unsafe fn setComponentState(&self, stream: *mut IBStream) -> tresult {
                let result = read_state(stream, 0xff, &self.controls().gain);
                if result != kResultOk {
                    return result;
                }
                match self.controls().gain.get() {
                    25 => kNotImplemented, // Controller does not mirror component state.
                    254 => kResultFalse,   // Explicit rejection must abort restoration.
                    _ => kResultOk,
                }
            }
            unsafe fn setState(&self, stream: *mut IBStream) -> tresult {
                let result = read_state(stream, 0xfe, &self.controls().ui);
                if result == kResultOk {
                    self.controls()
                        .inventory
                        .set(match self.controls().ui.get() {
                            27 => 1,
                            31 => 2,
                            _ => 0,
                        });
                }
                result
            }
            unsafe fn getState(&self, stream: *mut IBStream) -> tresult {
                write_state(stream, 0xfe, self.controls().ui.get())
            }
            unsafe fn getParameterCount(&self) -> i32 {
                if self.controls().inventory.get() == 2 {
                    1
                } else {
                    2
                }
            }
            unsafe fn getParameterInfo(&self, index: i32, out: *mut ParameterInfo) -> tresult {
                let key = match (self.controls().inventory.get(), index) {
                    (0, 0) | (1, 1) => 7,
                    (0, 1) | (1 | 2, 0) => 701,
                    _ => return kInvalidArgument,
                };
                if out.is_null() {
                    return kInvalidArgument;
                }
                let mut info: ParameterInfo = unsafe { std::mem::zeroed() };
                info.id = key;
                info.flags = ParameterInfo_::ParameterFlags_::kCanAutomate;
                if key == 7 {
                    wide(&mut info.title, "Gain");
                    wide(&mut info.units, "%");
                    info.defaultNormalizedValue = 0.5;
                } else {
                    wide(&mut info.title, "Mode");
                    info.stepCount = 4;
                }
                unsafe { out.write(info) };
                kResultOk
            }
            unsafe fn getParamStringByValue(
                &self,
                id: u32,
                value: f64,
                out: *mut String128,
            ) -> tresult {
                let Some(out) = (unsafe { out.as_mut() }) else {
                    return kInvalidArgument;
                };
                match id {
                    7 => wide(out, &format!("{:.0}", value * 100.)),
                    701 => wide(out, &format!("Mode {:.0}", value * 4.)),
                    _ => return kInvalidArgument,
                }
                kResultOk
            }
            unsafe fn getParamValueByString(&self, _: u32, _: *mut TChar, _: *mut f64) -> tresult {
                kNotImplemented
            }
            unsafe fn normalizedParamToPlain(&self, _: u32, value: f64) -> f64 {
                value
            }
            unsafe fn plainParamToNormalized(&self, _: u32, value: f64) -> f64 {
                value
            }
            unsafe fn getParamNormalized(&self, id: u32) -> f64 {
                match id {
                    7 => f64::from(self.controls().gain.get()) / 100.,
                    701 => f64::from(self.controls().mode.get()) / 4.,
                    _ => 0.,
                }
            }
            unsafe fn setParamNormalized(&self, id: u32, value: f64) -> tresult {
                match id {
                    7 => self.controls().gain.set((value * 100.).round() as u8),
                    701 => self.controls().mode.set((value * 4.).round() as u8),
                    _ => return kInvalidArgument,
                }
                // Deliberately echo a host set to exercise feedback suppression.
                if let Some(handler) = self.controls().handler.borrow().as_ref() {
                    unsafe { handler.performEdit(id, value) };
                }
                kResultOk
            }
            unsafe fn setComponentHandler(&self, handler: *mut IComponentHandler) -> tresult {
                self.controls()
                    .install(unsafe { ComRef::from_raw(handler) })
            }
            unsafe fn createView(&self, kind: FIDString) -> *mut IPlugView {
                let controls = self.controls();
                let handler = controls.handler.borrow();
                if controls.linked.get()
                    && !kind.is_null()
                    && unsafe { std::ffi::CStr::from_ptr(kind) } == c"editor"
                    && let Some(handler) = handler.as_ref()
                {
                    return super::editor::view(controls, handler.clone());
                }
                std::ptr::null_mut()
            }
        }
    };
}
controller!(Controller);
controller!(Processor<true>);

pub(super) const MIDI: [u32; 4] = [60_064, 60_129, 60_001, 60_128];

macro_rules! midi_mapping {
    ($target:ty) => {
        impl IMidiMappingTrait for $target {
            unsafe fn getMidiControllerAssignment(
                &self,
                bus: i32,
                channel: i16,
                cc: i16,
                out: *mut u32,
            ) -> tresult {
                let Some(out) = (unsafe { out.as_mut() }) else {
                    return kInvalidArgument;
                };
                if bus != 0 || channel != 0 {
                    return kResultFalse;
                }
                *out = match cc {
                    64 => MIDI[0],
                    129 => MIDI[1],
                    1 => MIDI[2],
                    128 => MIDI[3],
                    _ => return kResultFalse,
                };
                kResultOk
            }
        }
    };
}
midi_mapping!(Controller);
midi_mapping!(Processor<true>);

impl IConnectionPointTrait for Controller {
    unsafe fn connect(&self, _: *mut IConnectionPoint) -> tresult {
        if !self.ready.get() {
            return kResultFalse;
        }
        self.linked.set(true);
        kResultOk
    }

    unsafe fn disconnect(&self, _: *mut IConnectionPoint) -> tresult {
        self.linked.set(false);
        kResultOk
    }

    unsafe fn notify(&self, message: *mut IMessage) -> tresult {
        let Some(message) = (unsafe { ComRef::from_raw(message) }) else {
            return kInvalidArgument;
        };
        let mut channels = 0;
        unsafe {
            let id = message.getMessageID();
            let Some(attrs) = ComRef::from_raw(message.getAttributes()) else {
                return kResultFalse;
            };
            if !self.attached()
                || id.is_null()
                || std::ffi::CStr::from_ptr(id) != c"ready"
                || attrs.getInt(c"channels".as_ptr(), &mut channels) != kResultOk
                || channels != 2
            {
                return kResultFalse;
            }
        }
        self.ready.set(true);
        kResultOk
    }
}
