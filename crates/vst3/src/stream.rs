//! Bounded, seekable IBStream for opaque state. Called only during control work.
use crate::module::check;
use std::cell::RefCell;
use std::ffi::c_void;
use std::io::{Cursor, Write};
use vst3::{Class, ComWrapper, Steinberg::*};

pub(super) const LIMIT: usize = 16 * 1024 * 1024;

#[derive(Default)]
struct Stream {
    cursor: RefCell<Cursor<Vec<u8>>>,
    overflow: std::cell::Cell<bool>,
}

impl Class for Stream {
    type Interfaces = (IBStream,);
}

pub(super) fn capture(
    operation: &str,
    get: impl FnOnce(*mut IBStream) -> tresult,
) -> Result<Option<Vec<u8>>, String> {
    let stream = ComWrapper::new(Stream::default());
    let code = get(stream.as_com_ref::<IBStream>().unwrap().as_ptr());
    if stream.overflow.get() {
        return Err(format!("VST3 {operation} exceeded 16 MiB"));
    }
    if code == kNotImplemented {
        return Ok(None);
    }
    check(code, operation)?;
    let bytes = std::mem::take(stream.cursor.borrow_mut().get_mut());
    Ok(Some(bytes))
}

pub(super) fn restore(
    operation: &str,
    bytes: Vec<u8>,
    set: impl FnOnce(*mut IBStream) -> tresult,
) -> Result<(), String> {
    let stream = ComWrapper::new(Stream {
        cursor: RefCell::new(Cursor::new(bytes)),
        overflow: false.into(),
    });
    let code = set(stream.as_com_ref::<IBStream>().unwrap().as_ptr());
    if stream.overflow.get() {
        return Err(format!("VST3 {operation} exceeded 16 MiB"));
    }
    check(code, operation)
}

// The caller supplies readable/writable buffers for the declared length.
// Byte counts and the result of seek are optional in the SDK.
impl IBStreamTrait for Stream {
    unsafe fn read(&self, out: *mut c_void, len: i32, count: *mut i32) -> tresult {
        if !count.is_null() {
            unsafe {
                count.write(0);
            }
        }
        if len == 0 {
            return kResultOk;
        }
        if out.is_null() || len < 0 {
            return kInvalidArgument;
        }
        let mut cursor = self.cursor.borrow_mut();
        let start = cursor.position() as usize;
        let bytes = cursor.get_ref().get(start..).unwrap_or_default();
        let read = bytes.len().min(len as usize);
        unsafe {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), out.cast(), read);
        }
        cursor.set_position((start + read) as u64);
        if !count.is_null() {
            unsafe {
                count.write(read as i32);
            }
        }
        kResultOk
    }

    unsafe fn write(&self, src: *mut c_void, len: i32, count: *mut i32) -> tresult {
        if !count.is_null() {
            unsafe {
                count.write(0);
            }
        }
        if len == 0 {
            return kResultOk;
        }
        if src.is_null() || len < 0 {
            return kInvalidArgument;
        }
        let mut cursor = self.cursor.borrow_mut();
        if cursor.position() + len as u64 > LIMIT as u64 {
            self.overflow.set(true);
            return kOutOfMemory;
        }
        let bytes = unsafe { std::slice::from_raw_parts(src.cast(), len as usize) };
        if cursor.write_all(bytes).is_err() {
            return kResultFalse;
        }
        if !count.is_null() {
            unsafe {
                count.write(len);
            }
        }
        kResultOk
    }

    unsafe fn seek(&self, pos: i64, mode: i32, result: *mut i64) -> tresult {
        let mut cursor = self.cursor.borrow_mut();
        let base = match mode {
            0 => 0,
            1 => cursor.position() as i64,
            2 => cursor.get_ref().len() as i64,
            _ => return kInvalidArgument,
        };
        let next = base.saturating_add(pos);
        if next > LIMIT as i64 {
            self.overflow.set(true);
            return kOutOfMemory;
        }
        if next < 0 {
            return kInvalidArgument;
        }
        cursor.set_position(next as u64);
        if !result.is_null() {
            unsafe {
                result.write(next);
            }
        }
        kResultOk
    }

    unsafe fn tell(&self, result: *mut i64) -> tresult {
        if result.is_null() {
            return kInvalidArgument;
        }
        unsafe {
            result.write(self.cursor.borrow().position() as i64);
        }
        kResultOk
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr::null_mut;

    #[test]
    fn never_save_partial_state_after_a_plugin_ignores_the_stream_limit() {
        let captured = capture("getState", |stream| {
            let stream = unsafe { vst3::ComRef::from_raw(stream) }.unwrap();
            let mut header = [1u8];
            unsafe {
                assert_eq!(
                    stream.write(header.as_mut_ptr().cast(), 1, null_mut()),
                    kResultOk
                );
                assert_ne!(stream.seek(LIMIT as i64 + 1, 0, null_mut()), kResultOk);
            }
            kResultOk
        });
        assert!(
            captured.is_err(),
            "Refuse a truncated chunk even if the plugin reports success"
        );
    }

    #[test]
    fn bounded_state_stream_supports_seek_overwrite_and_short_reads() {
        let stream = ComWrapper::new(Stream::default());
        let io = stream.as_com_ref::<IBStream>().unwrap();
        let mut data = [1u8, 0, 0xff, 7];
        let mut offset = 0;
        let mut count = 0;
        unsafe {
            assert_eq!(io.write(data.as_mut_ptr().cast(), 4, null_mut()), kResultOk);
            assert_eq!(io.seek(-1, 2, &mut offset), kResultOk);
            assert_eq!(offset, 3);
            assert_eq!(io.write(data.as_mut_ptr().cast(), 1, &mut count), kResultOk);
            assert_eq!(count, 1);
            assert_eq!(io.seek(-4, 1, null_mut()), kResultOk);
            assert_eq!(io.tell(&mut offset), kResultOk);
            assert_eq!(offset, 0);
            let mut out = [0u8; 8];
            assert_eq!(io.read(out.as_mut_ptr().cast(), 8, &mut count), kResultOk);
            assert_eq!(count, 4);
            assert_eq!(out, [1, 0, 0xff, 1, 0, 0, 0, 0]);
            assert_ne!(io.seek(-1, 0, null_mut()), kResultOk);
            assert_ne!(io.seek(i64::MAX, 1, null_mut()), kResultOk);
            assert_ne!(io.seek(0, 99, null_mut()), kResultOk);
            assert_ne!(io.read(null_mut(), 1, null_mut()), kResultOk);
            assert_ne!(
                io.write(data.as_mut_ptr().cast(), -1, null_mut()),
                kResultOk
            );
            assert_eq!(io.seek(LIMIT as i64, 0, null_mut()), kResultOk);
            assert_ne!(io.write(data.as_mut_ptr().cast(), 1, null_mut()), kResultOk);
        }
    }
}
