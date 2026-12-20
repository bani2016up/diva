//! Shared Rune controls. Graph colors are project data and live outside these theme tokens.

use rune::{Color, Cursor, El, LineCap, Shape, TextStyle, canvas, el, text};

pub const BAR: u32 = 0x232428;
pub const SURFACE: u32 = 0x1a1b1e;
pub const HOVER: u32 = 0x3a3b41;
pub const TEXT: u32 = 0xe5e6e9;
pub const MUTED: u32 = 0xacafb7;
pub const ACCENT: u32 = 0xff854e;
pub const ACTIVE: u32 = 0x443028;

pub fn rgb(hex: u32) -> Color {
    Color::srgb(hex)
}

pub fn label(value: impl Into<String>) -> El {
    text(value.into())
        .font(TextStyle::new(12., 550.))
        .color(rgb(TEXT))
        .truncate()
}

pub fn mono(value: impl Into<String>) -> El {
    text(value.into())
        .font(TextStyle::new(12., 500.).mono())
        .color(rgb(TEXT))
        .truncate()
}

pub fn button(key: impl Into<String>, title: impl Into<String>) -> El {
    let title = title.into();
    el().key(key.into())
        .role("button")
        .label(&title)
        .help(title)
        .focusable(true)
        .cursor(Cursor::Pointer)
        .center()
        .radius(2.)
        .hover(rgb(HOVER))
        .press(rgb(0x484950))
}

pub fn tool(key: &str, title: &str, glyph: &'static str, active: bool) -> El {
    let control = button(key, title).size(32., 28.);
    let control = if active {
        control.fill(rgb(ACTIVE))
    } else {
        control
    };
    control.child(icon(
        glyph,
        18.,
        rgb(if active { ACCENT } else { 0xc9cbd1 }),
    ))
}

// The 24-point paths come from the supplied visual reference in mockup/index.html.
pub const POINTER: &str = "M4 3l16.5 10-7.5 1-3 7Z";
pub const HAND: &str = "M6 13V6a1.7 1.7 0 0 1 3.4 0v5-7.2a1.7 1.7 0 1 1 3.4 0V11 5a1.7 1.7 0 1 1 3.4 0v7-4a1.7 1.7 0 0 1 3.4 0v6.2C19.6 24 9 23 6 18l-3.5-6a1.8 1.8 0 0 1 3-2Z";
pub const PLUS: &str = "M12 5v14M5 12h14";
pub const MINUS: &str = "M5 12h14";
pub const FIT: &str = "M4 9V4h5m6 0h5v5M4 15v5h5m6 0h5v-5";
pub const NEXT: &str = "M9 5l7 7-7 7";
pub const DOWN: &str = "M6 9l6 6 6-6";

pub fn icon(path: &'static str, size: f32, color: Color) -> El {
    let mut shape = Shape::new();
    if path == POINTER {
        shape = shape.fill_svg(path, color);
    }
    shape = shape.stroke_svg(path, 1.8, LineCap::Round, color);
    el().size(size, size).child(
        canvas(shape)
            .absolute(0., 0.)
            .size(24., 24.)
            .scale(size / 24.)
            .origin(0., 0.),
    )
}
