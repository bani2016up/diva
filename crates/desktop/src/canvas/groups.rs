use super::{Rect, palette::Tint};
use crate::{Workspace, ui::*};
use diva_domain::{Command, Group, Id};
use rune::{Cursor, Drag, El, KeyEvent, Phase, Shape, Tx, canvas, el};

impl Workspace {
    pub(super) fn select_member(&mut self, id: Id) {
        let selection = &mut self.canvas.members;
        if let Some(position) = selection.iter().position(|v| *v == id) {
            selection.remove(position);
        } else {
            selection.push(id);
        }
    }

    pub fn clean_members(&mut self) {
        if self
            .canvas
            .sampler_fit
            .is_some_and(|id| self.session.project().node(id).is_none())
        {
            self.canvas.leave_sampler_fit();
        }
        self.canvas
            .members
            .retain(|id| self.session.project().node(*id).is_some());
    }

    fn create_group(&mut self, tx: &mut Tx) {
        if self.canvas.members.len() < 2 {
            self.notice = Some("Shift-click two or more node headers to create a group.".into());
            return;
        }
        let color = self
            .project()
            .branch_color(self.canvas.members[0])
            .unwrap_or(0);
        let group = Group::new("Group", color, self.canvas.members.clone());
        let id = group.id;
        if self.apply(Command::AddGroup(group)) {
            self.canvas.members.clear();
            self.pick_color(Tint::Group(id), tx);
        }
    }

    pub fn group_key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        if event.is_command('g') {
            self.create_group(tx);
            return true;
        }
        if event.key == rune::Key::Escape && !self.canvas.members.is_empty() {
            self.canvas.members.clear();
            return true;
        }
        false
    }

    pub(super) fn group_control(&self) -> El {
        button("group-selection", "Group selection (⌘G)")
            .absolute(266., 6.)
            .size(130., 28.)
            .fill(rgb(RAISED))
            .child(icon(GROUP, 16., rgb(ACCENT)).absolute(6., 6.))
            .child(
                label(format!("Group {}    ⌘G", self.canvas.members.len()))
                    .absolute(30., 7.)
                    .color(rgb(ACCENT)),
            )
            .on_press(Self::create_group)
    }

    fn drag_group(&mut self, id: Id, resize: bool, d: &mut Drag, tx: &mut Tx) {
        tx.instant();
        if d.phase == Phase::Down {
            d.data = self.canvas.camera().zoom;
            return;
        }
        if !resize {
            self.move_frame(id, d, d.data, tx);
            return;
        }
        let Some(g) = self.session.project().group(id) else {
            return;
        };
        let dx = f64::from(d.dx / d.data);
        let dy = f64::from(d.dy / d.data);
        let command = Command::ResizeGroup(id, (g.right + dx).max(0.), (g.bottom + dy).max(0.));
        if self.gesture(command, d) {
            self.canvas.manual = Some(self.canvas.camera());
        }
    }
}

pub(super) fn group_frame(group: &Group, rect: Rect) -> El {
    let id = group.id;
    let color = tint(Some(group.color));
    let mut outline = Shape::new();
    for vertical in [false, true] {
        let length = if vertical { rect.h } else { rect.w };
        let stride = 10_f32.max(length / 1024.);
        for n in 0..(length / stride).ceil() as usize {
            let offset = stride * n as f32;
            let dash = (length - offset).min(stride * 0.55);
            for edge in [0., if vertical { rect.w - 1. } else { rect.h - 1. }] {
                let segment = if vertical {
                    [edge, offset, 1., dash]
                } else {
                    [offset, edge, dash, 1.]
                };
                outline = outline.rect(segment, color.alpha(0.65));
            }
        }
    }
    el().key(format!("group-{id}"))
        .radius(4.)
        .fill(color.alpha(0.045))
        .child(canvas(outline).absolute(0., 0.).size(rect.w, rect.h))
        .child(
            el().key(format!("group-title-{id}"))
                .label(&group.name)
                .help("Drag to move group")
                .absolute(0., 0.)
                .size(rect.w - 68., 32.)
                .cursor(Cursor::Grab)
                .child(icon(GROUP, 16., color).absolute(9., 8.))
                .child(
                    label(&group.name)
                        .color(color)
                        .absolute(30., 9.)
                        .w(rect.w - 100.),
                )
                .on_drag(move |s: &mut Workspace, d, tx| s.drag_group(id, false, d, tx))
                .on_secondary_press(move |s: &mut Workspace, _, tx| {
                    s.pick_color(Tint::Group(id), tx)
                }),
        )
        .child(
            tool(&format!("fit-group-{id}"), "Fit group", FIT, false)
                .absolute(rect.w - 65., 2.)
                .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                    tx.instant();
                    s.focus_node(id);
                }),
        )
        .child(
            tool(&format!("group-menu-{id}"), "Group options", MORE, false)
                .absolute(rect.w - 34., 2.)
                .on_press(move |s: &mut Workspace, tx: &mut Tx| s.pick_color(Tint::Group(id), tx)),
        )
        .child(
            el().key(format!("resize-group-{id}"))
                .absolute(rect.w - 22., rect.h - 22.)
                .size(22., 22.)
                .cursor(Cursor::ResizeNwse)
                .help("Resize group")
                .child(icon("M6 19 19 6M13 19l6-6", 18., color))
                .on_drag(move |s: &mut Workspace, d, tx| s.drag_group(id, true, d, tx)),
        )
}
