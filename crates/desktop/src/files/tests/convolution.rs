use super::*;
use crate::tests::{add_at, click, enter};
use diva_domain::{Effect, NodeKind, Param};
use std::fs;

#[test]
fn convolution_library_load_trim_replace_fail_and_undo_use_the_native_editor() {
    let source = tempfile::tempdir().unwrap();
    let good = source.path().join("Capture.wav");
    let bad = source.path().join("Broken.wav");
    let mut wav = b"RIFF".to_vec();
    let bytes = 48_000u32 * 2;
    wav.extend((36 + bytes).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    wav.extend(48_000u32.to_le_bytes());
    wav.extend(96_000u32.to_le_bytes());
    wav.extend(b"\x02\0\x10\0data");
    wav.extend(bytes.to_le_bytes());
    let mut random = 0xa23d_52f1_u32;
    for frame in 0..48_000 {
        random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let sample = (random >> 16) as f32 - 32768.;
        let envelope = 0.65 * (-frame as f32 / 4800.).exp();
        wav.extend(((sample * envelope) as i16).to_le_bytes());
    }
    fs::write(&good, wav).unwrap();
    fs::write(&bad, b"incomplete WAV").unwrap();

    let mut rt = run_workspace();
    let id = add_at(&mut rt, "convolution-reverb", 380., 310.);
    click(&mut rt, &format!("fit-node-{id}"));
    let node = rt.state.project().node(id).unwrap();
    assert_eq!(node.kind, NodeKind::Effect(Effect::ConvolutionReverb));
    assert!(Effect::ConvolutionReverb.selector().is_none());
    assert!(node.sync.contains_key(&Param::ConvolutionPreDelay));

    click(&mut rt, &format!("import-impulse-{id}"));
    rt.resolve_file_dialog(Some(good)).unwrap();
    drain(&mut rt);
    assert!(rt.state.files.ready(), "{:?}", rt.state.notice);
    assert!(rt.find(&format!("impulse-response-{id}")).is_some());
    let original = rt.state.session.snapshot();
    let response = original.node(id).unwrap().impulse_response.unwrap();

    click(&mut rt, &format!("impulse-End-{id}"));
    enter(&mut rt, "0.25");
    let trimmed = rt.state.session.snapshot();
    assert_eq!(
        trimmed.node(id).unwrap().impulse_response.unwrap().end,
        Some(12_000)
    );
    click(&mut rt, &format!("impulse-Decay-{id}"));
    enter(&mut rt, "12");
    let shaped = rt.state.session.snapshot();
    assert_eq!(
        shaped.node(id).unwrap().impulse_response.unwrap().decay_db,
        12.
    );

    if std::env::var_os("DIVA_CONVOLUTION_SCREENSHOT").is_some() {
        let pixels = rt.capture_subtree_pixels(&format!("node-{id}")).unwrap();
        let image = pixels.with_rgba(rune::encode_png_rgba8).unwrap().unwrap();
        let target = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
        fs::create_dir_all(&target).unwrap();
        fs::write(target.join("convolution-reverb.png"), image).unwrap();
    }

    click(&mut rt, &format!("import-impulse-{id}"));
    rt.resolve_file_dialog(Some(bad)).unwrap();
    drain(&mut rt);
    assert_eq!(rt.state.session.snapshot(), shaped);
    assert!(rt.state.notice.as_ref().unwrap().contains("Import failed"));
    assert!(rt.state.files.ready());
    assert!(
        rt.state
            .files
            .dependencies
            .recordings
            .contains_key(&response.recording)
    );

    click(&mut rt, "undo");
    assert_eq!(rt.state.session.snapshot(), trimmed);
    click(&mut rt, "undo");
    assert_eq!(rt.state.session.snapshot(), original);
    assert!(rt.find(&format!("impulse-response-{id}")).is_some());
}
