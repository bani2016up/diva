use diva_domain::{Command::*, *};
use serde_json::json;

#[test]
fn legacy_master_is_bypassed_and_round_trips_without_new_fields() {
    let mut document = serde_json::to_value(Project::new("Older mix")).unwrap();
    let master = &mut document["nodes"][0];
    master["controls"] = json!({"volume": -5.25});
    master.as_object_mut().unwrap().remove("sync");
    let project: Project = serde_json::from_value(document.clone()).unwrap();
    project.validate().unwrap();
    let controls = &project.master().controls;
    assert_eq!(controls[&Param::Volume], -5.25);
    assert_eq!(controls[&Param::Limiter], 0.);
    assert_eq!(controls[&Param::LimiterDrive], 0.);
    assert_eq!(controls[&Param::LimiterCeiling], -1.);
    assert_eq!(controls[&Param::LimiterRelease], 125.);
    assert_eq!(serde_json::to_value(&project).unwrap(), document);
}

#[test]
fn master_limiter_controls_have_stable_keys_sync_automation_and_undo() {
    let p = Project::new("Master test");
    let target = |key| Target::Node(p.master().id, key);
    let mode = target(Param::Limiter);
    let drive = target(Param::LimiterDrive);
    let ceiling = target(Param::LimiterCeiling);
    let release = target(Param::LimiterRelease);
    let mut s = Session::new(p.clone()).unwrap();
    for (key, value) in [(mode, 0.5), (drive, 25.), (ceiling, 0.1), (release, 0.)] {
        assert!(s.execute(SetValue(key, value)).is_err());
    }
    let eighth = Division::try_from([1, 8]).unwrap();
    s.execute(Compound(vec![
        SetTempo(120.),
        SetValue(mode, 1.),
        SetValue(drive, 4.5),
        SetValue(ceiling, -2.),
        SetDivision(release, eighth),
        AddCurve(mode),
        SetPoint(mode, Time::ONE, 2.),
        AddCurve(ceiling),
        SetPoint(ceiling, Time::ONE, -6.),
    ]))
    .unwrap();
    let middle = Time::new(1, 2);
    assert_eq!(s.project().value(mode, middle), Some(1.));
    assert_eq!(s.project().value(mode, Time::ONE), Some(2.));
    assert_eq!(s.project().value(ceiling, middle), Some(-4.));
    assert_eq!(s.project().value(release, middle), Some(250.));
    let json = serde_json::to_value(s.project()).unwrap();
    let node = &json["nodes"][0];
    assert_eq!(node["controls"]["limiter"], 1.);
    assert_eq!(node["controls"]["limiterDrive"], 4.5);
    assert_eq!(node["controls"]["limiterCeiling"], -2.);
    assert_eq!(node["sync"]["limiterRelease"], json!([1, 8]));
    let reopened: Project = serde_json::from_value(json).unwrap();
    reopened.validate().unwrap();
    assert!(s.undo());
    assert_eq!(s.project(), &p);
    assert!(s.redo());
    assert_eq!(s.project(), &reopened);
}
