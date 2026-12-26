use super::*;
use diva_vst3::ParameterPoint;

pub(super) fn parameters(scan: &Scan) {
    let pulse = &scan.classes[0];
    let mut first = pulse.prepare(Id::new(), LIVE).unwrap();
    let mut second = pulse.prepare(Id::new(), LIVE).unwrap();
    let inventory = first.parameters().unwrap();
    assert_eq!(inventory[&7].name, "Gain");
    assert_eq!(inventory[&7].units, "%");
    assert_eq!(inventory[&701].steps, 4);
    assert_eq!(inventory[&7].value, 0.5);
    assert_eq!(inventory[&7].default, 0.5);
    assert!(inventory[&7].automatable);

    first.set_controller_parameter(7, 0.25).unwrap();
    assert_eq!(
        first.parameter_text(7, 0.25).unwrap().as_deref(),
        Some("25")
    );
    assert_eq!(first.parameters().unwrap()[&7].value, 0.25);
    assert_eq!(second.parameters().unwrap()[&7].value, 0.5);
    assert!(!first.take_controller_edits().unwrap().has_changes());

    let points = [
        ParameterPoint {
            id: 7,
            offset: 0,
            value: 0.25,
        },
        ParameterPoint {
            id: 7,
            offset: 2,
            value: 0.75,
        },
    ];
    first
        .process_with_parameters(TIME, 4, None, &[note(0, 60, 127)], &points)
        .unwrap();
    assert_eq!(first.output(0).unwrap()[0], [0.25; 2]);
    assert_eq!(first.output(0).unwrap()[2], [0.75; 2]);
    second.process(TIME, 4, None, &[note(0, 60, 127)]).unwrap();
    assert_eq!(second.output(0).unwrap(), &[[0.5; 2]; 4]);
    assert_eq!(
        first.process_with_parameters(TIME, 4, None, &[], &[points[1], points[0]]),
        Err(Fault::Parameter)
    );
    let absent = ParameterPoint {
        id: 4011,
        ..points[0]
    };
    first
        .process_with_parameters(TIME, 4, None, &[], &[absent])
        .unwrap();
    assert_eq!(first.output(0).unwrap(), &[[0.75; 2]; 4]);

    let requirement = first.requirement().unwrap();
    let mut restored = pulse.restore(first.node(), LIVE, &requirement).unwrap();
    restored
        .process(TIME, 4, None, &[note(0, 60, 127)])
        .unwrap();
    assert_eq!(restored.output(0).unwrap(), &[[0.75; 2]; 4]);
}

pub(super) fn editors(scan: &Scan) {
    use diva_vst3::Editor;
    let pulse = &scan.classes[0];
    let library =
        unsafe { libloading::Library::new(pulse.module.join("Contents/MacOS/Test")) }.unwrap();
    let edit =
        unsafe { library.get::<extern "system" fn(usize, u8, u8) -> i32>(b"DivaFixtureEditView") }
            .unwrap();

    let mut first = Editor::new(pulse.prepare(Id::new(), LIVE).unwrap()).unwrap();
    let mut second = Editor::new(pulse.prepare(Id::new(), LIVE).unwrap()).unwrap();
    assert!(first.show("First fixture").unwrap());
    assert!(second.show("Second fixture").unwrap());
    assert_eq!(first.size(), Some((420, 180)));
    assert_eq!(second.size(), Some((420, 180)));
    let native_second = appkit_window("Second fixture");
    native_second.set_content_size(rune_objc::runtime::NSSize::new(180., 80.));
    assert!(second.poll().unwrap());
    assert_eq!(
        second.size(),
        Some((200, 100)),
        "host resize uses plugin constraints"
    );
    // Command-W dispatches this standard NSWindow action. Only the editor
    // receiving it can close. The remaining editor still sends native edits.
    unsafe {
        let (): () = rune_objc::msg_send![native_second.as_objc_ptr(),
            performClose: std::ptr::null_mut::<rune_objc::runtime::AnyObject>()];
    }
    assert!(second.poll().unwrap());
    assert!(first.visible() && !second.visible());
    assert_eq!(edit(1, 21, 0), 1);
    assert!(second.show("Second fixture").unwrap());

    let before = first.instance_mut().requirement().unwrap();
    assert_eq!(edit(0, 27, 1), 0);
    let events = first.instance().take_controller_edits().unwrap();
    assert_eq!(events.values[&7], 0.27);
    assert!(events.gestures.is_empty() && events.refresh_parameters && events.refresh_values);
    assert_eq!(first.instance().parameters().unwrap()[&7].value, 0.27);
    assert_eq!(first.instance().parameters().unwrap()[&701].name, "Mode");
    assert_eq!(second.instance().parameters().unwrap()[&7].value, 0.5);
    assert!(
        !second
            .instance()
            .take_controller_edits()
            .unwrap()
            .has_changes()
    );
    let reordered = first.instance_mut().requirement().unwrap();
    assert!(diva_vst3::same_processing_state(
        &[before],
        std::slice::from_ref(&reordered)
    ));
    assert_eq!(edit(0, 31, 2), 0);
    assert!(!first.instance().parameters().unwrap().contains_key(&7));
    assert!(first.instance().parameters().unwrap().contains_key(&701));
    let after = first.instance_mut().requirement().unwrap();
    assert_ne!(reordered.state, after.state);
    assert!(!diva_vst3::same_processing_state(
        &[reordered],
        std::slice::from_ref(&after)
    ));
    let restored = pulse
        .restore(first.instance().node(), LIVE, &after)
        .unwrap();
    assert!(!restored.parameters().unwrap().contains_key(&7));
    assert!(restored.parameters().unwrap().contains_key(&701));

    for _ in 0..3 {
        first.close();
        assert!(!first.visible());
        assert_eq!(edit(1, 21, 0), 1, "only the second view is still attached");
        assert!(first.show("First fixture").unwrap());
        assert_eq!(first.size(), Some((420, 180)));
    }
    drop(first);
    drop(second);
    assert_eq!(
        edit(0, 11, 0),
        1,
        "dropping both editors detaches both views"
    );

    let hybrid = &scan.classes[3];
    let mut fallback = Editor::new(hybrid.prepare(Id::new(), LIVE).unwrap()).unwrap();
    assert!(!fallback.show("Fallback fixture").unwrap());
    assert_eq!(fallback.instance().parameters().unwrap()[&7].name, "Gain");
    fallback
        .instance()
        .set_controller_parameter(7, 0.4)
        .unwrap();
    assert_eq!(fallback.instance().parameters().unwrap()[&7].value, 0.4);
}

/// Locate a window owned by this standalone fixture process.
fn appkit_window(title: &str) -> rune_objc::retained::Retained<rune_objc::app_kit::NSWindow> {
    use rune_objc::{
        app_kit::{NSApplication, NSWindow},
        retained::Retained,
        runtime::AnyObject,
    };
    let app = unsafe { NSApplication::shared_application() };
    let windows: *mut AnyObject = unsafe { rune_objc::msg_send![app.as_objc_ptr(), windows] };
    let count: usize = unsafe { rune_objc::msg_send![windows, count] };
    for index in 0..count {
        let raw: *mut NSWindow = unsafe { rune_objc::msg_send![windows, objectAtIndex: index] };
        let window = unsafe { Retained::retain_raw(raw) }.unwrap();
        if window.title().to_string() == title {
            return window;
        }
    }
    panic!("AppKit fixture window is missing: {title}");
}
