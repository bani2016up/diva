//! An editor owns a UI-side instance. Audio rendering owns separate processor
//! instances and keeps running when this window is opened or closed.
use crate::{Instance, module::check};
use objc2::MainThreadMarker;
use rune_objc::{
    app_kit::{NSBackingStoreType, NSWindow, NSWindowStyleMask},
    cf::NSString,
    class, msg_send,
    retained::Retained,
    runtime::{AnyObject, NSPoint, NSRect, NSSize},
};
use std::{cell::Cell, ptr};
use vst3::{
    ComPtr, ComRef, ComWrapper,
    Steinberg::{Vst::IEditControllerTrait, *},
};

pub struct Editor {
    // Drop the view and its frame before the controller that created it.
    view: Option<View>,
    instance: Instance,
    main: MainThreadMarker,
}

impl Editor {
    pub fn new(instance: Instance) -> Result<Self, String> {
        let main = MainThreadMarker::new().ok_or("Open VST3 editors on the macOS main thread")?;
        Ok(Self {
            view: None,
            instance,
            main,
        })
    }

    pub fn instance(&self) -> &Instance {
        &self.instance
    }

    pub fn instance_mut(&mut self) -> &mut Instance {
        &mut self.instance
    }

    /// False selects the host parameter controls for a plugin without an NSView.
    pub fn show(&mut self, title: &str) -> Result<bool, String> {
        if self.view.as_ref().is_some_and(|view| !view.visible()) {
            self.close();
        }
        if let Some(view) = &self.view {
            view.show();
            return Ok(true);
        }
        let Some(controller) = self.instance.component(self.main).controller() else {
            return Ok(false);
        };
        let Some(view) = (unsafe { ComPtr::from_raw(controller.createView(c"editor".as_ptr())) })
        else {
            return Ok(false);
        };
        if unsafe { view.isPlatformTypeSupported(c"NSView".as_ptr()) } != kResultOk {
            return Ok(false);
        }
        let view = View::attach(view, title)?;
        view.show();
        self.view = Some(view);
        Ok(true)
    }

    pub fn visible(&self) -> bool {
        self.view.as_ref().is_some_and(View::visible)
    }

    pub fn size(&self) -> Option<(i32, i32)> {
        self.view.as_ref().map(|view| view.frame.size.get())
    }

    /// Synchronize the AppKit close button, focus changes and user resizing.
    /// The caller can still read final controller edits after the view detaches.
    pub fn poll(&mut self) -> Result<bool, String> {
        let Some(view) = &self.view else {
            return Ok(false);
        };
        if !view.visible() {
            self.close();
            return Ok(true);
        }
        let focused = view.frame.window.is_key_window();
        if view.focused.replace(focused) != focused {
            unsafe { view.plugin.onFocus(focused.into()) };
        }
        view.host_resize()
    }

    pub fn close(&mut self) {
        self.view = None;
    }
}

struct View {
    plugin: ComPtr<IPlugView>,
    frame: ComWrapper<Frame>,
    focused: Cell<bool>,
    can_resize: bool,
    attached: bool,
}

impl View {
    fn attach(plugin: ComPtr<IPlugView>, title: &str) -> Result<Self, String> {
        let mut rect = rectangle((0, 0));
        check(unsafe { plugin.getSize(&mut rect) }, "view.getSize")?;
        let size = dimensions(rect).ok_or("Invalid VST3 editor size")?;
        let can_resize = unsafe { plugin.canResize() } == kResultOk;
        // AppKit initialization is idempotent and also lets the host fixture
        // exercise this path from a standalone binary.
        let window = unsafe {
            let _: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            NSWindow::init_with_content_rect(
                NSRect::new(
                    NSPoint::new(0., 0.),
                    NSSize::new(size.0.into(), size.1.into()),
                ),
                NSWindowStyleMask::Titled
                    | NSWindowStyleMask::Closable
                    | if can_resize {
                        NSWindowStyleMask::Resizable
                    } else {
                        NSWindowStyleMask::empty()
                    },
                NSBackingStoreType::Buffered,
                false,
            )
        };
        window.set_title(&NSString::from_str(title));
        let content = window
            .content_view()
            .ok_or("Missing VST3 editor content view")?;
        let frame = ComWrapper::new(Frame {
            window,
            plugin: plugin.as_ptr(),
            size: Cell::new(size),
            resizing: Cell::new(false),
            open: Cell::new(true),
        });
        let mut view = Self {
            plugin,
            frame,
            focused: Cell::new(false),
            can_resize,
            attached: false,
        };
        let frame = view.frame.as_com_ref::<IPlugFrame>().unwrap();
        check(
            unsafe { view.plugin.setFrame(frame.as_ptr()) },
            "view.setFrame",
        )?;
        check(
            unsafe {
                view.plugin
                    .attached(content.as_objc_ptr().cast(), c"NSView".as_ptr())
            },
            "view.attached",
        )?;
        view.attached = true;
        unsafe {
            let (): () = msg_send![view.frame.window.as_objc_ptr(), center];
        }
        Ok(view)
    }

