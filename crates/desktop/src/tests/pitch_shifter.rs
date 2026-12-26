use super::*;
use diva_domain::{Effect, NodeKind, Param, Target};

#[test]
fn pitch_shifter_library_entries_and_splitter_offer_independent_native_controls() {
    for key in ["pitch-shifter", "vocal-pitch-shifter"] {
        let effect = Effect::ALL
            .into_iter()
            .find(|effect| effect.info().id == key)
            .unwrap_or_else(|| panic!("Library processor {key} is missing"));
        let mut rt = run_workspace();
        let id = add_at(&mut rt, key, 350., 150.);
        assert_eq!(
            rt.state.project().node(id).unwrap().kind,
            NodeKind::Effect(effect)
        );
        click(&mut rt, &format!("fit-node-{id}"));
        let view = rt.a11y_json();
        for label in ["Semitones", "Cents", "Pitch processing latency"] {
            assert!(view.contains(label), "{key} is missing {label}");
        }
        let wet = effect.params()[2];
        click(&mut rt, &format!("fx-page-{id}"));
        click(&mut rt, &format!("fx-choose-{id}-{wet:?}"));
        secondary(&mut rt, &format!("node-{id}-{wet:?}"));
        assert!(rt.state.project().curve(Target::Node(id, wet)).is_some());
        click(&mut rt, "undo");
        assert!(rt.state.project().curve(Target::Node(id, wet)).is_none());
    }

    let (mut rt, id) = super::processors::processor(NodeKind::Splitter);
    let select = |rt: &mut Runtime<Workspace>, effect: Effect| {
        click(rt, &format!("split-effect-{id}"));
        click(rt, &format!("split-{effect:?}"));
    };
    let find = |id| Effect::ALL.into_iter().find(|e| e.info().id == id).unwrap();
    let general = find("pitch-shifter");
    let vocal = find("vocal-pitch-shifter");
    select(&mut rt, vocal);
    let wet = vocal.params()[2];
    let formant = vocal.params()[3];
    assert_eq!(formant.spec().name, "Formants");
    click(&mut rt, &format!("fx-page-{id}"));
    click(&mut rt, &format!("fx-choose-{id}-{wet:?}"));
    assert!(rt.a11y_json().contains("Preserve"));
    let target = Target::Node(id, formant);
    drag(&mut rt, &format!("node-{id}-{formant:?}"), 0., 96., false);
    assert_eq!(rt.state.value(target), 0.);
    select(&mut rt, general);
    assert_eq!(
        rt.state.value(Target::Node(id, Param::Effect)),
        general.selector().unwrap() as f64
    );
    assert!(!rt.a11y_json().contains("Formants"));
    select(&mut rt, vocal);
    assert_eq!(rt.state.value(target), 0.);
}
