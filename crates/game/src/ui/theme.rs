//! Colours, text sizes and spacing for every panel, in one place.

use bevy::prelude::*;

pub(crate) const TEXT: Color = Color::WHITE;
pub(crate) const DIM: Color = Color::srgb(0.62, 0.62, 0.68);
pub(crate) const GOOD: Color = Color::srgb(0.55, 0.85, 0.55);
pub(crate) const WARN: Color = Color::srgb(0.95, 0.75, 0.3);
pub(crate) const BAD: Color = Color::srgb(0.95, 0.55, 0.5);
pub(crate) const LINK: Color = Color::srgb(0.6, 0.78, 1.0);
/// The empty part of a bar.
pub(crate) const BAR_BACK: Color = Color::srgb(0.2, 0.2, 0.24);

/// Pixels of padding either side of a button label.
pub(crate) const PAD_X: f32 = 8.0;
pub(crate) const PAD_Y: f32 = 3.0;
/// Pixels a monospace letter takes at body size.
pub(crate) const LETTER: f32 = 9.0;
pub(crate) const BAR_HEIGHT: f32 = 12.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Size {
    Small,
    Body,
    Heading,
    #[allow(dead_code)] // for the title screen and later headers
    Title,
}

impl Size {
    pub(crate) fn px(self) -> f32 {
        match self {
            Size::Small => 12.0,
            Size::Body => 14.0,
            Size::Heading => 15.0,
            Size::Title => 20.0,
        }
    }
}

/// A size in pixels at the player's UI size (a whole percent).
#[allow(dead_code)] // for pages sized to the UI setting
pub(crate) fn scale(px: f32, percent: u32) -> f32 {
    (px * percent as f32 / 100.0).round()
}

/// The colour a tone is drawn in.
pub(crate) fn tone_color(tone: crate::ui::Tone) -> Color {
    use crate::ui::Tone;
    match tone {
        Tone::Normal => TEXT,
        Tone::Dim => DIM,
        Tone::Good => GOOD,
        Tone::Warn => WARN,
        Tone::Bad => BAD,
        Tone::Link => LINK,
    }
}
