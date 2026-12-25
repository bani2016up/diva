use super::*;
use std::cell::{Cell, RefCell};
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

#[derive(Default)]
pub(super) struct Controller {
    gain: Cell<u8>,
    ui: Cell<u8>,
    handler: RefCell<Option<ComPtr<IComponentHandler>>>,
    linked: Cell<bool>,
    ready: Cell<bool>,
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
            if self.attached()
                || unsafe {
                    handler.beginEdit(7) != kNotImplemented
                        || handler.performEdit(7, 0.5) != kNotImplemented
                        || handler.endEdit(7) != kNotImplemented
                        || handler.restartComponent(1) != kNotImplemented
                }
            {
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
    type Interfaces = (IEditController, IConnectionPoint);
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
                read_state(stream, 0xfe, &self.controls().ui)
            }
            unsafe fn getState(&self, stream: *mut IBStream) -> tresult {
                write_state(stream, 0xfe, self.controls().ui.get())
            }
            unsafe fn getParameterCount(&self) -> i32 {
                0
            }
            unsafe fn getParameterInfo(&self, _: i32, _: *mut ParameterInfo) -> tresult {
                kInvalidArgument
            }
            unsafe fn getParamStringByValue(&self, _: u32, _: f64, _: *mut String128) -> tresult {
                kNotImplemented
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
            unsafe fn getParamNormalized(&self, _: u32) -> f64 {
                0.0
            }
            unsafe fn setParamNormalized(&self, _: u32, _: f64) -> tresult {
                kInvalidArgument
            }
            unsafe fn setComponentHandler(&self, handler: *mut IComponentHandler) -> tresult {
                self.controls()
                    .install(unsafe { ComRef::from_raw(handler) })
            }
            unsafe fn createView(&self, _: FIDString) -> *mut IPlugView {
                std::ptr::null_mut()
            }
        }
    };
}
controller!(Controller);
controller!(Processor<true>);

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
