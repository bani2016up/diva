//! Shared Rune controls. Graph colors are project data and live outside these theme tokens.

use rune::{Color, Cursor, El, LineCap, Shape, TextStyle, canvas, el, text};

#[cfg(test)]
mod contrast;
#[cfg(test)]
mod fields;

pub const BAR: u32 = 0x232428;
pub const SURFACE: u32 = 0x1a1b1e;
pub const HOVER: u32 = 0x3a3b41;
pub const TEXT: u32 = 0xe5e6e9;
pub const MUTED: u32 = 0xacafb7;
pub const ACCENT: u32 = 0xff854e;
pub const MODULATION: u32 = 0x62d7c7;
pub const ACTIVE: u32 = 0x443028;

pub fn rgb(hex: u32) -> Color {
    Color::srgb(hex)
}

pub fn count_label<N: std::fmt::Display + PartialEq + From<u8>>(
    count: N,
    one: &str,
    many: &str,
) -> String {
    let noun = if count == N::from(1) { one } else { many };
    format!("{count} {noun}")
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

pub fn primary_button(key: impl Into<String>, title: impl Into<String>) -> El {
    bright_button(key, title, rgb(ACCENT))
}

/// Dark glyphs on a vivid fill need a translucent pointer overlay.
pub fn bright_button(key: impl Into<String>, title: impl Into<String>, fill: Color) -> El {
    button(key, title)
        .fill(fill)
        .hover(Color::WHITE.alpha(0.16))
        .press(Color::BLACK.alpha(0.12))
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
    if matches!(path, POINTER | START | PLAY | STOP | PAUSE) {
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

pub const LINE: u32 = 0x393a40;
pub const RAISED: u32 = 0x303136;
pub const NEUTRAL: u32 = 0xcbcbd3;
pub const LFO_WAVE: &str = "M2 12c4 0 3-7 6-7s5 14 8 14 3-7 6-7";
pub const OSC: &str = "M3 16h4m-1-5h5m-1-5h6m-2 10h6m-3-5h4";
pub const INST: &str = "M2 12h3l3-9 4 18 4-15 3 6h3";
pub const COMBINER: &str = "M2 5h4c5 0 5 7 11 7h5M2 19h4c5 0 5-7 11-7";
pub const ARP: &str = "M2 19h5v-5h5V9h5V4h5";
pub const SPLITTER: &str = "M3 12h4c5 0 5-7 11-7h3M7 12c5 0 5 7 11 7h3";
pub const BLENDER: &str = "M3 5h4c5 0 5 7 11 7h3M3 19h4c5 0 5-7 11-7";
pub const MASTER: &str = "M3 9h4l5-5v16l-5-5H3ZM16 8a6 6 0 0 1 0 8M19 5a10 10 0 0 1 0 14";
pub const GROUP: &str = "M8 3H4v4m12-4h4v4M4 17v4h4m12-4v4h-4M8 8h8v8H8z";
pub const POWER: &str = "M12 3v9M7 5.5a8.5 8.5 0 1 0 10 0";

pub const WELL: u32 = 0x101113;
pub const SEARCH: &str = "M17 10a7 7 0 1 1-14 0 7 7 0 1 1 14 0ZM15 15l6 6";
pub const CHECK: &str = "M4 12l5 5L20 6";

pub fn field(value: impl Into<String>) -> rune::TextEdit {
    let mut field = rune::TextEdit::new(value);
    field.set_single_line(true);
    field
}

pub fn field_view(edit: &rune::TextEdit, style: TextStyle) -> El {
    rune::text_input(edit, style)
        .single_line()
        .align_y(rune::Align::Center)
        .color(rgb(TEXT))
        .fill(rgb(WELL))
        .focus_border(rgb(ACCENT))
}

pub const FOLLOW: &str = "M13 3v18M3 12h7m-3-3 3 3-3 3m10-6 4 3-4 3";
pub const START: &str = "M5 5v14M19 5L8.5 12 19 19Z";
pub const CLOSE: &str = "M6 6l12 12M6 18L18 6";

pub const UNDO: &str = "M10 5 4 11l6 6M4 11h10q6 0 6 6v2";
pub const REDO: &str = "M14 5l6 6-6 6m6-6H10q-6 0-6 6v2";
pub const METRONOME: &str = "M4 20h16L15 4H9L4 20Zm8-4 8-12m-5 4 3 2M8 16h8";
pub const SCALE: &str = "M9 17V6l11-3v11M9 10l11-3M9 17a3 2.5 0 1 1-6 0 3 2.5 0 1 1 6 0M20 14a3 2.5 0 1 1-6 0 3 2.5 0 1 1 6 0";
pub const LOOP: &str =
    "M16 2l3 3-3 3M19 5H7a4 4 0 0 0-4 4v3M8 22l-3-3 3-3M5 19h12a4 4 0 0 0 4-4v-3";
pub fn dropdown(key: impl Into<String>, title: &str, value: impl Into<String>, width: f32) -> El {
    button(key, title)
        .size(width, 28.)
        .fill(rgb(WELL))
        .child(label(value).absolute(7., 6.).w(width - 21.))
        .child(icon(DOWN, 12., rgb(MUTED)).absolute(width - 15., 8.))
}

pub const PITCHES: [&str; 12] = [
    "C", "C♯", "D", "D♯", "E", "F", "F♯", "G", "G♯", "A", "A♯", "B",
];
pub const MORE: &str = "M4 12h.2M12 12h.2M20 12h.2";

// The source palette is exact. Only foreground text and outlines receive the mock's luminance lift.
pub fn foreground(hex: u32) -> u32 {
    let channels = [16, 8, 0].map(|shift| {
        let v = ((hex >> shift) & 255) as f32 / 255.;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    });
    let light = 0.2126 * channels[0] + 0.7152 * channels[1] + 0.0722 * channels[2];
    if light >= 0.34 {
        return hex;
    }
    let white = (0.34 - light) / (1. - light);
    channels.into_iter().fold(0, |rgb, c| {
        let v = c + (1. - c) * white;
        let x = if v <= 0.0031308 {
            12.92 * v
        } else {
            1.055 * v.powf(1. / 2.4) - 0.055
        };
        (rgb << 8) | (255. * x).round() as u32
    })
}

pub fn assigned(index: Option<u8>) -> u32 {
    index
        .map(|i| diva_domain::PALETTE[i as usize])
        .unwrap_or(NEUTRAL)
}

pub fn tint(index: Option<u8>) -> Color {
    rgb(foreground(assigned(index)))
}
pub const SIGNALS: &str = "M2 10v4m4-8v12m4-15v18m4-13v8m4-11v14m4-10v6";
pub const MAGNET: &str = "M4 4h5v9a3 3 0 0 0 6 0V4h5v9a8 8 0 0 1-16 0ZM4 8h5m6 0h5";
pub const TRASH: &str = "M4 6h16M9 6V3h6v3M6 6l1 15h10l1-15M10 10v7m4-7v7";
pub const CURVE: &str = "M2 17h4v-4H2ZM18 11h4V7h-4ZM6 15C13 15 11 9 18 9";
pub const PLAY: &str = "M6.5 4.5v15L19 12Z";
pub const STOP: &str = "M5.5 5.5H18.5V18.5H5.5Z";
pub const PAUSE: &str = "M6 5h4v14H6ZM14 5h4v14h-4Z";
