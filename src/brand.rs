//! Framyne's brand: the window-cursor mark, brand palette, Outfit typography and the
//! rune-kit theme built from them.

use rune::{Color, El, FontSmoothing, Icon, Shape, TextStyle, el, icon};
use rune_kit::{Kit, Type};
use std::sync::OnceLock;

pub const BLUE: u32 = 0x0369C9;
pub const DEEP_BLUE: u32 = 0x024A91;
pub const NIGHT: u32 = 0x071521;
pub const SLATE: u32 = 0x52606D;
pub const WHITE: u32 = 0xFFFFFF;
pub const HAIRLINE: u32 = 0xE4E4E7;
/// Tayvarn's black ground/ink, used for the wordmark on light surfaces.
pub const TAYVARN_BLACK: u32 = 0x0A0A0A;

/// Outfit variable (100–900), the interface and wordmark typeface.
static OUTFIT: &[u8] = include_bytes!("../assets/fonts/Outfit.ttf");

/// Inter variable, kept as the symbol/script fallback (for example `⌘`).
static INTER: &[u8] = include_bytes!("../assets/fonts/InterVariable.ttf");

/// Outfit with Inter as the fallback face.
pub static FONTS: &[&[u8]] = &[OUTFIT, INTER];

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

/// The Tayvarn lockup from https://tayvarn.net/brand, drawn on its 416.08 × 89.39 view box.
/// The paths come from branding/tayvarn-wordmark.svg with its transforms baked in.
const TAYVARN_VIEW_W: f32 = 416.08;
const TAYVARN_VIEW_H: f32 = 89.39;
const TAYVARN_MARK_PATH: &str = "M28.0178 0.1011 L26.8205 0.7566 L26.602 0.9751 L26.0602 1.1935 L25.8417 1.412 L25.2999 1.6218 L24.5396 2.1636 L23.9978 2.3821 L23.7793 2.6005 L23.2375 2.819 L22.4772 3.3608 L20.4148 4.4445 L19.6545 4.9863 L18.3523 5.6417 L17.592 6.1836 L15.5296 7.2672 L14.7693 7.809 L13.4672 8.4645 L12.7069 9.0063 L11.4047 9.6617 L10.6444 10.2035 L8.582 11.2872 L7.8217 11.829 L6.5196 12.4845 L5.7593 13.0263 L4.6756 13.5681 L3.6969 14.2148 L1.9578 15.9539 L1.0926 17.256 L0.3323 19.1087 L0.3323 19.432 L0.1138 19.9739 L0.1138 20.5157 L0.0002 20.6206 L0.0002 50.1587 L0.1138 50.2636 L0.1138 50.8054 L0.3323 51.3472 L0.3323 51.6706 L1.0926 53.5233 L1.9578 54.8254 L3.6969 56.5645 L5.2175 57.5345 L6.3011 58.0763 L6.5196 58.2948 L7.8217 58.9502 L8.582 59.4921 L10.6444 60.5757 L11.4047 61.1175 L12.7069 61.773 L13.4672 62.3148 L14.7693 62.9702 L15.5296 63.5121 L17.592 64.5957 L18.3523 65.1375 L18.8942 65.356 L20.4148 66.3348 L20.9566 66.5445 L21.1751 66.763 L21.7169 66.9815 L21.9354 67.2 L22.4772 67.4184 L23.2375 67.9603 L23.7793 68.1787 L23.9978 68.3972 L24.5396 68.6157 L25.2999 69.1575 L25.8417 69.3673 L26.0602 69.5857 L26.602 69.8042 L27.3623 70.346 L28.2275 70.783 L28.3411 70.6781 L28.3411 50.8054 L28.446 50.7005 L28.446 50.3685 L29.2063 48.8478 L30.1851 47.8778 L31.3823 47.2224 L32.029 47.1175 L32.1426 47.0039 L33.873 47.0039 L33.9866 47.1175 L34.6333 47.2224 L35.5072 47.6593 L36.8093 48.8478 L37.456 50.0451 L37.5696 50.7005 L37.6745 50.8054 L37.6745 70.6781 L37.893 70.783 L38.1114 70.5645 L40.7157 69.1575 L41.476 68.6157 L42.7781 67.9603 L43.5384 67.4184 L45.6008 66.3348 L46.3611 65.793 L47.6633 65.1375 L48.4236 64.5957 L49.7257 63.9403 L51.2463 62.9702 L51.7881 62.7518 L53.3087 61.773 L53.8506 61.5545 L55.3712 60.5757 L55.913 60.3572 L56.1315 60.1475 L56.6733 59.929 L58.1939 58.9502 L58.7357 58.7318 L58.9542 58.5133 L59.496 58.2948 L60.2563 57.753 L61.34 57.2112 L62.3187 56.5645 L64.0578 54.8254 L64.923 53.5233 L65.6833 51.6706 L65.6833 51.3472 L65.9018 50.8054 L65.9018 50.2636 L66.0154 50.1587 L66.0154 20.6206 L65.9018 20.5157 L65.9018 19.9739 L65.7969 19.8603 L65.6833 19.1087 L64.923 17.256 L64.0578 15.9539 L62.3187 14.2148 L60.7981 13.2448 L59.7145 12.7029 L59.496 12.4845 L58.1939 11.829 L57.4336 11.2872 L55.3712 10.2035 L54.6109 9.6617 L53.3087 9.0063 L52.5484 8.4645 L51.2463 7.809 L50.486 7.2672 L48.4236 6.1836 L47.6633 5.6417 L47.1214 5.4233 L45.6008 4.4445 L45.059 4.2347 L44.8405 4.0163 L44.2987 3.7978 L42.7781 2.819 L42.2363 2.6005 L42.0178 2.3821 L41.476 2.1636 L40.7157 1.6218 L40.1739 1.412 L39.9554 1.1935 L39.4136 0.9751 L39.1951 0.7566 L37.7881 -0.0037 L37.6745 0.1011 L37.6745 19.9739 L37.5696 20.0787 L37.5696 20.4108 L36.8093 21.9314 L35.8305 22.9015 L34.6333 23.5569 L33.9866 23.6618 L33.873 23.7754 L32.1426 23.7754 L32.029 23.6618 L31.3823 23.5569 L30.5084 23.1199 L29.2063 21.9314 L28.5596 20.7342 L28.446 20.0787 L28.3411 19.9739 L28.3411 0.1011 L28.2275 -0.0037 Z";
const TAYVARN_LETTERS_PATH: &str = "M106.3371 70.39 V2.39 H117.3371 V70.39 Z M94.8371 32.39 V22.39 H128.8371 V32.39 Z M152.5371 71.39 Q146.0371 71.39 140.7871 68.09 Q135.5371 64.79 132.4871 59.14 Q129.4371 53.49 129.4371 46.49 Q129.4371 39.39 132.4871 33.74 Q135.5371 28.09 140.7871 24.74 Q146.0371 21.39 152.5371 21.39 Q158.0371 21.39 162.2871 23.74 Q166.5371 26.09 169.0371 30.19 Q171.5371 34.29 171.5371 39.49 V53.29 Q171.5371 58.49 169.0871 62.59 Q166.6371 66.69 162.3371 69.04 Q158.0371 71.39 152.5371 71.39 Z M154.3371 60.99 Q160.4371 60.99 164.1871 56.89 Q167.9371 52.79 167.9371 46.39 Q167.9371 42.09 166.2371 38.79 Q164.5371 35.49 161.4871 33.64 Q158.4371 31.79 154.3371 31.79 Q150.3371 31.79 147.2871 33.64 Q144.2371 35.49 142.4871 38.79 Q140.7371 42.09 140.7371 46.39 Q140.7371 50.69 142.4871 53.99 Q144.2371 57.29 147.2871 59.14 Q150.3371 60.99 154.3371 60.99 Z M167.2371 70.39 V57.49 L169.1371 45.79 L167.2371 34.19 V22.39 H178.2371 V70.39 Z M202.9371 70.89 L182.4371 22.39 H194.5371 L208.5371 57.99 H205.0371 L219.8371 22.39 H232.0371 L209.7371 70.89 Z M188.6371 90.39 L203.5371 59.69 L209.7371 70.89 L200.8371 90.39 Z M250.6371 70.39 L228.7371 22.39 H240.9371 L257.6371 61.49 H250.4371 L267.2371 22.39 H278.9371 L257.0371 70.39 Z M300.9371 71.39 Q294.4371 71.39 289.1871 68.09 Q283.9371 64.79 280.8871 59.14 Q277.8371 53.49 277.8371 46.49 Q277.8371 39.39 280.8871 33.74 Q283.9371 28.09 289.1871 24.74 Q294.4371 21.39 300.9371 21.39 Q306.4371 21.39 310.6871 23.74 Q314.9371 26.09 317.4371 30.19 Q319.9371 34.29 319.9371 39.49 V53.29 Q319.9371 58.49 317.4871 62.59 Q315.0371 66.69 310.7371 69.04 Q306.4371 71.39 300.9371 71.39 Z M302.7371 60.99 Q308.8371 60.99 312.5871 56.89 Q316.3371 52.79 316.3371 46.39 Q316.3371 42.09 314.6371 38.79 Q312.9371 35.49 309.8871 33.64 Q306.8371 31.79 302.7371 31.79 Q298.7371 31.79 295.6871 33.64 Q292.6371 35.49 290.8871 38.79 Q289.1371 42.09 289.1371 46.39 Q289.1371 50.69 290.8871 53.99 Q292.6371 57.29 295.6871 59.14 Q298.7371 60.99 302.7371 60.99 Z M315.6371 70.39 V57.49 L317.5371 45.79 L315.6371 34.19 V22.39 H326.6371 V70.39 Z M335.8371 70.39 V22.39 H346.8371 V70.39 Z M346.8371 43.69 L343.0371 41.79 Q343.0371 32.69 347.0871 27.04 Q351.1371 21.39 359.3371 21.39 Q362.9371 21.39 365.8371 22.69 Q368.7371 23.99 371.2371 26.89 L364.0371 34.29 Q362.7371 32.89 361.1371 32.29 Q359.5371 31.69 357.4371 31.69 Q352.8371 31.69 349.8371 34.59 Q346.8371 37.49 346.8371 43.69 Z M406.4371 70.39 V42.69 Q406.4371 37.89 403.3871 34.79 Q400.3371 31.69 395.5371 31.69 Q392.3371 31.69 389.8371 33.09 Q387.3371 34.49 385.9371 36.99 Q384.5371 39.49 384.5371 42.69 L380.2371 40.29 Q380.2371 34.79 382.6371 30.54 Q385.0371 26.29 389.2871 23.84 Q393.5371 21.39 398.8371 21.39 Q404.2371 21.39 408.4371 24.14 Q412.6371 26.89 415.0371 31.24 Q417.4371 35.59 417.4371 40.29 V70.39 Z M373.5371 70.39 V22.39 H384.5371 V70.39 Z";

fn tayvarn_ink(dark: bool) -> Color {
    if dark {
        Color::srgb(WHITE)
    } else {
        Color::srgb(TAYVARN_BLACK)
    }
}

fn tayvarn_shape(dark: bool) -> Shape {
    static SHAPES: [OnceLock<Shape>; 2] = [const { OnceLock::new() }; 2];
    SHAPES[dark as usize]
        .get_or_init(|| {
            let ink = tayvarn_ink(dark);
            Shape::new()
                .view_box(TAYVARN_VIEW_W, TAYVARN_VIEW_H)
                .fill_svg(TAYVARN_MARK_PATH, ink)
                .fill_svg(TAYVARN_LETTERS_PATH, ink)
        })
        .clone()
}

/// The official Tayvarn lockup at `height` points; white on dark grounds, black on light.
pub fn tayvarn_wordmark(height: f32, dark: bool) -> El {
    el().size(height * TAYVARN_VIEW_W / TAYVARN_VIEW_H, height)
        .shape(tayvarn_shape(dark))
        .key("tayvarn-wordmark")
        .role("img")
        .label("Tayvarn")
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