    fn show(&self) {
        unsafe {
            let (): () = msg_send![self.frame.window.as_objc_ptr(),
                makeKeyAndOrderFront: ptr::null_mut::<AnyObject>()];
        }
    }

    fn visible(&self) -> bool {
        // A minimized window stays attached.
        let minimized: rune_objc::runtime::BOOL =
            unsafe { msg_send![self.frame.window.as_objc_ptr(), isMiniaturized] };
        self.frame.window.is_visible() || rune_objc::runtime::from_objc_bool(minimized)
    }

    fn host_resize(&self) -> Result<bool, String> {
        if !self.can_resize {
            return Ok(false);
        }
        let window = &self.frame.window;
        let size = window
            .content_view()
            .ok_or("Missing VST3 editor content view")?
            .frame()
            .size;
        let desired = (size.width.round() as i32, size.height.round() as i32);
        if desired == self.frame.size.get() {
            return Ok(false);
        }
        let mut constrained = rectangle(desired);
        let accepted = unsafe { self.plugin.checkSizeConstraint(&mut constrained) } == kResultOk;
        if accepted && dimensions(constrained).is_some() {
            check(self.frame.resize(&self.plugin, constrained), "view.onSize")?;
        } else {
            self.frame.set_window_size(self.frame.size.get());
        }
        Ok(true)
    }
}

impl Drop for View {
    fn drop(&mut self) {
        self.frame.open.set(false);
        unsafe {
            if self.attached {
                if self.focused.get() {
                    self.plugin.onFocus(0);
                }
                self.plugin.removed();
            }
            self.plugin.setFrame(ptr::null_mut());
            let (): () = msg_send![self.frame.window.as_objc_ptr(), close];
        }
    }
}

struct Frame {
    window: Retained<NSWindow>,
    plugin: *mut IPlugView,
    size: Cell<(i32, i32)>,
    resizing: Cell<bool>,
    open: Cell<bool>,
}

impl vst3::Class for Frame {
    type Interfaces = (IPlugFrame,);
}

impl IPlugFrameTrait for Frame {
    unsafe fn resizeView(&self, view: *mut IPlugView, rect: *mut ViewRect) -> tresult {
        if MainThreadMarker::new().is_none() {
            return kResultFalse;
        }
        if !self.open.get() || view != self.plugin || rect.is_null() {
            return kInvalidArgument;
        }
        let Some(view) = (unsafe { ComRef::from_raw(view) }) else {
            return kInvalidArgument;
        };
        self.resize(&view, unsafe { *rect })
    }
}

impl Frame {
    fn set_window_size(&self, (width, height): (i32, i32)) {
        self.window
            .set_content_size(NSSize::new(width.into(), height.into()));
    }

    fn resize(&self, view: &impl IPlugViewTrait, mut rect: ViewRect) -> tresult {
        let Some(size) = dimensions(rect) else {
            return kInvalidArgument;
        };
        if self.resizing.replace(true) {
            return kResultFalse;
        }
        let previous = self.size.replace(size);
        self.set_window_size(size);
        let result = unsafe { view.onSize(&mut rect) };
        if result != kResultOk {
            self.size.set(previous);
            self.set_window_size(previous);
        }
        self.resizing.set(false);
        result
    }
}

fn dimensions(rect: ViewRect) -> Option<(i32, i32)> {
    let width = rect.right.checked_sub(rect.left)?;
    let height = rect.bottom.checked_sub(rect.top)?;
    ((1..=16_384).contains(&width) && (1..=16_384).contains(&height)).then_some((width, height))
}

fn rectangle((width, height): (i32, i32)) -> ViewRect {
    ViewRect {
        left: 0,
        top: 0,
        right: width,
        bottom: height,
    }
}
