//! VST3 host services for controller communication on the main thread.
use IAttributeList_::AttrID;
use std::collections::BTreeMap;
use std::ffi::{CStr, CString, c_void};
use std::ptr;
use std::sync::Mutex;
use vst3::{ComPtr, ComWrapper, Steinberg::Vst::*, Steinberg::*};

pub(super) struct Host;

impl vst3::Class for Host {
    type Interfaces = (IHostApplication,);
}

impl IHostApplicationTrait for Host {
    unsafe fn getName(&self, name: *mut String128) -> tresult {
        if name.is_null() {
            return kInvalidArgument;
        }
        let mut value = [0; 128];
        for (out, ch) in value.iter_mut().zip("Diva".encode_utf16()) {
            *out = ch;
        }
        unsafe {
            name.write(value);
        }
        kResultOk
    }

    unsafe fn createInstance(
        &self,
        cid: *mut TUID,
        iid: *mut TUID,
        out: *mut *mut c_void,
    ) -> tresult {
        if out.is_null() {
            return kInvalidArgument;
        }
        unsafe {
            out.write(ptr::null_mut());
        }
        if cid.is_null() || iid.is_null() {
            return kInvalidArgument;
        }
        let (class, interface) = unsafe { (*cid, *iid) };
        if class != interface {
            return kNoInterface;
        }
        let object = if class == IMessage_iid {
            ComWrapper::new(Message {
                id: Mutex::default(),
                attributes: Attributes::create(),
            })
            .to_com_ptr::<IMessage>()
            .unwrap()
            .into_raw()
            .cast()
        } else if class == IAttributeList_iid {
            Attributes::create().into_raw().cast()
        } else {
            return kNoInterface;
        };
        // The plugin owns the reference returned by createInstance.
        unsafe {
            out.write(object);
        }
        kResultOk
    }
}

struct Message {
    id: Mutex<Option<CString>>,
    attributes: ComPtr<IAttributeList>,
}

impl vst3::Class for Message {
    type Interfaces = (IMessage,);
}

impl IMessageTrait for Message {
    unsafe fn getMessageID(&self) -> FIDString {
        self.id
            .lock()
            .unwrap()
            .as_ref()
            .map_or(ptr::null(), |id| id.as_ptr())
    }
    unsafe fn setMessageID(&self, id: FIDString) {
        let copy = (!id.is_null()).then(|| unsafe { CStr::from_ptr(id) }.to_owned());
        *self.id.lock().unwrap() = copy;
    }
    unsafe fn getAttributes(&self) -> *mut IAttributeList {
        // Borrowed from the message for its lifetime.
        self.attributes.as_ptr()
    }
}

// These are control-thread messages. The processor's audio buffers, event
// list and transport never enter this map. Values belong to the message,
// independent of the lifetime of a sender's temporary buffers.
enum Value {
    Integer(i64),
    Float(f64),
    String(Vec<TChar>),
    Binary(Vec<u8>),
}

#[derive(Default)]
struct Attributes(Mutex<BTreeMap<CString, Value>>);

impl vst3::Class for Attributes {
    type Interfaces = (IAttributeList,);
}

impl Attributes {
    fn create() -> ComPtr<IAttributeList> {
        ComWrapper::new(Self::default())
            .to_com_ptr::<IAttributeList>()
            .unwrap()
    }

    // VST3 supplies NUL-terminated keys. Never retain their addresses.
    unsafe fn set(&self, id: AttrID, value: Value) -> tresult {
        if id.is_null() {
            return kInvalidArgument;
        }
        let key = unsafe { CStr::from_ptr(id) }.to_owned();
        self.0.lock().unwrap().insert(key, value);
        kResultOk
    }

    unsafe fn get(&self, id: AttrID, copy: impl FnOnce(&Value) -> bool) -> tresult {
        if id.is_null() {
            return kInvalidArgument;
        }
        let key = unsafe { CStr::from_ptr(id) };
        if self.0.lock().unwrap().get(key).is_some_and(copy) {
            kResultOk
        } else {
            kResultFalse
        }
    }
}

impl IAttributeListTrait for Attributes {
    unsafe fn setInt(&self, id: AttrID, value: i64) -> tresult {
        unsafe { self.set(id, Value::Integer(value)) }
    }
    unsafe fn getInt(&self, id: AttrID, out: *mut i64) -> tresult {
        if out.is_null() {
            return kInvalidArgument;
        }
        unsafe {
            self.get(id, |value| {
                let Value::Integer(value) = value else {
                    return false;
                };
                out.write(*value);
                true
            })
        }
    }
    unsafe fn setFloat(&self, id: AttrID, value: f64) -> tresult {
        unsafe { self.set(id, Value::Float(value)) }
    }
    unsafe fn getFloat(&self, id: AttrID, out: *mut f64) -> tresult {
        if out.is_null() {
            return kInvalidArgument;
        }
        unsafe {
            self.get(id, |value| {
                let Value::Float(value) = value else {
                    return false;
                };
                out.write(*value);
                true
            })
        }
    }
    unsafe fn setString(&self, id: AttrID, input: *const TChar) -> tresult {
        if input.is_null() || id.is_null() {
            return kInvalidArgument;
        }
        // The SDK requires a terminated UTF-16 string. Preserve its terminator.
        let mut len = 0;
        unsafe {
            while *input.add(len) != 0 {
                len += 1;
            }
            self.set(
                id,
                Value::String(std::slice::from_raw_parts(input, len + 1).to_owned()),
            )
        }
    }
    unsafe fn getString(&self, id: AttrID, out: *mut TChar, size: u32) -> tresult {
        if out.is_null() {
            return kInvalidArgument;
        }
        unsafe {
            self.get(id, |value| {
                let Value::String(text) = value else {
                    return false;
                };
                let units = (size as usize / size_of::<TChar>()).min(text.len());
                ptr::copy_nonoverlapping(text.as_ptr(), out, units);
                true
            })
        }
    }
    unsafe fn setBinary(&self, id: AttrID, input: *const c_void, size: u32) -> tresult {
        if id.is_null() || (input.is_null() && size != 0) {
            return kInvalidArgument;
        }
        let bytes = if size == 0 {
            Vec::new()
        } else {
            unsafe { std::slice::from_raw_parts(input.cast(), size as usize) }.to_owned()
        };
        unsafe { self.set(id, Value::Binary(bytes)) }
    }
    unsafe fn getBinary(&self, id: AttrID, out: *mut *const c_void, size: *mut u32) -> tresult {
        if out.is_null() || size.is_null() {
            return kInvalidArgument;
        }
        unsafe {
            out.write(ptr::null());
            size.write(0);
            self.get(id, |value| {
                let Value::Binary(bytes) = value else {
                    return false;
                };
                // Borrowed until this key is replaced or the list is released.
                out.write(bytes.as_ptr().cast());
                size.write(bytes.len() as u32);
                true
            })
        }
    }
}

#[cfg(test)]
mod tests;
