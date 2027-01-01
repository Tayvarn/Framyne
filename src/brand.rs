//! Framyne's brand: the window-cursor mark, brand palette, Outfit typography and the
//! rune-kit theme built from them.

use rune::{Color, El, FontSmoothing, Icon, TextStyle, icon};
use rune_kit::{Kit, Type};
use std::sync::OnceLock;

pub const BLUE: u32 = 0x0369C9;
pub const DEEP_BLUE: u32 = 0x024A91;
pub const NIGHT: u32 = 0x071521;
pub const SLATE: u32 = 0x52606D;
pub const WHITE: u32 = 0xFFFFFF;
pub const HAIRLINE: u32 = 0xE4E4E7;

/// Outfit variable (100–900), the interface and wordmark typeface.
static OUTFIT: &[u8] = include_bytes!("../assets/fonts/Outfit.ttf");

/// Outfit, with the theme's Inter and IBM Plex Mono kept as symbol fallback.
pub static FONTS: &[&[u8]] = &[
    OUTFIT,
    framyne_theme::FONTS[0],
    framyne_theme::FONTS[1],
    framyne_theme::FONTS[2],
];

/// `AppSpec::families`: the sans and mono slots both use Outfit.
pub const FAMILIES: (&str, &str) = ("Outfit", "Outfit");

/// The Framyne mark: an open window frame with a cursor arrow, on the brand's 48-unit grid.
static MARK: Icon = Icon {
    name: "framyne-mark",
    view: 48.0,
    body: r#"<path d="M22 41H14a8 8 0 0 1-8-8V14a8 8 0 0 1 8-8h20a8 8 0 0 1 8 8v8" fill="none" stroke="currentColor" stroke-width="5" stroke-linecap="round"/><path d="M25 25l18 7-8 3-3 8z" fill="currentColor" stroke="currentColor" stroke-width="3" stroke-linejoin="round"/>"#,
};

/// The brand mark in `ink`; white on dark grounds, Framyne blue on light grounds.
pub fn mark(size: f32, ink: Color) -> El {
    icon(&MARK, size).color(ink).key("mark")
}

pub fn brand_blue() -> Color {
    Color::srgb(BLUE)
}

pub fn brand_ink(dark: bool) -> Color {
    if dark {
        Color::srgb(WHITE)
    } else {
        brand_blue()
    }
}

/// Glyph rasterisation for the Appearance page's Font smoothing setting. On, the default,
/// draws thinner grayscale text like a browser's `-webkit-font-smoothing: antialiased`; off
/// keeps the heavier CoreText-style macOS default.
pub fn font_smoothing_mode(thin: bool) -> FontSmoothing {
    if thin {
        FontSmoothing::Off
    } else {
        FontSmoothing::On
    }
}

fn type_scale() -> Type {
    let ui = TextStyle::new(13.0, 400.0).lh(20.0).tracking(-0.04);
    Type {
        ui,
        ui_medium: TextStyle::new(13.0, 500.0).lh(20.0).tracking(-0.04),
        ui_compact: TextStyle::new(13.0, 400.0).lh(16.0).tracking(-0.04),
        small: TextStyle::new(11.0, 400.0).lh(12.0).tracking(0.0),
        small_medium: TextStyle::new(11.0, 500.0).lh(12.0).tracking(0.0),
        body: TextStyle::new(14.0, 400.0).lh(21.0),
        body_medium: TextStyle::new(14.0, 500.0).lh(21.0),
        text_small: TextStyle::new(13.0, 400.0).lh(19.5),
        text_small_medium: TextStyle::new(13.0, 500.0).lh(19.5),
        text_xsmall: TextStyle::new(12.0, 400.0).lh(18.0),
        text_xsmall_medium: TextStyle::new(12.0, 500.0).lh(18.0),
        mono: TextStyle::new(12.0, 400.0).mono().lh(18.0),
    }
}

fn build(dark: bool) -> Kit {
    let mut k = framyne_theme::kit(dark).clone();
    let blue = Color::srgb(BLUE);
    let deep = Color::srgb(DEEP_BLUE);
    let white = Color::srgb(WHITE);

    // Keep the app's dark grey and light theme grounds; Framyne blue is only a small accent:
    // the mark, primary buttons, links and focus rings.
    k.ty = type_scale();
    k.c.bg_accent = blue;
    k.c.bg_icon_button_contrast = blue;
    k.c.text_accent = blue;
    k.c.icon_accent = blue;
    k.c.border_focus = blue;
    k.c.submit_fg = white;
    k.c.submit_icon = white;
    k.c.submit_highlight = white.alpha(0.18);
    k.c.submit_hover = deep;
    k.c.contrast_hover = deep;
    k.c.contrast_pressed = deep;
    // The theme outlines primary buttons with a 0.5 pt ring (light in dark mode, grey in light
    // mode). Keep the inset highlights and drop shadow, but drop the outer ring so the blue
    // Submit buttons stay clean against the panel.
    k.elevation
        .button_contrast
        .retain(|s| s.inset || s.blur > 0.0 || s.spread <= 0.0);
    k
}

/// The rune-kit theme for Framyne's brand palette and Outfit typography.
pub fn kit(dark: bool) -> &'static Kit {
    static KITS: [[OnceLock<Kit>; 2]; 2] = [const { [const { OnceLock::new() }; 2] }; 2];
    let srgb = rune::theme::blends_srgb();
    KITS[dark as usize][srgb as usize].get_or_init(|| rune::theme::with_blend(srgb, || build(dark)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn primary_buttons_have_no_outer_outline_ring() {
        for dark in [false, true] {
            let layers = &kit(dark).elevation.button_contrast;
            assert!(
                !layers
                    .iter()
                    .any(|s| !s.inset && s.blur == 0.0 && s.spread > 0.0),
                "dark {dark}: primary button still has an outline ring: {layers:?}"
            );
            assert!(
                layers.iter().any(|s| s.blur > 0.0),
                "dark {dark}: primary button lost its drop shadow"
            );
        }
    }
}
