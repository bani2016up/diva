use super::*;
use std::ffi::CStr;
use vst3::{ComPtr, ComRef, ComWrapper};

#[test]
fn messages_own_ids_and_attributes_and_unknown_interfaces_fail() {
    let host = ComWrapper::new(Host)
        .to_com_ptr::<IHostApplication>()
        .unwrap();
    let mut ptr = ptr::null_mut();
    let (mut class, mut interface) = (IMessage_iid, IMessage_iid);
    unsafe {
        assert_eq!(
            host.createInstance(&mut class, &mut interface, &mut ptr),
            kResultOk
        );
        let message = ComPtr::<IMessage>::from_raw(ptr.cast()).unwrap();
        let mut source = *b"voices\0";
        message.setMessageID(source.as_ptr().cast());
        source.fill(0);
        assert_eq!(CStr::from_ptr(message.getMessageID()), c"voices");
        let attrs = ComRef::from_raw(message.getAttributes()).unwrap();
        assert_eq!(attrs.getInt(c"unassigned".as_ptr(), &mut 1), kResultFalse);
        assert_eq!(attrs.setInt(c"id".as_ptr(), i64::MAX), kResultOk);
        let mut value = 0;
        assert_eq!(attrs.getInt(c"id".as_ptr(), &mut value), kResultOk);
        assert_eq!(value, i64::MAX);
        assert_eq!(attrs.setFloat(c"id".as_ptr(), 0.125), kResultOk);
        assert_eq!(attrs.getInt(c"id".as_ptr(), &mut value), kResultFalse);
        let mut f = 0.;
        assert_eq!(attrs.getFloat(c"id".as_ptr(), &mut f), kResultOk);
        assert_eq!(f, 0.125);
        let mut input = [0x266b, 0x266a, 0u16];
        assert_eq!(attrs.setString(c"name".as_ptr(), input.as_ptr()), kResultOk);
        input.fill(0);
        let mut output = [7u16; 4];
        assert_eq!(
            attrs.getString(c"name".as_ptr(), output.as_mut_ptr(), 6),
            kResultOk
        );
        assert_eq!(output, [0x266b, 0x266a, 0, 7]);
        let mut binary = [0xffu8, 0, 7];
        assert_eq!(
            attrs.setBinary(c"data".as_ptr(), binary.as_ptr().cast(), 3),
            kResultOk
        );
        binary.fill(0);
        let mut data = ptr::null();
        let mut size = 0;
        assert_eq!(
            attrs.getBinary(c"data".as_ptr(), &mut data, &mut size),
            kResultOk
        );
        assert_eq!(size, 3);
        assert_eq!(
            std::slice::from_raw_parts(data.cast::<u8>(), 3),
            &[255, 0, 7]
        );
        interface = IAttributeList_iid;
        assert_eq!(
            host.createInstance(&mut class, &mut interface, &mut ptr),
            kNoInterface
        );
        assert!(ptr.is_null());
        class = IAttributeList_iid;
        assert_eq!(
            host.createInstance(&mut class, &mut interface, &mut ptr),
            kResultOk
        );
        let list = ComPtr::<IAttributeList>::from_raw(ptr.cast()).unwrap();
        assert_eq!(list.getInt(c"id".as_ptr(), &mut value), kResultFalse);
        assert_eq!(list.setInt(ptr::null(), 1), kInvalidArgument);
        assert_eq!(
            list.getBinary(c"data".as_ptr(), &mut data, &mut size),
            kResultFalse
        );
        assert_eq!(size, 0);
    }
}
