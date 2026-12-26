use super::*;

#[test]
fn grooves_export_the_previewed_drum_attacks_across_shared_placements_and_reopen() {
    for (groove, offset, velocity) in [
        (Groove::Straight, 12_000, 90),
        (Groove::Swing, 16_000, 80),
        (Groove::PushPull, 13_000, 84),
    ] {
        let Phrase {
            mut files,
            mut project,
            instrument,
        } = phrase();
        let kit = project
            .nodes
            .iter_mut()
            .find(|n| n.id == instrument)
            .unwrap();
        kit.sync.remove(&Param::Release);
        kit.controls.insert(Param::Release, 0.);
        project.length = Time::bars(2);
        project.placements[1].start = Time::ONE;
        let oscillator = project.placements[0].oscillator;
        let pattern = &mut project.patterns[0];
        pattern.notes = [0, 1, 3]
            .map(|i| Note::new(60, Time::new(i, 8), Time::new(1, 64), 90))
            .to_vec();
        let notes = groove.notes(&pattern.notes, project.meter, 100).unwrap();
        let change = Command::EditNotes(pattern.id, notes);
        let mut session = Session::new(project.clone()).unwrap();
        let take = session.prepare(change).unwrap();
        let preview = diva_engine::midi_preview(take.project()).unwrap();
        let expected = [
            0,
            offset,
            offset + 24_000,
            96_000,
            96_000 + offset,
            120_000 + offset,
        ];
        assert_eq!(preview[&oscillator].len(), expected.len());
        for (gate, start) in preview[&oscillator].iter().zip(expected) {
            assert_eq!((gate.start * 96_000.).round() as usize, start);
            assert_eq!(
                gate.velocity,
                if start % 96_000 == 0 { 90 } else { velocity }
            );
        }
        let dir = tempdir().unwrap();
        let wav = |files: &ProjectFiles, p: &Project, name: &str| {
            let path = dir.path().join(name);
            let options = ExportOptions {
                format: WaveFormat::Float32,
                ..two_bars(p)
            };
            files
                .export(p, &path, &options, ExportConsent::default(), |_| true)
                .unwrap();
            payload(&fs::read(path).unwrap()).to_vec()
        };
        let audible = wav(&files, take.project(), "preview.wav");
        if session.commit(take).unwrap() {
            assert_ne!(groove, Groove::Straight);
            assert!(session.undo());
            assert_eq!(session.project(), &project);
            assert!(!session.can_undo());
            assert!(session.redo());
        } else {
            assert_eq!(groove, Groove::Straight);
            assert!(!session.can_undo());
        }
        files
            .save_as(session.project(), dir.path(), "Drums")
            .unwrap();
        let (files, reopened) = ProjectFiles::open(files.root().unwrap()).unwrap();
        assert_eq!(session.project(), &reopened);
        let actual = wav(&files, &reopened, "reopened.wav");
        assert!(actual == audible);
        let (frames, trailing) = actual.as_chunks::<8>();
        assert!(trailing.is_empty());
        let attacks: Vec<_> = frames
            .iter()
            .enumerate()
            .filter_map(|(i, frame)| {
                let left = f32::from_le_bytes(frame[..4].try_into().unwrap());
                (left.abs() > 0.00001).then_some(i)
            })
            .collect();
        let onsets: Vec<_> = attacks
            .chunk_by(|a, b| b - a < 1000)
            .map(|burst| burst[0])
            .collect();
        assert_eq!(onsets.len(), expected.len(), "{groove:?} {onsets:?}");
        for (heard, scheduled) in onsets.into_iter().zip(expected) {
            assert!(
                (scheduled..scheduled + 128).contains(&heard),
                "{groove:?} {heard}/{scheduled}"
            );
        }
    }
}
