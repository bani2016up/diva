//! Small, deterministic local PCM fixtures. No network, external sound bank or output device.
use std::fs;
use std::path::Path;

pub fn wave(path: &Path, channels: u16, hz: f32, gain: f32) {
    let count = 48_000_u32;
    let size = count * u32::from(channels) * 2;
    let mut bytes = b"RIFF".to_vec();
    bytes.extend((36 + size).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16_u32.to_le_bytes());
    bytes.extend(1_u16.to_le_bytes());
    bytes.extend(channels.to_le_bytes());
    bytes.extend(count.to_le_bytes());
    bytes.extend(size.to_le_bytes());
    bytes.extend((channels * 2).to_le_bytes());
    bytes.extend(16_u16.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend(size.to_le_bytes());
    for i in 0..count {
        let signal = (std::f32::consts::TAU * hz * i as f32 / count as f32).cos();
        for channel in 0..channels {
            let gain = gain / f32::from(channel + 1);
            bytes.extend(((signal * gain * 32_767.0) as i16).to_le_bytes());
        }
    }
    fs::write(path, bytes).unwrap();
}

use diva_domain::*;

/// docs/delivery.md D4/D7. The Instrument can be assigned a real patch or a test voice.
pub fn reference() -> (Project, Id, Id) {
    let mut p = Project::new("Delivery phrase");
    p.bpm = 120.;
    p.length = Time::bars(2);
    p.loop_range.end = p.length;
    let osc = Node::new(NodeKind::Oscillator, "Phrases", 0., 0.);
    let instrument = Node::new(NodeKind::Instrument, "Instrument", 300., 0.);
    let mut pattern = Pattern::new("Piano", Time::ONE);
    pattern
        .notes
        .push(Note::new(60, Time::ZERO, Time::new(1, 4), 100));
    pattern
        .notes
        .push(Note::new(64, Time::new(1, 2), Time::new(1, 2), 80));
    let ids = (osc.id, instrument.id);
    for start in [Time::ZERO, Time::ONE] {
        p.placements.push(Placement::new(osc.id, &pattern, start));
    }
    p.patterns.push(pattern);
    p.connections
        .push(Connection::new(&osc, Port::Out, &instrument, 0));
    p.connections
        .push(Connection::new(&instrument, Port::Out, p.master(), 0));
    p.nodes.extend([osc, instrument]);
    (p, ids.0, ids.1)
}

pub fn node_mut(p: &mut Project, id: Id) -> &mut Node {
    p.nodes.iter_mut().find(|node| node.id == id).unwrap()
}

pub fn automation(p: &mut Project, target: Target, values: &[(Time, f64)]) {
    let mut curve = Curve::new(target, p.base(target).unwrap());
    curve.points = values
        .iter()
        .map(|&(time, value)| Point::new(time, value))
        .collect();
    p.curves.push(curve);
}

pub fn collected(p: &mut Project, inst: Id, root: &Path) -> PathBuf {
    let patch = Patch {
        id: Id::new(),
        bank: "Local tone".into(),
        version: "1".into(),
        definition: Id::new(),
    };
    let name = format!("Assets/{}/patch.sfz", patch.id);
    let path = root.join(&name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    wave(&path.with_file_name("tone.wav"), 2, 440., 0.6);
    let text = "<region> pitch_keycenter=60 loop_mode=loop_continuous loop_start=0 loop_end=47999 sample=tone.wav";
    fs::write(&path, text).unwrap();
    p.assets.push(Asset {
        id: patch.definition,
        kind: AssetKind::Definition,
        path: name,
        bytes: text.len() as u64,
        checksum: "0".repeat(64),
        patches: vec![patch.id],
    });
    let node = node_mut(p, inst);
    node.patch = Some(patch);
    node.sync.remove(&Param::Attack);
    node.controls.insert(Param::Attack, 0.);
    path
}
use std::path::PathBuf;
