//! Minimal in-process view that exercises a real AppKit parent and the native
//! view/frame ABI. The exported action drives the same callbacks as a plug-in UI.
use super::{controller::Controller, *};
use std::{
    cell::{Cell, RefCell},
    ptr,
    rc::{Rc, Weak},
};
use vst3::{ComPtr, ComRef};

thread_local! {
    static VIEWS: RefCell<Vec<Weak<State>>> = const { RefCell::new(Vec::new()) };
}

struct State {
    gain: Rc<Cell<u8>>,
    ui: Rc<Cell<u8>>,
    inventory: Rc<Cell<u8>>,
    handler: ComPtr<IComponentHandler>,
    attached: Cell<bool>,
}

struct View {
    state: Rc<State>,
    size: Cell<ViewRect>,
    ptr: Cell<*mut IPlugView>,
    frame: RefCell<Option<ComPtr<IPlugFrame>>>,
}

pub(super) fn view(controller: &Controller, handler: ComPtr<IComponentHandler>) -> *mut IPlugView {
    let view = ComWrapper::new(View {
        state: Rc::new(State {
            gain: controller.gain.clone(),
            ui: controller.ui.clone(),
            inventory: controller.inventory.clone(),
            handler,
            attached: false.into(),
        }),
        size: Cell::new(rectangle(280, 160)),
        ptr: Cell::new(ptr::null_mut()),
        frame: RefCell::default(),
    });
    let plugin = view.to_com_ptr::<IPlugView>().unwrap();
    view.ptr.set(plugin.as_ptr());
    plugin.into_raw()
}

fn rectangle(width: i32, height: i32) -> ViewRect {
    ViewRect {
        left: 0,
        top: 0,
        right: width,
        bottom: height,
    }
}

#[unsafe(no_mangle)]
extern "system" fn DivaFixtureEditView(index: usize, gain: u8, inventory: u8) -> tresult {
    let state = VIEWS.with(|views| {
        views
            .borrow()
            .iter()
            .filter_map(Weak::upgrade)
            .filter(|state| state.attached.get())
            .nth(index)
    });
    let Some(state) = state else {
        return kResultFalse;
    };
    let handler = &state.handler;
    state.gain.set(gain);
    state.ui.set(gain);
    state.inventory.set(inventory);
    unsafe {
        if handler.beginEdit(7) != kResultOk
            || handler.performEdit(7, f64::from(gain) / 100.) != kResultOk
            || handler.endEdit(7) != kResultOk
        {
            return kResultFalse;
        }
        handler.restartComponent(
            RestartFlags_::kParamTitlesChanged | RestartFlags_::kParamValuesChanged,
        )
    }
}

impl Class for View {
    type Interfaces = (IPlugView,);
}

impl IPlugViewTrait for View {
    unsafe fn isPlatformTypeSupported(&self, kind: FIDString) -> tresult {
        if !kind.is_null() && unsafe { std::ffi::CStr::from_ptr(kind) } == c"NSView" {
            kResultOk
        } else {
            kResultFalse
        }
    }

    unsafe fn attached(&self, parent: *mut c_void, kind: FIDString) -> tresult {
        if parent.is_null()
            || unsafe { self.isPlatformTypeSupported(kind) } != kResultOk
            || self.state.attached.get()
        {
            return kInvalidArgument;
        }
        let Some(frame) = self.frame.borrow().clone() else {
            return kResultFalse;
        };
        let mut resized = rectangle(420, 180);
        if unsafe { frame.resizeView(self.ptr.get(), &mut resized) } != kResultOk {
            return kResultFalse;
        }
        self.state.attached.set(true);
        VIEWS.with(|views| {
            let mut views = views.borrow_mut();
            views.retain(|view| view.strong_count() > 0);
            views.push(Rc::downgrade(&self.state));
        });
        kResultOk
    }

    unsafe fn removed(&self) -> tresult {
        if self.state.attached.replace(false) {
            kResultOk
        } else {
            kResultFalse
        }
    }

    unsafe fn onWheel(&self, _: f32) -> tresult {
        kResultFalse
    }
    unsafe fn onKeyDown(&self, _: u16, _: i16, _: i16) -> tresult {
        kResultFalse
    }
    unsafe fn onKeyUp(&self, _: u16, _: i16, _: i16) -> tresult {
        kResultFalse
    }

    unsafe fn getSize(&self, rect: *mut ViewRect) -> tresult {
        if rect.is_null() {
            return kInvalidArgument;
        }
        unsafe { rect.write(self.size.get()) };
        kResultOk
    }

    unsafe fn onSize(&self, rect: *mut ViewRect) -> tresult {
        let Some(rect) = (unsafe { rect.as_ref() }) else {
            return kInvalidArgument;
        };
        self.size.set(*rect);
        kResultOk
    }

    unsafe fn onFocus(&self, _: TBool) -> tresult {
        kResultOk
    }

    unsafe fn setFrame(&self, frame: *mut IPlugFrame) -> tresult {
        self.frame
            .replace(unsafe { ComRef::from_raw(frame) }.map(|frame| frame.to_com_ptr()));
        kResultOk
    }

    unsafe fn canResize(&self) -> tresult {
        kResultOk
    }

    unsafe fn checkSizeConstraint(&self, rect: *mut ViewRect) -> tresult {
        let Some(rect) = (unsafe { rect.as_mut() }) else {
            return kInvalidArgument;
        };
        rect.right = rect.right.max(rect.left + 200);
        rect.bottom = rect.bottom.max(rect.top + 100);
        kResultOk
    }
}
