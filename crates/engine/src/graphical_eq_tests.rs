use crate::{
    AudioStatus, PatchPaths,
    fixtures::node_mut,
    live::{Action, Controller},
    live_tests::no_heap,
    render_tests::shelf_project,
};
use diva_domain::*;

#[test]
fn adding_moving_and_removing_a_band_never_interrupts_the_running_transport() {
    for kind in [NodeKind::Effect(Effect::Eq), NodeKind::Splitter] {
        let (mut project, _, target) = shelf_project(kind, true, 440., -6.);
        let (mut ui, mut callback) = Controller::channel(48_000).unwrap();
        let paths = PatchPaths::new();
        ui.update(&project, &paths).unwrap();
        ui.action(Action::Play);
        let mut block = [[0.; 2]; 128];
        no_heap(|| callback.render(&mut block));
        let id = target.owner();
        for step in 0..3 {
            let node = node_mut(&mut project, id);
            match step {
                0 => node.bands.push(EqBand::default()),
                1 => node.bands.swap(0, 1),
                _ => {
                    node.bands.remove(0);
                }
            }
            ui.update(&project, &paths).unwrap();
            no_heap(|| callback.render(&mut block));
            let mut status = AudioStatus::default();
            ui.poll(&mut status);
            assert!(
                status.playing && status.error.is_none(),
                "interrupted at step {step}"
            );
            assert_eq!(status.position, (step + 2) as f64 * 128. / 96000.);
        }
    }
}
