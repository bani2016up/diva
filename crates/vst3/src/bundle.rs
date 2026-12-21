//! Keep the CFBundle alive until every interface, including the factory, is released.
use core_foundation_sys::{
    base::CFRelease, bundle::*, error::CFErrorCopyDescription, string::*,
    url::CFURLCreateFromFileSystemRepresentation,
};
use std::ffi::{CStr, c_void};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::ptr;
use vst3::{ComPtr, Steinberg::IPluginFactory};

type Entry = unsafe extern "system" fn(CFBundleRef) -> bool;
type Exit = unsafe extern "system" fn() -> bool;
type Factory = unsafe extern "system" fn() -> *mut IPluginFactory;

pub(super) struct Bundle {
    handle: CFBundleRef,
    exit: Option<Exit>,
}

impl Bundle {
    pub fn load(path: &Path) -> Result<(Self, ComPtr<IPluginFactory>), String> {
        let path = path.as_os_str().as_bytes();
        // CF's Create/Copy operations return owned references. Retain the
        // bundle through bundleExit and release every temporary on all paths.
        unsafe {
            let url = CFURLCreateFromFileSystemRepresentation(
                ptr::null(),
                path.as_ptr(),
                path.len() as isize,
                1,
            );
            if url.is_null() {
                return Err("Invalid VST3 bundle URL".into());
            }
            let handle = CFBundleCreate(ptr::null(), url);
            CFRelease(url.cast());
            if handle.is_null() {
                return Err("Invalid VST3 bundle".into());
            }
            let mut bundle = Self { handle, exit: None };
            let mut error = ptr::null_mut();
            if CFBundleLoadExecutableAndReturnError(handle, &mut error) == 0 {
                let mut reason = format!("Cannot load VST3 bundle for {}", std::env::consts::ARCH);
                if !error.is_null() {
                    let description = CFErrorCopyDescription(error);
                    CFRelease(error.cast());
                    if !description.is_null() {
                        let mut bytes = [0; 2048];
                        if CFStringGetCString(
                            description,
                            bytes.as_mut_ptr(),
                            bytes.len() as isize,
                            kCFStringEncodingUTF8,
                        ) != 0
                        {
                            reason.push_str(&format!(
                                " ({})",
                                CStr::from_ptr(bytes.as_ptr()).to_string_lossy()
                            ));
                        }
                        CFRelease(description.cast());
                    }
                }
                return Err(reason);
            }
            // The three signatures are fixed by the macOS VST3 module ABI.
            let enter = std::mem::transmute::<*const c_void, Entry>(bundle.symbol(c"bundleEntry")?);
            let exit = std::mem::transmute::<*const c_void, Exit>(bundle.symbol(c"bundleExit")?);
            let get =
                std::mem::transmute::<*const c_void, Factory>(bundle.symbol(c"GetPluginFactory")?);
            if !enter(handle) {
                return Err("VST3 bundleEntry failed".into());
            }
            bundle.exit = Some(exit);
            let factory = ComPtr::from_raw(get()).ok_or("GetPluginFactory returned null")?;
            Ok((bundle, factory))
        }
    }

    fn symbol(&self, name: &CStr) -> Result<*const c_void, String> {
        unsafe {
            let key = CFStringCreateWithCString(ptr::null(), name.as_ptr(), kCFStringEncodingUTF8);
            if key.is_null() {
                return Err("Cannot allocate a VST3 symbol name".into());
            }
            let symbol = CFBundleGetFunctionPointerForName(self.handle, key);
            CFRelease(key.cast());
            if symbol.is_null() {
                return Err(format!(
                    "Missing VST3 bundle symbol {}",
                    name.to_string_lossy()
                ));
            }
            Ok(symbol)
        }
    }
}

impl Drop for Bundle {
    fn drop(&mut self) {
        unsafe {
            if let Some(exit) = self.exit {
                exit();
            }
            CFRelease(self.handle.cast());
        }
    }
}
