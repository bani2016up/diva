use super::*;
use diva_domain::{Command, Connection, Effect, Node, NodeKind, Param, Port, Target, Time};
use diva_engine::AutoFilterResponse;

pub(super) fn exercise_controls(rt: &mut Runtime<Workspace>, id: Id) {
    for (key, choice) in [(Param::AutoFilterResponse, 3), (Param::AutoFilterSlope, 1)] {
        let target = Target::Node(id, key);
        let original = rt.state.value(target);
        click(rt, &format!("node-{id}-{key:?}"));
        click(rt, &format!("auto-filter-{key:?}-{choice}"));
        assert_eq!(rt.state.value(target), f64::from(choice));
        click(rt, "undo");
        assert_eq!(rt.state.value(target), original);
    }
    for key in [
        Param::AutoFilterCutoff,
        Param::AutoFilterResonance,
        Param::AutoFilterDrive,
        Param::AutoFilterBlend,
    ] {
        let target = Target::Node(id, key);
        let original = rt.state.value(target);
        at(
            rt,
            &format!("node-{id}-{key:?}"),
            (0.25, 0.5),
            (0.17, 0.),
            false,
        );
        assert_ne!(rt.state.value(target), original);
        click(rt, "undo");
        assert_eq!(rt.state.value(target), original);
    }
}

#[test]
fn auto_filter_standalone_and_splitter_expose_undoable_native_controls() {
    for kind in [NodeKind::Effect(Effect::AutoFilter), NodeKind::Splitter] {
        let (mut rt, id) = super::processors::processor(kind);
        if kind == NodeKind::Splitter {
            click(&mut rt, &format!("split-effect-{id}"));
            click(&mut rt, "split-AutoFilter");
        }
        let plot = format!("auto-filter-response-{id}");
        assert!(rt.find(&plot).is_some());
        assert!(
            rt.a11y_json()
                .contains("Auto Filter small-signal response · 1200 Hz")
        );
        exercise_controls(&mut rt, id);
        click(&mut rt, &format!("bypass-{id}"));
        assert!(rt.a11y_json().contains("Auto Filter response · Bypassed"));
        click(&mut rt, "undo");
        assert!(
            rt.a11y_json()
                .contains("Auto Filter small-signal response · 1200 Hz")
        );
    }
}

#[test]
fn auto_filter_routing_keeps_lfo_and_follower_cables_distinct_and_reports_cutoff_range() {
    let mut p = diva_domain::Project::new("Filter routing");
    let lfo = Node::new(NodeKind::Lfo, "Pulse", 0., 0.);
    let follower = Node::new(NodeKind::EnvelopeFollower, "Drum envelope", 0., 250.);
    let filter = Node::new(NodeKind::Effect(Effect::AutoFilter), "Sweep", 540., 0.);
    let id = filter.id;
    p.nodes[0].x = 1020.;
    let cutoff = Target::Node(id, Param::AutoFilterCutoff);
    p.connections
        .push(Connection::new(&filter, Port::Out, p.master(), 0));
    p.nodes.extend([lfo.clone(), follower.clone(), filter]);
    let mut rt = project_window(p);
    assert!(rt.state.files.registry.get("add-auto-filter").is_some());
    assert!(rt.find(&format!("in-{id}-0")).is_some());
    assert!(rt.find(&format!("in-{id}-1")).is_none());
    assert!(rt.find(&format!("out-{id}-Out")).is_some());
    let mut routes = Vec::new();
    for source in [lfo, follower] {
        click(&mut rt, &format!("out-{}-Out", source.id));
        for key in [
            Param::AutoFilterCutoff,
            Param::AutoFilterResonance,
            Param::AutoFilterDrive,
            Param::AutoFilterBlend,
        ] {
            assert!(rt.find(&format!("mod-in-{id}-{key:?}")).is_some());
        }
        for key in [
            Param::AutoFilterResponse,
            Param::AutoFilterSlope,
            Param::Bypass,
        ] {
            assert!(rt.find(&format!("mod-in-{id}-{key:?}")).is_none());
        }
        click(&mut rt, &format!("mod-in-{id}-AutoFilterCutoff"));
        let cable = rt.state.project().connections.last().unwrap();
        assert_eq!(cable.from, source.id);
        assert_eq!(cable.target, Some(cutoff));
        routes.push(cable.id);
        if rt.find("inspector").is_some() {
            click(&mut rt, "close-inspector");
        }
    }
    for cable in &routes {
        assert!(rt.find(&format!("wire-{cable}")).is_some());
        assert!(rt.find(&format!("mod-cable-{cable}")).is_some());
    }
    rt.update(|s, tx| {
        tx.instant();
        for &cable in &routes {
            s.apply(Command::SetValue(
                Target::Connection(cable, Param::Depth),
                0.02,
            ));
        }
        s.apply(Command::AddCurve(cutoff));
        s.apply(Command::SetPoint(cutoff, Time::ZERO, 1300.));
        s.apply(Command::SetPoint(cutoff, Time::new(1, 4), 1700.));
    });
    rt.frame(0.);
    click(&mut rt, &format!("fit-node-{id}"));
    rt.update(|s, tx| {
        tx.instant();
        s.status.playing = true;
        s.status.auto_filters.insert(
            id,
            AutoFilterResponse::from_controls(|key| {
                if key == Param::AutoFilterCutoff {
                    1765.
                } else {
                    key.spec().default
                }
            }),
        );
    });
    rt.frame(0.);
    let view = rt.a11y_json();
    assert!(view.contains("Auto Filter small-signal response · 1765 Hz"));
    let range = format!("auto-filter-range-{id}");
    let visible_range = rt
        .elements()
        .iter()
        .filter_map(|element| element.text.as_deref())
        .find(|text| text.contains("· Range "))
        .map(str::to_owned);
    assert_eq!(
        visible_range.as_deref(),
        Some("1765 Hz · Range 940–2019 Hz")
    );
    assert!(rt.find(&range).is_some());
    rt.update(|s, tx| {
        tx.instant();
        s.status.playing = false;
    });
    rt.frame(0.);
    click(&mut rt, "fit-canvas");
    let original = rt.state.project().curve(cutoff).unwrap().clone();
    for cable in routes {
        click(&mut rt, &format!("mod-cable-{cable}"));
        click(&mut rt, "disconnect");
        assert!(rt.state.project().connection(cable).is_none());
    }
    assert_eq!(rt.state.project().curve(cutoff), Some(&original));
    assert_eq!(rt.state.value(cutoff), 1300.);
    click(&mut rt, &format!("fit-node-{id}"));
    assert!(rt.find(&range).is_none());
    click(&mut rt, "undo");
    assert!(rt.find(&range).is_some());
}
