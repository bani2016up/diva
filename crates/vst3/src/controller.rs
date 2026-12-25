//! A controller posts UI edits to its owning instance. No project or view is
//! entered from a plug-in callback, including during state restoration.
use objc2::MainThreadMarker;
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    rc::Rc,
};
use vst3::Steinberg::{Vst::*, *};

#[derive(Clone, Debug, Default)]
pub struct ControllerEdits {
    pub values: BTreeMap<u32, f64>,
    pub gestures: std::collections::BTreeSet<u32>,
    pub refresh_values: bool,
    pub refresh_parameters: bool,
    pub dirty: bool,
}

impl ControllerEdits {
    pub fn has_changes(&self) -> bool {
        self.dirty || self.refresh_parameters || self.refresh_values || !self.values.is_empty()
    }
}

#[derive(Default)]
pub(super) struct Inbox {
    changes: RefCell<ControllerEdits>,
    suppress: Cell<bool>,
}

impl Inbox {
    pub fn take(&self) -> ControllerEdits {
        let mut edits = self.changes.borrow_mut();
        let gestures = edits.gestures.clone();
        let result = std::mem::take(&mut *edits);
        edits.gestures = gestures;
        result
    }

    pub fn ignore_callbacks<T>(&self, action: impl FnOnce() -> T) -> T {
        let previous = self.suppress.replace(true);
        let result = action();
        self.suppress.set(previous);
        result
    }
}

pub(super) struct Handler {
    pub inbox: Rc<Inbox>,
    pub latency_change: crate::LatencyChange,
}

impl vst3::Class for Handler {
    type Interfaces = (IComponentHandler, IComponentHandler2);
}

impl Handler {
    fn on_main(&self, action: impl FnOnce(&mut ControllerEdits)) -> tresult {
        if MainThreadMarker::new().is_none() {
            return kResultFalse;
        }
        if !self.inbox.suppress.get() {
            action(&mut self.inbox.changes.borrow_mut());
        }
        kResultOk
    }
}

impl IComponentHandlerTrait for Handler {
    unsafe fn beginEdit(&self, id: ParamID) -> tresult {
        self.on_main(|edits| {
            if edits.gestures.len() < crate::parameters::MAX_PARAMETERS {
                edits.gestures.insert(id);
            }
        })
    }

    unsafe fn performEdit(&self, id: ParamID, value: ParamValue) -> tresult {
        if !(0. ..=1.).contains(&value) {
            return kInvalidArgument;
        }
        self.on_main(|edits| {
            if edits.values.len() < crate::parameters::MAX_PARAMETERS
                || edits.values.contains_key(&id)
            {
                edits.values.insert(id, value);
            }
        })
    }

    unsafe fn endEdit(&self, id: ParamID) -> tresult {
        self.on_main(|edits| {
            edits.gestures.remove(&id);
        })
    }

    unsafe fn restartComponent(&self, flags: i32) -> tresult {
        use RestartFlags_::*;
        if flags & kLatencyChanged != 0 {
            self.latency_change.invalidate();
        }
        let ui_flags = kParamTitlesChanged | kParamValuesChanged;
        if flags & !(ui_flags | kLatencyChanged) != 0 {
            return kNotImplemented;
        }
        if flags & ui_flags == 0 {
            return kResultOk;
        }
        self.on_main(|edits| {
            edits.refresh_parameters |= flags & kParamTitlesChanged != 0;
            edits.refresh_values |= flags & kParamValuesChanged != 0;
        })
    }
}

impl IComponentHandler2Trait for Handler {
    unsafe fn setDirty(&self, state: TBool) -> tresult {
        self.on_main(|edits| edits.dirty |= state != 0)
    }

    unsafe fn requestOpenEditor(&self, _: FIDString) -> tresult {
        kNotImplemented
    }

    unsafe fn startGroupEdit(&self) -> tresult {
        kNotImplemented
    }

    unsafe fn finishGroupEdit(&self) -> tresult {
        kNotImplemented
    }
}
