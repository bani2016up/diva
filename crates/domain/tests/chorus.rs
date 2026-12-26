use diva_domain::*;

#[test]
fn chorus_registry_exposes_two_stable_ids_with_independent_synced_rates() {
    let styles: Vec<_> = Effect::ALL
        .into_iter()
        .filter(|fx| fx.info().id.starts_with("chorus-"))
        .collect();
    assert_eq!(
        styles.iter().map(|fx| fx.info().id).collect::<Vec<_>>(),
        ["chorus-classic", "chorus-ensemble"]
    );
    let mut existing = Node::new(NodeKind::Splitter, "Existing Splitter", 0., 0.);
    existing.controls.insert(Param::Effect, 1.);
    for (&effect, slot) in styles.iter().zip([18, 19]) {
        assert_eq!(effect.selector(), Some(slot));
        assert_eq!(Effect::from_selector(slot), Some(effect));
        assert_eq!(serde_json::to_value(effect).unwrap(), effect.info().id);
        assert_eq!(effect.params().len(), 5);
        let rate = effect.params()[0];
        let timing = rate.timing().expect("tempo-synced rate");
        assert_eq!(timing.unit, TimingUnit::Hertz);
        assert_eq!(existing.sync[&rate], timing.default);
        for &division in Division::ALL {
            for bpm in [40., 240.] {
                assert!(
                    rate.spec()
                        .accepts(timing.unit.resolve(Some(division), 0., bpm))
                );
            }
        }
        for key in effect.params() {
            existing.controls.remove(key);
            existing.sync.remove(key);
        }
    }
    assert!(
        styles[0]
            .params()
            .iter()
            .all(|key| !styles[1].params().contains(key))
    );
    let id = existing.id;
    let legacy = serde_json::to_value(existing).unwrap();
    let reopened = serde_json::from_value(legacy).unwrap();
    let mut session = Session::new(Project::new("Legacy Splitter")).unwrap();
    session.execute(Command::AddNode(reopened)).unwrap();
    assert_eq!(
        session
            .project()
            .value(Target::Node(id, Param::Effect), Time::ZERO),
        Some(1.)
    );
    for effect in styles {
        let node = Node::new(NodeKind::Effect(effect), effect.info().name, 0., 0.);
        let channel = node.id;
        session.execute(Command::AddNode(node)).unwrap();
        let keys: Vec<_> = session.project().modulation_targets(channel).collect();
        for &param in effect.params() {
            assert!(keys.contains(&Target::Node(channel, param)));
        }
        let rate = effect.params()[0];
        let target = Target::Node(id, rate);
        assert_eq!(session.project().base(target), Some(rate.spec().default));
        assert_eq!(session.project().division(target, Time::ZERO), None);
        session
            .execute(Command::SetDivision(
                target,
                Division::try_from([1, 1]).unwrap(),
            ))
            .unwrap();
        assert!(session.project().synced(target));
        assert!(session.undo());
        assert!(!session.project().synced(target));
    }
}
