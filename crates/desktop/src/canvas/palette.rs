//! A keyboard preview is an uncommitted project candidate, shared by every branch display.

use super::Layout;
use crate::{Workspace, ui::*};
use diva_domain::{Command, Id, PALETTE};
use rune::{El, Key, KeyEvent, Tx, el};

#[derive(Clone, Copy)]
pub enum Tint {
    Instrument(Id),
    Group(Id),
}

impl Tint {
    fn command(self, index: u8) -> Command {
        match self {
            Self::Instrument(id) => Command::SetColor(id, index),
            Self::Group(id) => Command::SetGroupColor(id, index),
        }
    }
}

#[derive(Clone, Copy)]
pub struct Palette {
    target: Tint,
    index: u8,
    anchor: Option<[f32; 2]>,
}

impl Workspace {
    pub(super) fn pick_color(&mut self, target: Tint, tx: &mut Tx) {
        let index = match target {
            Tint::Instrument(id) => self.project().node(id).map(|n| n.color),
            Tint::Group(id) => self.project().group(id).map(|g| g.color),
        };
        let Some(index) = index else {
            return;
        };
        let anchor = tx.press_point().map(|p| [p.window().x, p.window().y + 14.]);
        self.canvas.palette = Some(Palette {
            target,
            index,
            anchor,
        });
        tx.instant();
        tx.focus(format!("color-{index}"), false);
    }

    fn close_palette(&mut self, tx: &mut Tx) {
        self.canvas.palette = None;
        self.preview = None;
        tx.instant();
        tx.blur();
    }

    fn choose_color(&mut self, index: u8, tx: &mut Tx) {
        if let Some(palette) = self.canvas.palette {
            self.close_palette(tx);
            self.apply(palette.target.command(index));
        }
    }

    pub fn palette_view_active(&self) -> bool {
        self.canvas.palette.is_some()
    }

    pub fn palette_key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        let Some(palette) = self.canvas.palette.as_mut() else {
            return false;
        };
        let offset = match event.key {
            Key::Left => -1,
            Key::Right => 1,
            Key::Up => -8,
            Key::Down => 8,
            Key::Escape => {
                self.close_palette(tx);
                return true;
            }
            Key::Enter => {
                let index = palette.index;
                self.choose_color(index, tx);
                return true;
            }
            _ => return false,
        };
        palette.index = (i32::from(palette.index) + offset).rem_euclid(32) as u8;
        self.preview = self
            .session
            .prepare(palette.target.command(palette.index))
            .ok();
        tx.instant();
        tx.focus(format!("color-{}", palette.index), false);
        true
    }

    pub fn palette_view(&self, layout: Layout) -> Option<El> {
        let palette = self.canvas.palette?;
        let (heading, height) = match palette.target {
            Tint::Group(_) => ("Visual group", 203.),
            Tint::Instrument(_) => ("Audio source color", 164.),
        };
        let width = 266.;
        let [x, y] = palette.anchor.unwrap_or([(layout.width - width) / 2., 66.]);
        let mut panel = el()
            .key("palette")
            .role("dialog")
            .label(heading)
            .absolute(
                x.clamp(8., layout.width - width - 8.),
                y.clamp(8., layout.height - height - 8.),
            )
            .size(width, height)
            .radius(4.)
            .fill(rgb(BAR))
            .border(1., rgb(0x505158))
            .shadow(8., 22., rune::Color::BLACK.alpha(0.55))
            .modal_tx(true, Self::close_palette)
            .on_escape(Self::close_palette)
            .child(label(heading).absolute(12., 9.).color(rgb(MUTED)));
        for (i, color) in PALETTE.iter().copied().enumerate() {
            let hue = [
                "Violet", "Green", "Orange", "Blue", "Pink", "Yellow", "Cyan", "Red",
            ][i % 8];
            let tone = ["Vivid", "Bright", "Soft", "Deep"][i / 8];
            let mut swatch = button(format!("color-{i}"), format!("{tone} {hue} · #{color:06X}"))
                .absolute(9. + (i % 8) as f32 * 31., 32. + (i / 8) as f32 * 31.)
                .size(30., 30.)
                .child(el().size(24., 24.).radius(2.).fill(rgb(color)))
                .on_press(move |s: &mut Workspace, tx: &mut Tx| s.choose_color(i as u8, tx));
            if palette.index as usize == i {
                swatch = swatch
                    .border(1., rgb(TEXT))
                    .child(icon(CHECK, 16., rgb(WELL)).absolute(6., 6.));
            }
            panel = panel.child(swatch);
        }
        if let Tint::Group(id) = palette.target {
            panel = panel
                .child(
                    button("rename-group", "Rename group")
                        .absolute(10., 163.)
                        .size(132., 28.)
                        .fill(rgb(RAISED))
                        .child(label("Rename group…"))
                        .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                            s.close_palette(tx);
                            if let Some(g) = s.project().group(id) {
                                s.ask("Rename group", g.name.clone(), tx, move |s, name, _| {
                                    s.apply(Command::RenameGroup(id, name));
                                });
                            }
                        }),
                )
                .child(
                    button("ungroup", "Ungroup")
                        .absolute(150., 163.)
                        .size(104., 28.)
                        .child(label("Ungroup").color(rgb(ACCENT)))
                        .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                            s.close_palette(tx);
                            s.apply(Command::Ungroup(id));
                        }),
                );
        }
        Some(panel)
    }
}
