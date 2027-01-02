//! The Framyne interface: a quiet dark-and-light desktop UI built with Rune.
//!
//! The brand module supplies Framyne's Outfit typography, palette and window-cursor mark; the
//! icon catalog comes from the theme crate and `rune-kit` supplies the buttons, fields, switches,
//! menus, spinner and toasts with their standard motion. The window is a collapsible sidebar on
//! the deep background beside a rounded, elevated main panel that holds the home launcher or the
//! active session.

use crate::app::{App, Session, SettingsPage, StarState, Status, UpdateStatus, connected_elapsed};
use crate::store::{HistoryEntry, LOGO_TONES, ZOOM_LEVELS};
use crate::timefmt;
use crate::update;
use framyne_theme::icons as theme_icons;
use rune::tok::motion;
use rune::{
    Align, Anim, Color, Cursor, Cx, El, Icon, Key, Orientation, Phase, PointerButton, ScrollSpec,
    Shadow, Spring, TextStyle, Transition, Tx, col, el, icon, row, rule, text,
};
use rune_kit::{
    Button, ButtonVariant, ColorPicker, ControlSize, Dialog, Field, Hsv, IconButton,
    IconButtonVariant, Kit, Menu, MenuItem, Select, SelectOption, Spinner, Switch, TextInput,
    Toast, ToastRegion,
};

pub const SIDEBAR_W: f32 = 240.0;
const SIDEBAR_SPRING: Spring = Spring::new(0.3, 0.0);
/// Sidebar padding on the inner column, shared by the header and the nav gutter.
const SIDEBAR_PAD: f32 = 12.0;
/// Vertical clearance kept below overlaid window controls (macOS traffic lights, caption
/// buttons) in window points: their 4 pt safe zone plus a little air.
const WINDOW_CONTROL_CLEARANCE: f32 = 26.0;
/// The taller of the sidebar header's children (the brand mark and wordmark).
const SIDEBAR_HEADER_CONTROL: f32 = 22.0;
/// Gap between overlaid leading window controls and the sidebar brand lockup.
const CONTROLS_BRAND_GAP: f32 = 8.0;
/// The widest leading control cluster that leaves room for the brand and toggle on one row.
const MAX_INLINE_CONTROLS: f32 = 84.0;

/// Where the sidebar header sits relative to overlaid window controls: at the top of the
/// sidebar, or sharing the titlebar band with leading controls that would otherwise push it
/// down.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum HeaderChrome {
    #[default]
    Below,
    /// Overlaid controls occupy `leading` points from the window's left edge.
    Beside(f32),
}

/// The home icon: a compact two-by-two grid.
static HOME_ICON: Icon = Icon {
    name: "home-grid",
    view: 16.0,
    body: r#"<path d="M2.5 2.5h4.2v4.2H2.5zm6.8 0h4.2v4.2H9.3zm-6.8 6.8h4.2v4.2H2.5zm6.8 0h4.2v4.2H9.3z" stroke="currentColor" stroke-linejoin="round"/>"#,
};

/// Dock-back icon: a window outline with an arrow returning into it, drawn in the same
/// outline style as the theme's icons.
static DOCK_ICON: Icon = Icon {
    name: "dock-window",
    view: 16.0,
    body: r#"<path d="M5.5 2.5H2.5v11h11v-3M13 3 8.5 7.5M12 7.5H8.5V4" stroke-linecap="round" stroke-linejoin="round" stroke="currentColor"/>"#,
};

pub use crate::brand::mark;

fn logo_hsv(rgb: u32) -> Hsv {
    Hsv::from_srgb8([
        ((rgb >> 16) & 0xff) as u8,
        ((rgb >> 8) & 0xff) as u8,
        (rgb & 0xff) as u8,
    ])
}

fn logo_rgb(hsv: Hsv) -> u32 {
    let [r, g, b] = hsv.to_srgb8();
    (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b)
}

fn letter_tile(label: &str, bg: Color, size: f32) -> El {
    let glyphs = label
        .chars()
        .filter(|c| !matches!(c, '\u{fe0f}' | '\u{fe0e}' | '\u{200d}'))
        .count()
        .max(1);
    let font = if glyphs > 1 {
        (size * 0.44).max(8.0)
    } else {
        (size * 0.62).max(9.0)
    };
    row()
        .size(size, size)
        .radius(size * 0.28)
        .fill(bg)
        .center()
        .child(
            text(label.to_string())
                .font(TextStyle::new(font, 650.0).lh(size))
                .color(Color::WHITE),
        )
}

fn dot(size: f32, color: Color) -> El {
    el().size(size, size).radius(size / 2.0).fill(color)
}

fn button<F>(
    k: &Kit,
    key: &str,
    label: &str,
    variant: ButtonVariant,
    size: ControlSize,
    on: F,
) -> El
where
    F: Fn(&mut App) + 'static,
{
    Button::new(label.to_string())
        .variant(variant)
        .control_size(size)
        .on_press(on)
        .build(k)
        .key(key)
}

fn icon_button<F>(
    k: &Kit,
    key: &str,
    glyph: &'static Icon,
    label: &str,
    variant: IconButtonVariant,
    size: ControlSize,
    on: F,
) -> El
where
    F: Fn(&mut App) + 'static,
{
    IconButton::new(glyph)
        .label(label.to_string())
        .variant(variant)
        .control_size(size)
        .on_press(on)
        .build(k)
        .key(key)
}

/// Status glyph for sessions that still need a visual cue. Connected sessions rely on their
/// title and header text, so they carry no extra dot.
fn status_mark(status: &Status, k: &Kit) -> Option<El> {
    let c = &k.c;
    match status {
        Status::Connected { .. } => None,
        Status::Connecting { .. } => Some(Spinner::new().size(12.0).color(c.icon_muted).build(k)),
        Status::NeedPassword { .. } => Some(dot(6.0, c.warning.fg)),
        Status::Failed { .. } => Some(icon(&theme_icons::CIRCLE_X, 13.0).color(c.danger.fg)),
    }
}

// ---- Root ----

/// The Rune kit and token set for the active colour scheme.
fn kit_for(s: &App) -> &'static Kit {
    crate::brand::kit(s.is_dark())
}

/// Applies the font-smoothing preference to every glyph in a window, including overlays.
fn with_font_smoothing(root: El, s: &App) -> El {
    root.font_smoothing(crate::brand::font_smoothing_mode(
        s.store.settings.font_smoothing,
    ))
}

/// Brand mark ink for the active scheme: white on dark grounds, Framyne blue on light.
fn brand_ink(dark: bool) -> Color {
    crate::brand::brand_ink(dark)
}

pub fn view(s: &App, cx: &mut Cx<App>) -> El {
    let k: &'static Kit = kit_for(s);
    let c = &k.c;
    cx.foreground(c.text_base);
    cx.focus_ring(2.0, 1.0, c.border_focus);
    // A pointing hand over every pressable control and row, a barred circle over disabled
    // ones; text fields keep their own I-beam cursor.
    cx.press_cursor(Cursor::Pointer);
    cx.disabled_cursor(Cursor::NotAllowed);
    // Appearance settings: interface zoom and the motion preference, applied for this commit.
    let zoom = (s.store.settings.zoom as f32 / 100.0).clamp(0.8, 1.5);
    cx.zoom(zoom);
    let reduced = match s.store.settings.reduce_motion.as_str() {
        "on" => true,
        "off" => false,
        _ => cx.system_reduced_motion(),
    };
    cx.reduced_motion(reduced);

    let mut overlays: Vec<El> = Vec::new();
    let mut toasts: Vec<El> = Vec::new();
    if let Some(msg) = &s.toast {
        toasts.push(
            Toast::new("framyne-toast", "Password not saved")
                .description(msg.clone())
                .icon(k, &theme_icons::CIRCLE_EXCLAMATION)
                .closable()
                .build(k),
        );
    }
    if s.star_toast_visible() {
        let (title, description, action) = match &s.star_state {
            StarState::Starring => (
                "Star Framyne on GitHub",
                "Starring Framyne on GitHub…".to_string(),
                None,
            ),
            StarState::Failed(detail) => (
                "Star Framyne on GitHub",
                format!("Couldn't star Framyne on GitHub: {detail}"),
                Some("Try again"),
            ),
            _ => (
                "Star Framyne on GitHub",
                "Framyne is free and open source under the MIT License. If it's useful to you, a star helps others find it.".to_string(),
                Some("Star on GitHub"),
            ),
        };
        let mut toast = Toast::new("framyne-star-toast", title)
            .description(description)
            .icon(k, &theme_icons::GITHUB)
            .on_close(|s: &mut App| s.dismiss_star_toast());
        if let Some(label) = action {
            toast = toast.action(k, label, true, |s: &mut App, _: &mut Tx| s.star_repo());
        }
        toasts.push(toast.build(k));
    }
    if !toasts.is_empty() {
        let mut region = ToastRegion::new();
        for toast in toasts {
            region = region.toast(toast);
        }
        overlays.push(region.build(k));
    }

    let top_tabs = s.top_bar_tabs();
    let side_right = s.store.settings.sidebar_side == "right";
    // macOS draws its traffic lights over the top-left of the content (and some Linux
    // compositors draw caption buttons over a corner); clear only the corner beneath them so
    // the brand, sidebar toggle and show-sidebar button stay off the controls without an empty
    // band across the whole top of the app. A revealed full-screen menu bar (`chrome.top`)
    // still spans the full width. Zero with a native frame and in normal full screen.
    let chrome = cx.chrome_insets();
    let controls_over_content = cx.titlebar_inset() > 0.0
        || (chrome.height == 0.0 && (chrome.leading > 0.0 || chrome.trailing > 0.0));
    let controls_clear = if controls_over_content {
        ((WINDOW_CONTROL_CLEARANCE / zoom).max(chrome.height) - chrome.top).max(0.0)
    } else {
        0.0
    };
    let controls_left = controls_clear > 0.0
        && (chrome.leading > 0.0 || (cx.titlebar_inset() > 0.0 && chrome.trailing == 0.0));
    let controls_right = controls_clear > 0.0 && chrome.trailing > 0.0;
    let sidebar_on_left = !side_right;
    let sidebar_clear = if top_tabs {
        0.0
    } else if (sidebar_on_left && controls_left) || (!sidebar_on_left && controls_right) {
        controls_clear
    } else {
        0.0
    };
    // An open sidebar on the same side keeps the main panel away from that corner.
    let shielded_left = !top_tabs && sidebar_on_left && s.sidebar_open;
    let shielded_right = !top_tabs && !sidebar_on_left && s.sidebar_open;
    let panel_clear = if !top_tabs
        && ((controls_left && !shielded_left) || (controls_right && !shielded_right))
    {
        controls_clear
    } else {
        0.0
    };
    // On the leading sidebar, share the titlebar row with the controls when there is room so
    // the brand sits beside the traffic lights instead of stacking beneath them. Narrow or
    // trailing control clusters keep the header below them instead.
    let leading_controls = if controls_left {
        (chrome.leading.max(cx.titlebar_inset()) / zoom).max(0.0)
    } else {
        0.0
    };
    let header_chrome = if sidebar_on_left
        && controls_clear > 0.0
        && leading_controls > 0.0
        && leading_controls <= MAX_INLINE_CONTROLS
    {
        HeaderChrome::Beside(leading_controls)
    } else {
        HeaderChrome::Below
    };

    let panel = main_panel(s, k, &mut overlays, panel_clear, top_tabs);
    rename_dialog(s, k, &mut overlays);
    edit_logo_dialog(s, k, &mut overlays);
    let base = if top_tabs {
        let bar_left = if controls_left {
            leading_controls + CONTROLS_BRAND_GAP
        } else {
            0.0
        };
        let bar_right = if controls_right {
            (chrome.trailing / zoom).max(0.0) + CONTROLS_BRAND_GAP
        } else {
            0.0
        };
        col()
            .key("window")
            .w_full()
            .h_full()
            .fill(c.bg_deep)
            .child(top_bar(s, k, &mut overlays, bar_left, bar_right))
            .child(panel)
    } else {
        let mut base = row().key("window").w_full().h_full().fill(c.bg_deep);
        let side = sidebar(s, k, &mut overlays, sidebar_clear, header_chrome);
        if side_right {
            base = base.child(panel).child(side);
        } else {
            base = base.child(side).child(panel);
        }
        if !s.sidebar_open {
            let floating_top = if sidebar_clear > 0.0 {
                sidebar_clear
            } else {
                16.0
            };
            let wrap = el().key("open-sidebar-wrap").pin(
                if side_right { None } else { Some(10.0) },
                Some(floating_top),
                if side_right { Some(10.0) } else { None },
                None,
            );
            base = base.child(wrap.child(icon_button(
                k,
                "open-sidebar",
                &theme_icons::SIDEBAR,
                "Show sidebar",
                IconButtonVariant::GhostMuted,
                ControlSize::Small,
                |s| s.set_sidebar_open(true),
            )));
        }
        base
    };
    let mut shell = col().key("shell").w_full().h_full().fill(c.bg_deep);
    if chrome.top > 0.0 {
        shell = shell.pt(chrome.top);
    }
    with_font_smoothing(
        rune_kit::root(
            shell.child(base).key("root").on_key_preview(global_key),
            overlays,
        ),
        s,
    )
}

/// Window-level shortcuts, checked before the focused control sees the key. The primary
/// modifier is ⌘ on macOS and Ctrl elsewhere (`Mods::cmd`).
pub fn global_key(s: &mut App, ev: &rune::KeyEvent, _tx: &mut Tx) -> bool {
    shortcut_action(s, ev)
}

fn shortcut_action(s: &mut App, ev: &rune::KeyEvent) -> bool {
    let primary = ev.mods.cmd;
    // A modal dialog owns the keyboard while open; only Escape dismisses it here so window
    // shortcuts cannot fire behind it.
    if s.edit_logo.is_some() {
        if matches!(ev.key, Key::Escape) {
            s.close_edit_logo();
            return true;
        }
        return false;
    }
    if s.rename.is_some() {
        if matches!(ev.key, Key::Escape) {
            s.close_rename();
            return true;
        }
        return false;
    }
    match &ev.key {
        Key::Command('n') if primary => {
            s.new_connection();
            true
        }
        Key::Command(',') if primary => {
            s.open_settings(SettingsPage::General);
            true
        }
        Key::Command('+') | Key::Command('=') if primary => {
            s.zoom_in();
            true
        }
        Key::Command('-') | Key::Command('_') if primary => {
            s.zoom_out();
            true
        }
        Key::Command('0') if primary => {
            s.reset_zoom();
            true
        }
        Key::Command('w') if primary && !s.settings_open && s.active.is_some() => {
            s.close_active();
            true
        }
        Key::Escape if s.settings_open && s.select_open() => {
            s.close_selects();
            true
        }
        Key::Escape if s.settings_open => {
            if !s.settings_search.text.is_empty() {
                s.settings_search = rune::TextEdit::new("");
            } else {
                s.close_settings();
            }
            true
        }
        _ => false,
    }
}

// ---- Top bar tabs ----

/// Height of the top bar that carries the brand, navigation and open session tabs.
const TOP_BAR_H: f32 = 52.0;
/// Height of the track that groups the open session tabs.
const TOP_BAR_TRACK_H: f32 = 36.0;
const TOP_BAR_TRACK_COMPACT_H: f32 = 32.0;

fn top_nav_item<F>(
    k: &Kit,
    key: &str,
    glyph: &'static Icon,
    label: &str,
    pressed: bool,
    on: F,
) -> El
where
    F: Fn(&mut App) + 'static,
{
    let c = &k.c;
    let ink = if pressed { c.text_base } else { c.icon_muted };
    row()
        .key(key)
        .role("button")
        .label(label.to_string())
        .h(30.0)
        .px(9.0)
        .gap(6.0)
        .center_y()
        .radius(7.0)
        .fill(if pressed {
            c.pressed
        } else {
            Color::TRANSPARENT
        })
        .hover(if pressed { Color::TRANSPARENT } else { c.hover })
        .press(if pressed {
            Color::TRANSPARENT
        } else {
            c.pressed
        })
        .hover_motion(motion::INSTANT, motion::INSTANT)
        .focusable(true)
        .focus_ring(2.0, 1.0, c.border_focus)
        .on_press(on)
        .child(icon(glyph, 16.0).color(ink))
        .child(
            text(label.to_string())
                .font(TextStyle::new(13.0, 460.0).lh(16.0))
                .color(if pressed { c.text_base } else { c.text_muted }),
        )
}

fn top_session_tab(s: &App, k: &Kit, sess: &Session, selected: bool) -> El {
    let c = &k.c;
    let id = sess.id;
    let logo = s.store.logo_for(&sess.title, &sess.url);
    let compact = s.store.settings.compact_rows;
    let tab_h = if compact { 26.0 } else { 30.0 };
    let avatar_size = if compact { 14.0 } else { 16.0 };
    let mut open_area = row()
        .key(format!("top-tab-open-{id}"))
        .role("tab")
        .label(format!("Show {}", sess.title))
        .h_full()
        .pl(if compact { 6.0 } else { 8.0 })
        .pr(4.0)
        .gap(if compact { 5.0 } else { 6.0 })
        .center_y()
        .radius(6.0)
        .fill(if selected {
            c.pressed
        } else {
            Color::TRANSPARENT
        })
        .border(
            1.0,
            if selected {
                c.border_muted
            } else {
                Color::TRANSPARENT
            },
        )
        .hover(if selected {
            Color::TRANSPARENT
        } else {
            c.hover
        })
        .press(c.pressed)
        .hover_motion(motion::INSTANT, motion::INSTANT)
        .focusable(true)
        .focus_ring(2.0, 1.0, c.border_focus)
        .on_press(move |s: &mut App| s.select_session(id));
    open_area = open_area.child(
        letter_tile(&logo.label, Color::srgb(logo.color), avatar_size)
            .key(format!("top-tab-avatar-{id}")),
    );
    open_area = open_area.child(
        text(sess.title.clone())
            .font(if compact {
                TextStyle::new(12.5, 440.0).lh(16.0)
            } else {
                TextStyle::new(13.0, 450.0).lh(18.0)
            })
            .color(if selected { c.text_base } else { c.text_muted })
            .max_w(150.0)
            .truncate(),
    );
    if sess.popped {
        open_area = open_area.child(
            icon(&theme_icons::OUTLINE_SQUARE_ARROW, 12.0)
                .color(c.icon_muted)
                .a11y_hidden(),
        );
    }
    if let Some(mark) = status_mark(&sess.status, k) {
        open_area = open_area.child(mark.key(format!("top-tab-status-{id}")));
    }
    let close = icon_button(
        k,
        &format!("top-tab-close-{id}"),
        &theme_icons::CLOSE,
        &format!("Close {}", sess.title),
        IconButtonVariant::GhostMuted,
        ControlSize::Mini,
        move |s| s.close_session(id),
    );
    row()
        .key(format!("top-tab-{id}"))
        .h(tab_h)
        .gap(2.0)
        .center_y()
        .child(open_area)
        .child(close)
}

fn top_bar(s: &App, k: &Kit, _overlays: &mut Vec<El>, left_inset: f32, right_inset: f32) -> El {
    let c = &k.c;
    let compact = s.store.settings.compact_rows;
    let track_h = if compact {
        TOP_BAR_TRACK_COMPACT_H
    } else {
        TOP_BAR_TRACK_H
    };
    let brand = row()
        .key("brand")
        .gap(6.0)
        .center_y()
        .pl(4.0)
        .child(mark(22.0, brand_ink(s.is_dark())))
        .child(
            text("Framyne")
                .font(TextStyle::new(18.0, 500.0).lh(22.0).tracking(-0.45))
                .color(c.text_base),
        );
    let tabs = if s.sessions.is_empty() {
        row()
            .key("top-bar-tabs")
            .role("tablist")
            .label("Open sessions")
            .orientation(Orientation::Horizontal)
            .grow(1.0)
            .shrink()
            .min_w(0.0)
            .h(track_h)
            .gap(6.0)
            .radius(9.0)
            .fill(c.bg_base)
            .border(1.0, c.border_muted)
            .clip_soft(9.0)
            .center()
            .child(icon(&theme_icons::TERMINAL, 14.0).color(c.icon_faint))
            .child(text("No open sessions").font(k.ty.ui).color(c.text_faint))
    } else {
        let mut tabs = row()
            .key("top-bar-tabs")
            .role("tablist")
            .label("Open sessions")
            .orientation(Orientation::Horizontal)
            .grow(1.0)
            .shrink()
            .min_w(0.0)
            .h(track_h)
            .px(3.0)
            .gap(2.0)
            .center_y()
            .radius(9.0)
            .fill(c.bg_base)
            .border(1.0, c.border_muted)
            .clip_soft(9.0)
            .scroll_x();
        for sess in &s.sessions {
            tabs = tabs.child(top_session_tab(s, k, sess, Some(sess.id) == s.active));
        }
        tabs
    };
    let home_active = s.active.is_none() && !s.settings_open;
    row()
        .key("top-bar")
        .role("navigation")
        .label("Main")
        .w_full()
        .h(TOP_BAR_H)
        .pl(left_inset + 12.0)
        .pr(right_inset + 12.0)
        .gap(10.0)
        .center_y()
        .fill(c.bg_deep)
        .border_sides([0.0, 0.0, 1.0, 0.0], c.border_muted)
        .child(brand)
        .child(el().size(1.0, 18.0).fill(c.border_muted))
        .child(top_nav_item(
            k,
            "home",
            &HOME_ICON,
            "Home",
            home_active,
            |s| s.go_home(),
        ))
        .child(tabs)
        .child(
            row()
                .key("top-bar-actions")
                .gap(4.0)
                .center_y()
                .child(top_nav_item(
                    k,
                    "top-new-connection",
                    &theme_icons::PLUS,
                    "New connection",
                    false,
                    |s| s.new_connection(),
                ))
                .child(top_nav_item(
                    k,
                    "settings",
                    &theme_icons::SETTINGS_GEAR,
                    "Settings",
                    s.settings_open,
                    |s| s.open_settings(SettingsPage::General),
                )),
        )
}

// ---- Sidebar ----

fn nav_row<F>(
    k: &Kit,
    key: &str,
    glyph: &'static Icon,
    label: &str,
    pressed: bool,
    compact: bool,
    on: F,
) -> El
where
    F: Fn(&mut App) + 'static,
{
    let c = &k.c;
    let ink = if pressed { c.text_base } else { c.icon_muted };
    row()
        .key(key)
        .role("button")
        .label(label.to_string())
        .h(if compact { 24.0 } else { 32.0 })
        .w_full()
        .px(if compact { 6.0 } else { 8.0 })
        .gap(if compact { 6.0 } else { 8.0 })
        .center_y()
        .radius(6.0)
        .fill(if pressed {
            c.pressed
        } else {
            Color::TRANSPARENT
        })
        .hover(if pressed { Color::TRANSPARENT } else { c.hover })
        .press(if pressed {
            Color::TRANSPARENT
        } else {
            c.pressed
        })
        .hover_motion(motion::INSTANT, motion::INSTANT)
        .focusable(true)
        .focus_ring(2.0, 1.0, c.border_focus)
        .on_press(on)
        .child(icon(glyph, if compact { 14.0 } else { 16.0 }).color(ink))
        .child(
            text(label.to_string())
                .font(if compact {
                    TextStyle::new(12.5, 440.0).lh(16.0)
                } else {
                    TextStyle::new(13.0, 440.0).lh(16.0)
                })
                .color(if pressed { c.text_base } else { c.text_muted }),
        )
}

fn section_label(k: &Kit, label: &str, count: usize, compact: bool) -> El {
    let c = &k.c;
    row()
        .w_full()
        .h(if compact { 20.0 } else { 28.0 })
        .pt(if compact { 6.0 } else { 12.0 })
        .px(if compact { 6.0 } else { 8.0 })
        .center_y()
        .justify_between()
        .child(
            text(label.to_string())
                .font(if compact {
                    k.ty.small_medium.lh(14.0)
                } else {
                    k.ty.small_medium.lh(16.0)
                })
                .color(c.text_faint),
        )
        .child(
            text(format!("{count}"))
                .font(if compact {
                    k.ty.small.lh(14.0)
                } else {
                    k.ty.small.lh(16.0)
                })
                .color(c.text_faint),
        )
}

fn sidebar_empty(k: &Kit, msg: &str, compact: bool) -> El {
    let c = &k.c;
    row()
        .w_full()
        .px(if compact { 6.0 } else { 8.0 })
        .py(if compact { 2.0 } else { 4.0 })
        .child(
            text(msg.to_string())
                .font(k.ty.small.lh(if compact { 14.0 } else { 16.0 }))
                .color(c.text_faint),
        )
}

fn session_sidebar_row(s: &App, k: &Kit, sess: &Session, selected: bool) -> El {
    let c = &k.c;
    let id = sess.id;
    let logo = s.store.logo_for(&sess.title, &sess.url);
    let st = &s.store.settings;
    let compact = st.compact_rows;
    let row_h = if compact { 24.0 } else { 32.0 };
    let mut open_area = row()
        .key(format!("session-open-{id}"))
        .role("button")
        .label(format!("Show {}", sess.title))
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .h_full()
        .pl(if compact { 6.0 } else { 8.0 })
        .pr(4.0)
        .gap(if compact { 6.0 } else { 8.0 })
        .center_y()
        .radius(6.0)
        .fill(if selected {
            c.pressed
        } else {
            Color::TRANSPARENT
        })
        .hover(if selected {
            Color::TRANSPARENT
        } else {
            c.hover
        })
        .press(c.pressed)
        .hover_motion(motion::INSTANT, motion::INSTANT)
        .focusable(true)
        .focus_ring(2.0, 1.0, c.border_focus)
        .on_press(move |s: &mut App| s.select_session(id));
    if !compact || st.compact_show_avatars {
        open_area = open_area.child(
            letter_tile(
                &logo.label,
                Color::srgb(logo.color),
                if compact { 14.0 } else { 18.0 },
            )
            .key(format!("session-avatar-{id}")),
        );
    }
    let open_area = open_area.child(
        text(sess.title.clone())
            .font(if compact {
                TextStyle::new(12.5, 440.0).lh(16.0)
            } else {
                TextStyle::new(13.0, 440.0).lh(18.0)
            })
            .color(if selected { c.text_base } else { c.text_muted })
            .grow(1.0)
            .shrink()
            .min_w(0.0)
            .truncate(),
    );
    let open_area = if sess.popped {
        open_area.child(
            icon(&theme_icons::OUTLINE_SQUARE_ARROW, 12.0)
                .color(c.icon_muted)
                .a11y_hidden(),
        )
    } else {
        open_area
    };
    let open_area = if let Some(mark) = status_mark(&sess.status, k) {
        open_area.child(mark.key(format!("session-status-{id}")))
    } else {
        open_area
    };
    let close = icon_button(
        k,
        &format!("session-close-{id}"),
        &theme_icons::CLOSE,
        &format!("Close {}", sess.title),
        IconButtonVariant::GhostMuted,
        ControlSize::Mini,
        move |s| s.close_session(id),
    );
    row()
        .key(format!("session-chip-{id}"))
        .w_full()
        .h(row_h)
        .gap(4.0)
        .center_y()
        .child(open_area)
        .child(close)
}

fn saved_sidebar_row(
    s: &App,
    k: &Kit,
    index: usize,
    name: &str,
    url: &str,
    overlays: &mut Vec<El>,
) -> El {
    let c = &k.c;
    let logo = s.store.logo_for(name, url);
    let st = &s.store.settings;
    let compact = st.compact_rows;
    let row_h = if compact { 24.0 } else { 32.0 };
    let mut open_area = row()
        .key(format!("saved-open-{index}"))
        .role("button")
        .label(format!("Connect to {name}"))
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .h(row_h)
        .pl(if compact { 6.0 } else { 8.0 })
        .pr(4.0)
        .gap(if compact { 6.0 } else { 8.0 })
        .center_y()
        .radius(6.0)
        .hover(c.hover)
        .press(c.pressed)
        .hover_motion(motion::INSTANT, motion::INSTANT)
        .focusable(true)
        .focus_ring(2.0, 1.0, c.border_focus)
        .on_press(move |s: &mut App| s.connect_saved(index));
    if !compact || st.compact_show_avatars {
        open_area = open_area.child(
            letter_tile(
                &logo.label,
                Color::srgb(logo.color),
                if compact { 14.0 } else { 18.0 },
            )
            .key(format!("saved-avatar-{index}")),
        );
    }
    let open_area = open_area.child(
        text(name.to_string())
            .font(if compact {
                TextStyle::new(12.5, 440.0).lh(16.0)
            } else {
                TextStyle::new(13.0, 440.0).lh(18.0)
            })
            .color(c.text_muted)
            .grow(1.0)
            .shrink()
            .min_w(0.0)
            .truncate(),
    );
    // Deleting a saved connection and connecting to it live behind a three-dot menu.
    let trigger = IconButton::new(&theme_icons::OUTLINE_DOTS)
        .label(format!("Options for {name}"))
        .variant(IconButtonVariant::GhostMuted)
        .control_size(ControlSize::Mini)
        .on_press(move |s: &mut App| {
            s.saved_menu = if s.saved_menu == Some(index) {
                None
            } else {
                Some(index)
            };
        })
        .build(k);
    let menu_key = format!("saved-menu-{index}");
    let connected = s.is_connected_to_url(url);
    let connect_item = MenuItem::new(if connected { "Disconnect" } else { "Connect" })
        .key(format!("saved-menu-connect-{index}"))
        .icon(if connected {
            &theme_icons::CLOSE
        } else {
            &theme_icons::ENTER
        })
        .on_select(move |s: &mut App| {
            if connected {
                s.disconnect_saved(index);
            } else {
                s.connect_saved(index);
            }
        });
    let rename_item = MenuItem::new("Rename")
        .key(format!("saved-menu-rename-{index}"))
        .icon(&theme_icons::EDIT)
        .on_select(move |s: &mut App| s.open_rename(index));
    let edit_item = MenuItem::new("Edit")
        .key(format!("saved-menu-edit-{index}"))
        .icon(&theme_icons::EDIT)
        .on_select(move |s: &mut App| s.open_edit_logo(index));
    let delete_item = MenuItem::new("Delete")
        .key(format!("saved-menu-delete-{index}"))
        .icon(&theme_icons::TRASH)
        .danger(true)
        .on_select(move |s: &mut App| s.remove_saved(index));
    let more = Menu::new(menu_key)
        .label(format!("{name} options"))
        .trigger(trigger)
        .open(s.saved_menu == Some(index))
        .min_width(140.0)
        .on_close(|s: &mut App| s.saved_menu = None)
        .item(connect_item)
        .item(rename_item)
        .item(edit_item)
        .separator()
        .item(delete_item)
        .build(k, overlays);
    row()
        .key(format!("saved-{index}"))
        .w_full()
        .h(row_h)
        .gap(4.0)
        .center_y()
        .child(open_area)
        .child(more)
}

fn rename_dialog(s: &App, k: &Kit, overlays: &mut Vec<El>) {
    let Some(dialog) = &s.rename else {
        return;
    };
    let input = TextInput::new(&dialog.name)
        .label("Name")
        .placeholder("Connection name")
        .width(None)
        .autofocus()
        .select_all_on_focus(true)
        .invalid(!dialog.error.is_empty())
        .on_edit(|s: &mut App| {
            let d = s.rename.as_mut().expect("rename dialog");
            if !d.name.text.trim().is_empty() {
                d.error.clear();
            }
            &mut d.name
        })
        .on_submit(|s: &mut App, tx: &mut Tx| {
            s.submit_rename();
            tx.request_poll();
        })
        .build(k)
        .key("rename-name");
    let field = Field::new()
        .label("Name")
        .control(input)
        .error(dialog.error.clone())
        .build(k);
    let footer = row()
        .gap(8.0)
        .child(button(
            k,
            "rename-cancel",
            "Cancel",
            ButtonVariant::Neutral,
            ControlSize::Regular,
            |s| s.close_rename(),
        ))
        .child(button(
            k,
            "rename-submit",
            "Rename",
            ButtonVariant::Submit,
            ControlSize::Regular,
            |s| s.submit_rename(),
        ));
    Dialog::new("rename", "Rename connection")
        .description("Change the name shown for this saved connection.")
        .open(true)
        .width(400.0)
        .fit()
        .body_padded(true)
        .focus_return(format!("saved-menu-{}-trigger", dialog.index))
        .on_close(|s: &mut App| s.close_rename())
        .child(field)
        .footer(footer)
        .build(k, overlays);
}

fn edit_logo_dialog(s: &App, k: &Kit, overlays: &mut Vec<El>) {
    let Some(dialog) = &s.edit_logo else {
        return;
    };
    let Some(conn) = s.store.connections.get(dialog.index) else {
        return;
    };
    let c = &k.c;
    let default_label = crate::store::default_logo_label(&conn.name);
    let label = crate::store::normalize_logo_icon(&dialog.icon.text)
        .unwrap_or_else(|| default_label.clone());
    let color = dialog.color & 0x00ff_ffff;
    let preview = row()
        .key("edit-logo-preview-row")
        .w_full()
        .gap(12.0)
        .center_y()
        .child(letter_tile(&label, Color::srgb(color), 44.0).key("edit-logo-preview"))
        .child(
            col()
                .gap(2.0)
                .child(
                    text(conn.name.clone())
                        .font(TextStyle::new(13.0, 500.0).lh(20.0))
                        .color(c.text_base),
                )
                .child(
                    text(format!("#{color:06x}"))
                        .key("edit-logo-hex")
                        .font(k.ty.mono)
                        .color(c.text_muted),
                ),
        );
    let input = TextInput::new(&dialog.icon)
        .label("Icon")
        .placeholder(default_label)
        .max_len(2)
        .width(None)
        .autofocus()
        .select_all_on_focus(true)
        .on_edit(|s: &mut App| &mut s.edit_logo.as_mut().expect("edit logo dialog").icon)
        .on_submit(|s: &mut App, tx: &mut Tx| {
            s.submit_edit_logo();
            tx.request_poll();
        })
        .build(k)
        .key("edit-logo-icon");
    let icon_field = Field::new()
        .label("Icon")
        .suffix("One or two characters or an emoji. Leave empty to use the first letter.")
        .control(input)
        .build(k);
    let swatches: Vec<Hsv> = LOGO_TONES.iter().map(|&rgb| logo_hsv(rgb)).collect();
    let picker = ColorPicker::new(logo_hsv(color))
        .label("Color")
        .size(320.0, 126.0)
        .swatches(swatches)
        .on_change(|s: &mut App, hsv: Hsv, _tx: &mut Tx| {
            if let Some(dialog) = s.edit_logo.as_mut() {
                dialog.color = logo_rgb(hsv);
            }
        })
        .build(k)
        .key("edit-logo-color");
    let body = col()
        .w_full()
        .gap(16.0)
        .child(preview)
        .child(icon_field)
        .child(picker);
    let footer = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(button(
            k,
            "edit-logo-reset",
            "Reset",
            ButtonVariant::Ghost,
            ControlSize::Regular,
            |s| s.reset_edit_logo(),
        ))
        .child(el().grow(1.0))
        .child(button(
            k,
            "edit-logo-cancel",
            "Cancel",
            ButtonVariant::Neutral,
            ControlSize::Regular,
            |s| s.close_edit_logo(),
        ))
        .child(button(
            k,
            "edit-logo-save",
            "Save",
            ButtonVariant::Submit,
            ControlSize::Regular,
            |s| s.submit_edit_logo(),
        ));
    Dialog::new("edit-logo", "Edit logo")
        .description("Choose the icon and colour shown for this connection.")
        .open(true)
        .width(420.0)
        .fit()
        .body_padded(true)
        .focus_return(format!("saved-menu-{}-trigger", dialog.index))
        .on_close(|s: &mut App| s.close_edit_logo())
        .child(body)
        .footer(footer)
        .build(k, overlays);
}

fn sidebar(s: &App, k: &Kit, overlays: &mut Vec<El>, top_clear: f32, chrome: HeaderChrome) -> El {
    let c = &k.c;
    let open = s.sidebar_open;
    let compact = s.store.settings.compact_rows;
    // With leading controls beside it the header shares their 30 pt titlebar row instead of
    // stacking below them. Otherwise keep the whole header row's controls below overlaid
    // window controls; the brand is 22 pt and the small toggle is 20 pt, so centre them so the
    // taller one clears `top_clear`.
    let beside = matches!(chrome, HeaderChrome::Beside(_));
    let header_h: f32 = if beside {
        if compact { 26.0 } else { 30.0 }
    } else if compact {
        30.0
    } else {
        36.0
    };
    let base_pt: f32 = if compact { 6.0 } else { 8.0 };
    let pt = if beside {
        0.0
    } else if top_clear > 0.0 {
        base_pt.max(top_clear + SIDEBAR_HEADER_CONTROL / 2.0 - header_h / 2.0)
    } else {
        base_pt
    };
    let header_pl = match chrome {
        HeaderChrome::Beside(leading) => (leading + CONTROLS_BRAND_GAP - SIDEBAR_PAD).max(8.0),
        HeaderChrome::Below => 8.0,
    };

    let header = row()
        .key("sidebar-header")
        .w_full()
        .h(header_h)
        .pl(header_pl)
        .pr(0.0)
        .center_y()
        .justify_between()
        .child(
            row()
                .key("brand")
                .gap(6.0)
                .center_y()
                .child(mark(22.0, brand_ink(s.is_dark())))
                .child(
                    text("Framyne")
                        .font(TextStyle::new(18.0, 500.0).lh(22.0).tracking(-0.45))
                        .color(c.text_base),
                ),
        )
        .child(icon_button(
            k,
            "close-sidebar",
            &theme_icons::SIDEBAR_ACTIVE,
            "Hide sidebar",
            IconButtonVariant::GhostMuted,
            ControlSize::Small,
            |s| s.set_sidebar_open(false),
        ));

    let mut lists = col()
        .key("sidebar-lists")
        .w_full()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .gap(if compact { 1.0 } else { 2.0 });
    lists = lists.child(section_label(k, "Sessions", s.sessions.len(), compact));
    if s.sessions.is_empty() {
        lists = lists.child(sidebar_empty(k, "No open sessions", compact));
    } else {
        for sess in &s.sessions {
            lists = lists.child(session_sidebar_row(s, k, sess, Some(sess.id) == s.active));
        }
    }
    lists = lists.child(el().h(if compact { 4.0 } else { 8.0 }));
    lists = lists.child(section_label(
        k,
        "Saved",
        s.store.connections.len(),
        compact,
    ));
    if s.store.connections.is_empty() {
        lists = lists.child(sidebar_empty(k, "No saved connections", compact));
    } else {
        for (i, conn) in s.store.connections.iter().enumerate() {
            lists = lists.child(saved_sidebar_row(s, k, i, &conn.name, &conn.url, overlays));
        }
    }

    let foot = row()
        .key("sidebar-foot")
        .w_full()
        .h(if compact { 24.0 } else { 28.0 })
        .px(8.0)
        .center_y()
        .justify_between()
        .child(
            text("Made by Tayvarn")
                .key("made-by-tayvarn")
                .font(k.ty.small.lh(16.0))
                .color(c.text_faint),
        )
        .child(
            text(format!("v{}", update::current_version()))
                .font(k.ty.small.lh(16.0))
                .color(c.text_faint),
        );

    let inner = col()
        .key("sidebar-inner")
        .w(SIDEBAR_W)
        .h_full()
        .pl(SIDEBAR_PAD)
        .pr(SIDEBAR_PAD)
        .pt(pt)
        .pb(if compact { 8.0 } else { 12.0 })
        .gap(2.0)
        .child(header)
        .child(el().h(if compact { 4.0 } else { 8.0 }))
        .child(nav_row(
            k,
            "home",
            &HOME_ICON,
            "Home",
            s.active.is_none() && !s.settings_open,
            compact,
            |s| s.go_home(),
        ))
        .child(el().h(if compact { 8.0 } else { 12.0 }))
        .child(lists.scroll(ScrollSpec {
            stick_bottom: false,
        }))
        .child(el().h(if compact { 4.0 } else { 6.0 }))
        .child(nav_row(
            k,
            "settings",
            &theme_icons::SETTINGS_GEAR,
            "Settings",
            s.settings_open,
            compact,
            |s| s.open_settings(SettingsPage::General),
        ))
        .child(el().h(if compact { 2.0 } else { 4.0 }))
        .child(foot);

    el().key("sidebar")
        .role("navigation")
        .h_full()
        .w(if open { SIDEBAR_W } else { 0.0 })
        .shrink()
        .motion(SIDEBAR_SPRING)
        .clip_soft(0.0)
        .fill(c.bg_deep)
        .child(inner)
}

// ---- Main panel ----

fn main_panel(s: &App, k: &Kit, overlays: &mut Vec<El>, top_clear: f32, top_tabs: bool) -> El {
    let c = &k.c;
    let mut panel = col()
        .key("panel")
        .role("main")
        .w_full()
        .h_full()
        .fill(c.bg_base)
        .radius(10.0)
        .clip_soft(0.0);
    for shadow in k.elevation.raised.iter().rev() {
        panel = panel.box_shadow(*shadow);
    }
    let body = if s.settings_open {
        settings_view(s, k, overlays)
    } else if let Some(sess) = s.active_session() {
        session_view(s, k, sess)
    } else {
        home_view(s, k, overlays)
    };
    if top_tabs {
        return el()
            .key("panel-wrap")
            .w_full()
            .grow(1.0)
            .shrink()
            .min_h(0.0)
            .pt(8.0)
            .pb(8.0)
            .pl(8.0)
            .pr(8.0)
            .motion(SIDEBAR_SPRING)
            .child(panel.child(body.key("panel-body")));
    }
    let side_right = s.store.settings.sidebar_side == "right";
    // A closed sidebar leaves room on its side for the floating "show sidebar" control.
    let (left, right) = match (side_right, s.sidebar_open) {
        (false, true) => (16.0, 8.0),
        (false, false) => (46.0, 8.0),
        (true, true) => (8.0, 16.0),
        (true, false) => (8.0, 46.0),
    };
    // When window controls overlay this side of the panel, keep the whole inset card — surface
    // and rounded corner included — below them. Otherwise the panel uses its regular 8 pt top
    // inset.
    let top = if top_clear > 0.0 {
        8.0_f32.max(top_clear)
    } else {
        8.0
    };
    el().key("panel-wrap")
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .h_full()
        .pt(top)
        .pb(8.0)
        .pl(left)
        .pr(right)
        .motion(SIDEBAR_SPRING)
        .child(panel.child(body.key("panel-body")))
}

fn group_of(now: u64, at: u64) -> usize {
    let age = now.saturating_sub(at);
    if age < 86_400 {
        0
    } else if age < 172_800 {
        1
    } else {
        2
    }
}

fn home_view(s: &App, k: &Kit, overlays: &mut Vec<El>) -> El {
    let c = &k.c;
    let mut content = col().w_full().max_w(760.0).px(24.0).pt(24.0).pb(48.0);

    // New connection.
    let url_input = TextInput::new(&s.form.url)
        .placeholder("vnc://host:5900")
        .leading_icon(&theme_icons::TERMINAL)
        .width(None)
        .height(36.0)
        .text_style(TextStyle::new(14.0, 440.0).lh(20.0))
        .invalid(!s.form.error.is_empty())
        .on_edit(|s: &mut App| {
            if s.form.url.text != s.form.error_for {
                s.form.error.clear();
            }
            &mut s.form.url
        })
        .on_submit(|s: &mut App, tx: &mut Tx| {
            s.submit_form();
            tx.request_poll();
        })
        .build(k)
        .key("url");
    let connect = Button::new("Connect")
        .variant(ButtonVariant::Submit)
        .control_size(ControlSize::ExtraLarge)
        .on_press(|s: &mut App, tx: &mut Tx| {
            s.submit_form();
            tx.request_poll();
        })
        .build(k)
        .key("connect");
    let message = if s.form.error.is_empty() {
        row().w_full().child(
            text("Press Enter to connect. Port 5900 is used when none is given.")
                .font(k.ty.small.lh(16.0))
                .color(c.text_faint),
        )
    } else {
        row()
            .key("form-error")
            .w_full()
            .gap(8.0)
            .center_y()
            .child(icon(&theme_icons::CIRCLE_EXCLAMATION, 14.0).color(c.danger.fg))
            .child(text(s.form.error.clone()).font(k.ty.ui).color(c.danger.fg))
    };
    let name_input = TextInput::new(&s.form.name)
        .placeholder("Name (optional)")
        .width(None)
        .on_edit(|s: &mut App| &mut s.form.name)
        .build(k)
        .key("name");
    let pass_input = TextInput::new(&s.form.password)
        .placeholder("Password (optional)")
        .secure()
        .width(None)
        .on_edit(|s: &mut App| {
            if s.form.url.text != s.form.error_for {
                s.form.error.clear();
            }
            &mut s.form.password
        })
        .build(k)
        .key("form-password");
    let options = row()
        .w_full()
        .gap(8.0)
        .child(el().grow(1.0).shrink().min_w(0.0).child(name_input))
        .child(el().grow(1.0).shrink().min_w(0.0).child(pass_input));
    // Remembering only makes sense when a password is being supplied for this connection.
    let password_entered = !s.form.password.text.is_empty();
    let switches = row()
        .w_full()
        .gap(24.0)
        .center_y()
        .child(
            Switch::new(password_entered && s.form.remember)
                .label("Remember password")
                .disabled(!password_entered)
                .on_toggle(|s: &mut App| {
                    if !s.form.password.text.is_empty() {
                        s.form.remember = !s.form.remember;
                    }
                })
                .build(k)
                .key("form-remember"),
        )
        .child(
            Switch::new(s.form.save)
                .label("Save connection")
                .on_toggle(|s: &mut App| s.form.save = !s.form.save)
                .build(k)
                .key("form-save"),
        );

    let hero = col()
        .key("connect-form")
        .w_full()
        .gap(12.0)
        .child(
            col()
                .gap(6.0)
                .child(
                    text("Connect to a screen")
                        .font(TextStyle::new(20.0, 640.0).lh(28.0))
                        .color(c.text_base),
                )
                .child(
                    text("Enter a VNC address to open a remote desktop in this window.")
                        .font(k.ty.ui)
                        .color(c.text_muted),
                ),
        )
        .child(
            col()
                .w_full()
                .gap(6.0)
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .center_y()
                        .child(el().key("url-wrap").grow(1.0).shrink().min_w(0.0).child(url_input))
                        .child(connect),
                )
                .child(message),
        )
        .child(options)
        .child(switches)
        .child(
            text("Remembered passwords live in your system keychain, never in Framyne's settings file.")
                .font(k.ty.small.lh(16.0))
                .color(c.text_faint),
        );
    content = content.child(hero);

    // With top bar tabs there is no sidebar, so saved connections live on Home.
    if s.top_bar_tabs() {
        let compact = s.store.settings.compact_rows;
        let mut saved = col()
            .key("home-saved")
            .w_full()
            .pt(if compact { 16.0 } else { 24.0 })
            .gap(if compact { 1.0 } else { 2.0 })
            .child(
                row()
                    .key("home-saved-head")
                    .w_full()
                    .h(if compact { 24.0 } else { 30.0 })
                    .px(8.0)
                    .gap(8.0)
                    .center_y()
                    .child(
                        text("Saved connections")
                            .font(if compact {
                                TextStyle::new(12.5, 600.0).lh(16.0)
                            } else {
                                TextStyle::new(13.0, 600.0).lh(18.0)
                            })
                            .color(c.text_base),
                    )
                    .child(el().grow(1.0))
                    .child(
                        text(format!("{}", s.store.connections.len()))
                            .font(if compact {
                                k.ty.small.lh(14.0)
                            } else {
                                k.ty.small.lh(16.0)
                            })
                            .color(c.text_faint),
                    ),
            );
        if s.store.connections.is_empty() {
            saved = saved.child(sidebar_empty(k, "No saved connections", compact));
        } else {
            for (i, conn) in s.store.connections.iter().enumerate() {
                saved = saved.child(saved_sidebar_row(s, k, i, &conn.name, &conn.url, overlays));
            }
        }
        content = content.child(saved);
    }

    // Recent connections, grouped by age and filtered by the compact search field in its
    // header, so the filter sits with the list it filters.
    let query = s.home_search.text.trim().to_lowercase();
    let matches: Vec<(usize, &HistoryEntry)> = s
        .store
        .history
        .iter()
        .enumerate()
        .filter(|(_, h)| {
            query.is_empty()
                || s.store.history_name(h).to_lowercase().contains(&query)
                || h.url.to_lowercase().contains(&query)
        })
        .collect();

    let compact = s.store.settings.compact_rows;
    let has_history = !s.store.history.is_empty();
    let mut head = row()
        .key("recent-head")
        .w_full()
        .h(if compact { 24.0 } else { 30.0 })
        .pl(8.0)
        .gap(8.0)
        .center_y()
        .child(
            text("Recent connections")
                .font(if compact {
                    TextStyle::new(12.5, 600.0).lh(16.0)
                } else {
                    TextStyle::new(13.0, 600.0).lh(18.0)
                })
                .color(c.text_base),
        )
        .child(el().grow(1.0));
    if has_history {
        let search = TextInput::new(&s.home_search)
            .placeholder("Search connections")
            .leading_icon(&theme_icons::MAGNIFYING_GLASS)
            .width(Some(if compact { 180.0 } else { 200.0 }))
            .height(if compact { 26.0 } else { 30.0 })
            .on_edit(|s: &mut App| &mut s.home_search)
            .build(k)
            .key("home-search");
        head = head.child(search).child(button(
            k,
            "clear-history",
            "Clear",
            ButtonVariant::Ghost,
            ControlSize::Small,
            |s| s.clear_history(),
        ));
    }
    let mut recent = col()
        .key("recent")
        .w_full()
        .pt(if compact { 16.0 } else { 24.0 })
        .child(head);
    if !has_history {
        recent = recent.child(
            col()
                .w_full()
                .pt(if compact { 6.0 } else { 8.0 })
                .pl(8.0)
                .child(
                    text("Connections you open appear here, ready to reconnect.")
                        .font(if compact { k.ty.ui_compact } else { k.ty.ui })
                        .color(c.text_faint),
                ),
        );
    } else if matches.is_empty() {
        recent = recent.child(
            col()
                .w_full()
                .pt(if compact { 8.0 } else { 12.0 })
                .pl(8.0)
                .child(
                    text(format!(
                        "No connections match \"{}\".",
                        s.home_search.text.trim()
                    ))
                    .font(if compact { k.ty.ui_compact } else { k.ty.ui })
                    .color(c.text_faint),
                ),
        );
    } else {
        let groups = ["Today", "Yesterday", "Older"];
        let mut current: Option<usize> = None;
        for (i, h) in matches {
            let g = group_of(s.now_unix, h.at);
            if current != Some(g) {
                let first = current.is_none();
                current = Some(g);
                let top = match (compact, first) {
                    (true, true) => 4.0,
                    (true, false) => 8.0,
                    (false, true) => 8.0,
                    (false, false) => 16.0,
                };
                recent = recent.child(
                    el().w_full().pt(top).child(
                        row()
                            .key(format!("recent-group-{g}"))
                            .w_full()
                            .h(if compact { 16.0 } else { 22.0 })
                            .pl(8.0)
                            .center_y()
                            .child(
                                text(groups[g])
                                    .font(if compact {
                                        TextStyle::new(11.0, 500.0).lh(14.0)
                                    } else {
                                        TextStyle::new(12.0, 500.0).lh(16.0)
                                    })
                                    .color(c.text_muted),
                            ),
                    ),
                );
            }
            recent = recent.child(recent_row(s, k, i, h));
        }
    }
    content = content.child(recent);

    let scroll = col()
        .key("home-scroll")
        .w_full()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(col().w_full().items_center().child(content));
    col().key("home-page").w_full().h_full().child(
        scroll
            .transition(Transition::asymmetric(
                Transition::opacity(),
                Transition::identity(),
            ))
            .opacity_motion(Spring::new(0.18, 0.0)),
    )
}

fn recent_row(s: &App, k: &Kit, index: usize, h: &HistoryEntry) -> El {
    let c = &k.c;
    let st = &s.store.settings;
    let compact = st.compact_rows;
    let show_avatar = !compact || st.compact_show_avatars;
    let show_details = !compact || st.compact_show_details;
    let blur_address = st.blur_recent_addresses && s.recent_hover != Some(index);
    let name = s.store.history_name(h);
    let logo = s.store.logo_for(name, &h.url);
    let addr = h.url.strip_prefix("vnc://").unwrap_or(&h.url).to_string();
    let when = timefmt::relative(h.at, s.now_unix);
    let row_h = if compact { 28.0 } else { 40.0 };
    let mut r = row()
        .key(format!("recent-{index}"))
        .role("button")
        .label(format!("Reconnect to {name}"))
        .w_full()
        .h(row_h)
        .pl(if compact { 6.0 } else { 8.0 })
        .pr(if compact { 8.0 } else { 12.0 })
        .gap(if compact { 8.0 } else { 10.0 })
        .center_y()
        .radius(6.0)
        .hover(c.hover)
        .press(c.pressed)
        .hover_motion(motion::INSTANT, motion::INSTANT)
        .focusable(true)
        .focus_ring(2.0, 1.0, c.border_focus)
        .transition(Transition::opacity())
        .opacity_motion(Spring::new(0.18, 0.0))
        .on_hover_change(move |s: &mut App, entered: bool, _: &mut Tx| {
            if entered {
                s.recent_hover = Some(index);
            } else if s.recent_hover == Some(index) {
                s.recent_hover = None;
            }
        })
        .on_press(move |s: &mut App| s.connect_recent(index));
    if show_avatar {
        r = r.child(
            letter_tile(
                &logo.label,
                Color::srgb(logo.color),
                if compact { 14.0 } else { 16.0 },
            )
            .key(format!("recent-avatar-{index}")),
        );
    }
    let name_text = text(name.to_string())
        .key(format!("recent-name-{index}"))
        .font(if compact {
            TextStyle::new(12.5, 500.0).lh(16.0)
        } else {
            TextStyle::new(13.0, 500.0).lh(20.0)
        })
        .color(c.text_base)
        .truncate()
        .shrink()
        .min_w(0.0);
    // `.grow(0.0)` would set flex-basis to zero and hide the name beside the address.
    r = r.child(if show_details {
        name_text
    } else {
        name_text.grow(1.0)
    });
    if show_details {
        let mut address = text(addr)
            .key(format!("recent-address-{index}"))
            .font(if compact { k.ty.ui_compact } else { k.ty.ui })
            .color(c.text_muted)
            .truncate()
            .shrink()
            .min_w(0.0)
            .blur_motion(Anim::INSTANT);
        if blur_address {
            address = address.blur(3.0);
        }
        r = r
            .child(row().grow(1.0).shrink().min_w(0.0).child(address))
            .child(
                text(when)
                    .key(format!("recent-time-{index}"))
                    .font(if compact {
                        k.ty.small.lh(14.0)
                    } else {
                        k.ty.small.lh(16.0)
                    })
                    .color(c.text_muted)
                    .shrink(),
            );
    }
    r
}

fn state_center(child: El) -> El {
    el().key("state-center")
        .w_full()
        .h_full()
        .center()
        .padding(24.0)
        .child(child)
}

// ---- Session ----

fn session_view(s: &App, k: &Kit, sess: &Session) -> El {
    let c = &k.c;
    let logo = s.store.logo_for(&sess.title, &sess.url);
    let status_text = match &sess.status {
        Status::Connected { at } => format!("Connected · {}", connected_elapsed(*at, s.now)),
        Status::Connecting { .. } => "Connecting…".to_string(),
        Status::NeedPassword { .. } => "Password required".to_string(),
        Status::Failed { .. } => "Failed".to_string(),
    };
    let connected = matches!(
        sess.status,
        Status::Connected { .. } | Status::Connecting { .. }
    );
    let action = if connected {
        button(
            k,
            "disconnect",
            "Disconnect",
            ButtonVariant::Neutral,
            ControlSize::Large,
            |s| s.close_active(),
        )
    } else {
        button(
            k,
            "close-session",
            "Close",
            ButtonVariant::Neutral,
            ControlSize::Large,
            |s| s.close_active(),
        )
    };
    let mut header = row()
        .key("session-header")
        .w_full()
        .h(48.0)
        .px(16.0)
        .gap(8.0)
        .center_y()
        .child(letter_tile(&logo.label, Color::srgb(logo.color), 18.0))
        .child(
            text(sess.title.clone())
                .font(TextStyle::new(13.0, 500.0).lh(20.0))
                .color(c.text_base)
                .truncate()
                .shrink()
                .min_w(0.0),
        )
        .child(
            text(format!("/  {}", sess.display))
                .font(k.ty.ui)
                .color(c.text_muted)
                .truncate()
                .shrink()
                .min_w(0.0),
        )
        .child(el().grow(1.0));
    if let Some(mark) = status_mark(&sess.status, k) {
        header = header.child(mark.key("session-header-status"));
    }
    let header = header.child(text(status_text).font(k.ty.ui).color(c.text_muted));
    let header = if sess.popped {
        header.child(popout_toggle(k, sess.id, true))
    } else if matches!(sess.status, Status::Connected { .. }) {
        header.child(popout_toggle(k, sess.id, false))
    } else {
        header
    };
    let header = header.child(action);

    let body = match &sess.status {
        Status::Connected { .. } => connected_stage(s, k, sess),
        Status::Connecting { stage } => connecting_view(s, k, sess, stage),
        Status::NeedPassword { .. } => password_view(s, k, sess),
        Status::Failed {
            title,
            message,
            hint,
        } => failed_view(k, sess, title, message, hint),
    };
    col()
        .key("session-page")
        .w_full()
        .h_full()
        .child(header)
        .child(
            el().key("session-body")
                .w_full()
                .grow(1.0)
                .shrink()
                .min_h(0.0)
                .child(
                    body.transition(Transition::asymmetric(
                        Transition::opacity(),
                        Transition::identity(),
                    ))
                    .opacity_motion(Spring::new(0.18, 0.0)),
                ),
        )
}

fn connected_stage(s: &App, k: &Kit, sess: &Session) -> El {
    let c = &k.c;
    let id = sess.id;
    if sess.popped {
        return popped_stage(s, k, sess);
    }
    let ratio = if sess.fb_h > 0 {
        sess.fb_w as f32 / sess.fb_h as f32
    } else {
        16.0 / 9.0
    };
    let screen = if let Some(px) = sess.pixels.as_ref() {
        remote_screen(
            k,
            id,
            ratio,
            px,
            "screen",
            true,
            s.store.settings.hide_local_cursor,
        )
    } else {
        el().key("screen")
            .aspect_fit(ratio)
            .radius(10.0)
            .fill(c.layer_01)
            .border(1.0, c.border_base)
            .center()
            .child(
                col()
                    .gap(12.0)
                    .center()
                    .child(Spinner::new().size(22.0).color(c.icon_muted).build(k))
                    .child(
                        text("Waiting for the first frame…")
                            .font(k.ty.ui)
                            .color(c.text_muted),
                    ),
            )
    };
    let stage = el()
        .key("stage")
        .w_full()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .center()
        .px(16.0)
        .pt(8.0)
        .pb(12.0)
        .child(screen);

    let mut info = row().gap(8.0).center_y();
    if sess.fb_w > 0 {
        info = info.child(
            text(format!("{} × {}", sess.fb_w, sess.fb_h))
                .font(k.ty.mono.lh(16.0))
                .color(c.text_faint),
        );
        if !sess.server_name.is_empty() {
            info = info.child(
                text(format!("· {}", sess.server_name))
                    .font(k.ty.small.lh(16.0))
                    .color(c.text_faint)
                    .max_w(260.0)
                    .truncate(),
            );
        }
    }
    let foot = row()
        .key("session-foot")
        .w_full()
        .h(32.0)
        .px(16.0)
        .center_y()
        .justify_between()
        .child(
            text("Click the screen to send keyboard and mouse input")
                .font(k.ty.small.lh(16.0))
                .color(c.text_faint),
        )
        .child(info);
    let mut connected = col().key("connected").w_full().h_full().child(stage);
    if s.store.settings.show_session_footer {
        connected = connected.child(foot);
    }
    connected
}

/// The remote framebuffer surface with pointer, wheel and keyboard forwarding. `framed` is the
/// main panel's rounded, hairline-bordered presentation; a pop-out window shows it edge to edge.
/// With `hide_local_cursor` the OS pointer is hidden only while it is over the remote screen, so
/// the server-drawn framebuffer cursor is the one the user sees.
fn remote_screen(
    k: &Kit,
    id: u64,
    ratio: f32,
    px: &rune::Pixels,
    key: &str,
    framed: bool,
    hide_local_cursor: bool,
) -> El {
    let c = &k.c;
    let screen = el()
        .key(key.to_string())
        .aspect_fit(ratio)
        .pixels(px)
        .focusable(true)
        .focus_on_press()
        .on_key(move |s: &mut App, ev: &rune::KeyEvent, tx: &mut Tx| {
            let keysym = crate::app::keysym_for(&ev.key);
            if keysym == 0 {
                return false;
            }
            s.send_key(id, keysym, true);
            s.send_key(id, keysym, false);
            // Forwarded input does not change the view; skip the extra rebuild.
            tx.live_only();
            true
        })
        .on_pointer_move_local(move |s: &mut App, ev: rune::PointerEvent, tx: &mut Tx| {
            let (x, y) = map_point(s, id, ev.x, ev.y, ev.w, ev.h);
            let mask = s.held_mask;
            s.send_pointer(id, mask, x, y);
            tx.live_only();
        })
        .on_drag(move |s: &mut App, d: &mut rune::Drag, tx: &mut Tx| {
            let bit: u8 = match tx.button() {
                PointerButton::Primary => 1,
                PointerButton::Middle => 2,
                PointerButton::Secondary => 4,
                _ => 0,
            };
            if bit == 0 {
                return;
            }
            let (x, y) = map_point(s, id, d.x, d.y, d.w, d.h);
            match d.phase {
                Phase::Down => {
                    s.held_mask |= bit;
                    s.send_pointer(id, s.held_mask, x, y);
                }
                Phase::Move => {
                    let mask = s.held_mask | bit;
                    s.send_pointer(id, mask, x, y);
                }
                Phase::Up => {
                    s.held_mask &= !bit;
                    s.send_pointer(id, s.held_mask, x, y);
                }
            }
            tx.live_only();
        })
        .on_wheel(move |s: &mut App, ev: rune::WheelEvent, tx: &mut Tx| {
            let (x, y) = map_point(s, id, ev.x, ev.y, 0.0, 0.0);
            // Content moving up (negative dy) scrolls down the remote desktop.
            let (button, total) = if ev.dy < 0.0 {
                (16u8, -ev.dy)
            } else {
                (8u8, ev.dy)
            };
            let notches = ((total / 40.0).round() as i32).clamp(1, 6);
            for _ in 0..notches {
                s.send_pointer(id, button, x, y);
                s.send_pointer(id, 0, x, y);
            }
            tx.live_only();
            true
        });
    let screen = if hide_local_cursor {
        screen.cursor(Cursor::Hidden)
    } else {
        screen
    };
    if framed {
        screen
            .radius(10.0)
            .border(1.0, c.border_base)
            .focus_ring(2.0, 2.0, c.border_focus)
    } else {
        screen.no_focus_ring()
    }
}

/// Header control that moves a connected session into its own window, or brings a popped-out
/// session back into the main panel.
fn popout_toggle(k: &Kit, id: u64, popped: bool) -> El {
    if popped {
        IconButton::new(&DOCK_ICON)
            .label("Bring session back into this window".to_string())
            .variant(IconButtonVariant::GhostMuted)
            .control_size(ControlSize::Small)
            .on_press(move |s: &mut App| s.dock_session(id))
            .build(k)
            .key("popout-toggle")
    } else {
        IconButton::new(&theme_icons::OUTLINE_SQUARE_ARROW)
            .label("Pop out session into its own window".to_string())
            .variant(IconButtonVariant::GhostMuted)
            .control_size(ControlSize::Small)
            .on_press(move |s: &mut App, tx: &mut Tx| s.pop_out_session(id, tx))
            .build(k)
            .key("popout-toggle")
    }
}

/// Main-panel placeholder for a session that is playing in its own window.
fn popped_stage(_s: &App, k: &Kit, sess: &Session) -> El {
    let c = &k.c;
    let id = sess.id;
    let card = col()
        .key("popped-card")
        .w(400.0)
        .gap(14.0)
        .child(
            row()
                .gap(8.0)
                .center_y()
                .child(icon(&theme_icons::OUTLINE_SQUARE_ARROW, 16.0).color(c.icon_muted))
                .child(
                    text("Playing in its own window")
                        .font(TextStyle::new(15.0, 600.0).lh(22.0))
                        .color(c.text_base),
                ),
        )
        .child(
            text(format!(
                "{} is open in a separate window. Resize or full screen it there, or bring it back here.",
                sess.title
            ))
            .font(k.ty.ui)
            .color(c.text_muted)
            .w_full()
            .max_lines(3),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .justify_end()
                .pt(8.0)
                .child(
                    Button::new("Show window")
                        .variant(ButtonVariant::Neutral)
                        .control_size(ControlSize::Large)
                        .on_press(move |s: &mut App| {
                            s.focus_popout(id);
                        })
                        .build(k)
                        .key("popped-show"),
                )
                .child(
                    Button::new("Bring back")
                        .variant(ButtonVariant::Submit)
                        .control_size(ControlSize::Large)
                        .on_press(move |s: &mut App| s.dock_session(id))
                        .build(k)
                        .key("popped-dock"),
                ),
        );
    el().key("popped-stage")
        .w_full()
        .h_full()
        .center()
        .padding(24.0)
        .child(card)
}

/// Maps a point in the screen element's layout points onto remote framebuffer pixels.
fn map_point(s: &App, id: u64, x: f32, y: f32, w: f32, h: f32) -> (u16, u16) {
    let (fw, fh) = match s.session(id) {
        Some(sess) if sess.fb_w > 0 && sess.fb_h > 0 => (sess.fb_w as f32, sess.fb_h as f32),
        _ => return (0, 0),
    };
    let (w, h) = if w > 0.0 && h > 0.0 { (w, h) } else { (fw, fh) };
    let px = ((x / w) * fw).clamp(0.0, fw - 1.0) as u16;
    let py = ((y / h) * fh).clamp(0.0, fh - 1.0) as u16;
    (px, py)
}

fn connecting_view(s: &App, k: &Kit, sess: &Session, stage: &str) -> El {
    let c = &k.c;
    let elapsed = timefmt::elapsed(((s.now - sess.started_at).max(0.0) * 1000.0) as u64);
    let card = col()
        .key("connecting-card")
        .w(400.0)
        .gap(14.0)
        .child(
            row()
                .w_full()
                .gap(12.0)
                .center_y()
                .child(Spinner::new().size(20.0).color(c.icon_muted).build(k))
                .child(
                    col()
                        .gap(2.0)
                        .grow(1.0)
                        .min_w(0.0)
                        .child(
                            text(format!("Connecting to {}", sess.title))
                                .font(TextStyle::new(15.0, 600.0).lh(22.0))
                                .color(c.text_base)
                                .truncate(),
                        )
                        .child(
                            text(sess.display.clone())
                                .font(k.ty.mono.lh(16.0))
                                .color(c.text_muted)
                                .truncate(),
                        ),
                ),
        )
        .child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .child(text(stage.to_string()).font(k.ty.ui).color(c.text_muted))
                .child(text(elapsed).font(k.ty.mono.lh(16.0)).color(c.text_faint)),
        )
        .child(button(
            k,
            "cancel-connecting",
            "Cancel",
            ButtonVariant::Neutral,
            ControlSize::Large,
            |s| s.close_active(),
        ));
    state_center(card)
}

fn password_view(s: &App, k: &Kit, sess: &Session) -> El {
    let c = &k.c;
    let id = sess.id;
    let mut card = col().key("password-card").w(400.0).gap(14.0);
    card = card.child(
        row()
            .gap(8.0)
            .center_y()
            .child(icon(&theme_icons::LOCK, 16.0).color(c.icon_muted))
            .child(
                text("Password required")
                    .font(TextStyle::new(15.0, 600.0).lh(22.0))
                    .color(c.text_base),
            ),
    );
    card = card.child(
        text(format!("Enter the password for {}.", sess.title))
            .font(k.ty.ui)
            .color(c.text_muted)
            .w_full(),
    );
    if !sess.prompt_error.is_empty() {
        card = card.child(
            row()
                .key(format!("prompt-error-{id}"))
                .w_full()
                .gap(8.0)
                .px(12.0)
                .py(10.0)
                .radius(8.0)
                .fill(c.danger.bg)
                .border(1.0, c.danger.border)
                .child(icon(&theme_icons::CIRCLE_EXCLAMATION, 14.0).color(c.danger.fg))
                .child(
                    text(sess.prompt_error.clone())
                        .font(k.ty.ui)
                        .color(c.danger.fg)
                        .w_full()
                        .max_lines(3),
                ),
        );
    }
    let input = TextInput::new(&sess.prompt)
        .placeholder("Password")
        .secure()
        .width(None)
        .height(36.0)
        .invalid(!sess.prompt_error.is_empty())
        .on_edit(move |s: &mut App| {
            let sx = s.sessions.iter_mut().find(|x| x.id == id).expect("session");
            // The runtime also runs on_edit for focus changes; only typing should clear the error.
            if !sx.prompt.text.is_empty() {
                sx.prompt_error.clear();
            }
            &mut sx.prompt
        })
        .on_submit(move |s: &mut App, tx: &mut Tx| {
            s.prompt_submit(id);
            tx.request_poll();
        })
        .build(k)
        .key(format!("prompt-{id}"));
    card = card.child(input);
    card = card.child(
        Switch::new(sess.prompt_remember)
            .label("Remember password in the system keychain")
            .on_toggle(move |s: &mut App| {
                if let Some(sx) = s.sessions.iter_mut().find(|x| x.id == id) {
                    sx.prompt_remember = !sx.prompt_remember;
                }
            })
            .build(k)
            .key(format!("prompt-remember-{id}")),
    );
    let _ = s;
    card = card.child(
        row()
            .w_full()
            .gap(8.0)
            .justify_end()
            .pt(8.0)
            .child(button(
                k,
                &format!("prompt-cancel-{id}"),
                "Cancel",
                ButtonVariant::Neutral,
                ControlSize::Large,
                move |s| s.prompt_cancel(id),
            ))
            .child(button(
                k,
                &format!("prompt-connect-{id}"),
                "Connect",
                ButtonVariant::Submit,
                ControlSize::Large,
                move |s| s.prompt_submit(id),
            )),
    );
    state_center(card)
}

fn failed_view(k: &Kit, sess: &Session, title: &str, message: &str, hint: &str) -> El {
    let c = &k.c;
    let id = sess.id;
    let address = sess
        .url
        .strip_prefix("vnc://")
        .unwrap_or(&sess.url)
        .to_string();
    let card = col()
        .key("failed-card")
        .w(440.0)
        .gap(14.0)
        .child(icon(&theme_icons::CIRCLE_EXCLAMATION, 22.0).color(c.danger.fg))
        .child(
            text(title.to_string())
                .font(TextStyle::new(17.0, 620.0).lh(24.0))
                .color(c.text_base)
                .w_full(),
        )
        .child(
            text(message.to_string())
                .font(k.ty.ui)
                .color(c.text_muted)
                .w_full()
                .max_lines(3),
        )
        .child(
            text(hint.to_string())
                .font(k.ty.ui)
                .color(c.text_faint)
                .w_full()
                .max_lines(3),
        )
        .child(
            row()
                .w_full()
                .h(36.0)
                .px(14.0)
                .radius(8.0)
                .fill(c.layer_01)
                .border(1.0, c.border_muted)
                .center_y()
                .child(
                    text(address)
                        .font(k.ty.mono.lh(16.0))
                        .color(c.text_muted)
                        .truncate(),
                ),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .justify_end()
                .pt(8.0)
                .child(button(
                    k,
                    &format!("failed-close-{id}"),
                    "Close",
                    ButtonVariant::Neutral,
                    ControlSize::Large,
                    move |s| s.close_session(id),
                ))
                .child(button(
                    k,
                    &format!("failed-retry-{id}"),
                    "Try again",
                    ButtonVariant::Submit,
                    ControlSize::Large,
                    move |s| s.retry_session(id),
                )),
        );
    state_center(card)
}

// ---- Pop-out session window ----

/// View of a popped-out session window: the remote screen edge to edge, with a small floating
/// control pill (full screen and dock back) in the top-right corner. The pill dims while full
/// screen and brightens on hover.
pub fn popout_view(s: &App, cx: &mut Cx<App>) -> El {
    let k: &'static Kit = kit_for(s);
    let c = &k.c;
    cx.foreground(c.text_base);
    cx.focus_ring(2.0, 1.0, c.border_focus);
    cx.press_cursor(Cursor::Pointer);
    cx.disabled_cursor(Cursor::NotAllowed);
    let reduced = match s.store.settings.reduce_motion.as_str() {
        "on" => true,
        "off" => false,
        _ => cx.system_reduced_motion(),
    };
    cx.reduced_motion(reduced);
    let id = cx
        .window_key()
        .and_then(crate::app::session_id_from_window_key);
    let Some(sess) = id.and_then(|id| s.session(id)) else {
        return with_font_smoothing(
            el().key("popout-root")
                .w_full()
                .h_full()
                .fill(c.bg_deep)
                .center()
                .child(
                    text("This session is closed.")
                        .font(k.ty.ui)
                        .color(c.text_muted),
                ),
            s,
        );
    };
    let id = sess.id;
    let ratio = if sess.fb_h > 0 {
        sess.fb_w as f32 / sess.fb_h as f32
    } else {
        16.0 / 9.0
    };
    let full = cx.is_full_screen();
    let mut root = el()
        .key("popout-root")
        .w_full()
        .h_full()
        .fill(c.bg_deep)
        .on_key_preview(popout_shortcuts);
    let stage = match sess.pixels.as_ref() {
        Some(px) => el().key("popout-stage").w_full().h_full().center().child(
            remote_screen(
                k,
                id,
                ratio,
                px,
                "popout-screen",
                false,
                s.store.settings.hide_local_cursor,
            )
            .on_mount(|_: &mut App, tx: &mut Tx| tx.focus("popout-screen", false)),
        ),
        None => el()
            .key("popout-stage")
            .w_full()
            .h_full()
            .center()
            .child(Spinner::new().size(22.0).color(c.icon_muted).build(k)),
    };
    root = root.child(stage);
    if let Status::Connecting { .. } = &sess.status {
        root = root.child(
            el().key("popout-status")
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .center()
                .child(
                    row()
                        .gap(10.0)
                        .center_y()
                        .px(14.0)
                        .py(9.0)
                        .radius(10.0)
                        .fill(c.bg_base.alpha(0.92))
                        .border(1.0, c.border_muted)
                        .child(Spinner::new().size(16.0).color(c.icon_muted).build(k))
                        .child(text("Reconnecting…").font(k.ty.ui).color(c.text_base)),
                ),
        );
    }
    let full_label = if full {
        "Exit full screen (F11)"
    } else {
        "Full screen (F11)"
    };
    let chrome = row()
        .key("popout-chrome")
        .pin(None, Some(16.0), Some(16.0), None)
        .center_y()
        .gap(4.0)
        .padding(4.0)
        .radius(10.0)
        .fill(c.bg_base.alpha(0.88))
        .border(1.0, c.border_muted)
        .hover_group_shared("popout-chrome")
        .group_opacity(if full { 0.5 } else { 1.0 }, 1.0)
        .child(
            IconButton::new(if full {
                &theme_icons::COLLAPSE
            } else {
                &theme_icons::OUTLINE_MAXIMIZE
            })
            .label(full_label.to_string())
            .variant(IconButtonVariant::GhostMuted)
            .control_size(ControlSize::Small)
            .on_press(|_: &mut App, tx: &mut Tx| {
                tx.toggle_full_screen();
                tx.focus("popout-screen", false);
            })
            .build(k)
            .key("popout-fullscreen"),
        )
        .child(
            IconButton::new(&DOCK_ICON)
                .label("Bring back into the main window".to_string())
                .variant(IconButtonVariant::GhostMuted)
                .control_size(ControlSize::Small)
                .on_press(|_: &mut App, tx: &mut Tx| tx.close_window())
                .build(k)
                .key("popout-dock"),
        );
    with_font_smoothing(root.child(chrome), s)
}

/// Shortcuts local to a pop-out window: F11 toggles full screen and the primary modifier + W
/// closes the window (returning the session to the main window). All other keys go to the remote.
fn popout_shortcuts(_s: &mut App, ev: &rune::KeyEvent, tx: &mut Tx) -> bool {
    if ev.key == Key::Function(11) {
        tx.toggle_full_screen();
        return true;
    }
    if ev.mods.cmd && ev.key == Key::Command('w') {
        tx.close_window();
        return true;
    }
    false
}

// ---- Settings ----

const SET_UI: TextStyle = TextStyle::new(13.0, 440.0).lh(16.0).tracking(-0.04);
const SET_ROW_TITLE: TextStyle = TextStyle::new(13.0, 530.0).lh(16.0).tracking(-0.04);
const SET_BODY: TextStyle = TextStyle::new(13.0, 440.0).lh(18.0).tracking(-0.04);
const SET_TITLE: TextStyle = TextStyle::new(15.0, 640.0).lh(20.0);
const SET_DESC: TextStyle = TextStyle::new(13.0, 440.0).lh(24.0);

struct SettingEntry {
    title: &'static str,
    description: &'static str,
    page: SettingsPage,
}

/// Every settings row, for the rail's search.
const SETTINGS_INDEX: &[SettingEntry] = &[
    SettingEntry {
        title: "Remember password by default",
        description: "Pre-fill Remember password when opening a new connection.",
        page: SettingsPage::General,
    },
    SettingEntry {
        title: "Save connections by default",
        description: "Pre-fill Save connection so a new address is kept in the sidebar.",
        page: SettingsPage::General,
    },
    SettingEntry {
        title: "Reconnect automatically",
        description: "Try once more when an established session drops unexpectedly.",
        page: SettingsPage::General,
    },
    SettingEntry {
        title: "Hide local cursor",
        description: "Hide your pointer over a connected remote screen so only the remote cursor is visible.",
        page: SettingsPage::General,
    },
    SettingEntry {
        title: "Blur recent addresses",
        description: "Blur the address on recent connections until you hover over the row.",
        page: SettingsPage::General,
    },
    SettingEntry {
        title: "Connection history",
        description: "Recent connections stored on this computer.",
        page: SettingsPage::General,
    },
    SettingEntry {
        title: "Color scheme",
        description: "Choose Framyne's dark or light colour scheme.",
        page: SettingsPage::Appearance,
    },
    SettingEntry {
        title: "Font",
        description: "Outfit, the interface typeface bundled with Framyne.",
        page: SettingsPage::Appearance,
    },
    SettingEntry {
        title: "Font smoothing",
        description: "Use thinner grayscale text smoothing instead of the macOS default.",
        page: SettingsPage::Appearance,
    },
    SettingEntry {
        title: "Zoom",
        description: "Make text and controls larger across the app.",
        page: SettingsPage::Appearance,
    },
    SettingEntry {
        title: "Reduce motion",
        description: "Reduce animations or match your system.",
        page: SettingsPage::Appearance,
    },
    SettingEntry {
        title: "Navigation",
        description: "Show open sessions as a list in the sidebar or as tabs across the top bar.",
        page: SettingsPage::Layout,
    },
    SettingEntry {
        title: "Sidebar side",
        description: "Place the sidebar on the left or right of the window.",
        page: SettingsPage::Layout,
    },
    SettingEntry {
        title: "Sidebar on launch",
        description: "Start with the sidebar expanded.",
        page: SettingsPage::Layout,
    },
    SettingEntry {
        title: "Compact rows",
        description: "Use denser rows in the sidebar and recent connections.",
        page: SettingsPage::Layout,
    },
    SettingEntry {
        title: "Compact avatars",
        description: "Show letter tiles beside compact sidebar and recent rows.",
        page: SettingsPage::Layout,
    },
    SettingEntry {
        title: "Compact recent details",
        description: "Show addresses and times in compact recent connections.",
        page: SettingsPage::Layout,
    },
    SettingEntry {
        title: "Session footer",
        description: "Show the thin hint and resolution strip under a connected session.",
        page: SettingsPage::Layout,
    },
    SettingEntry {
        title: "Shortcuts",
        description: "Keyboard shortcuts available anywhere in Framyne.",
        page: SettingsPage::Shortcuts,
    },
    SettingEntry {
        title: "Updates",
        description: "Check GitHub for a newer release of Framyne.",
        page: SettingsPage::About,
    },
    SettingEntry {
        title: "About",
        description: "Version, license and credits.",
        page: SettingsPage::About,
    },
];

fn settings_icon(page: SettingsPage) -> &'static Icon {
    match page {
        SettingsPage::General => &theme_icons::SLIDERS,
        SettingsPage::Appearance => &theme_icons::APPEARANCE,
        SettingsPage::Layout => &theme_icons::LAYOUT_LEFT,
        SettingsPage::Shortcuts => &theme_icons::KEYBOARD,
        SettingsPage::About => &theme_icons::INFO,
    }
}

/// The Settings screen: a rail with Back, search and page groups beside the page column of
/// titled rows, the whole screen scrolling inside the panel.
fn settings_view(s: &App, k: &Kit, overlays: &mut Vec<El>) -> El {
    let c = &k.c;
    let query = s.settings_search.text.trim().to_lowercase();
    let searching = !query.is_empty();

    let back = row()
        .key("settings-back")
        .role("button")
        .label("Back to app")
        .h(32.0)
        .px(8.0)
        .gap(10.0)
        .center_y()
        .radius(6.0)
        .hover(c.hover)
        .press(c.pressed)
        .hover_motion(motion::INSTANT, motion::INSTANT)
        .focusable(true)
        .focus_ring(2.0, 1.0, c.border_focus)
        .on_press(|s: &mut App| s.close_settings())
        .child(icon(&theme_icons::ARROW_LEFT, 16.0).color(c.icon_muted))
        .child(text("Back to app").font(SET_UI).color(c.text_muted));
    let search = TextInput::new(&s.settings_search)
        .placeholder("Search")
        .leading_icon(&theme_icons::MAGNIFYING_GLASS)
        .width(None)
        .height(30.0)
        .on_edit(|s: &mut App| &mut s.settings_search)
        .build(k)
        .key("settings-search");
    let mut rail = col()
        .key("settings-rail")
        .w(224.0)
        .shrink()
        .pt(40.0)
        .pb(40.0)
        .sticky_top(0.0)
        .child(back)
        .child(el().h(24.0))
        .child(search)
        .child(el().h(16.0));
    if searching {
        let mut results = col().key("settings-results").w_full().gap(4.0);
        let mut count = 0;
        for (i, e) in SETTINGS_INDEX.iter().enumerate() {
            if e.title.to_lowercase().contains(&query)
                || e.description.to_lowercase().contains(&query)
                || e.page.title().to_lowercase().contains(&query)
            {
                count += 1;
                let page = e.page;
                results = results.child(
                    row()
                        .key(format!("settings-result-{i}"))
                        .role("button")
                        .label(e.title)
                        .w_full()
                        .gap(10.0)
                        .center_y()
                        .px(8.0)
                        .py(8.0)
                        .radius(6.0)
                        .hover(c.hover)
                        .press(c.pressed)
                        .hover_motion(motion::INSTANT, motion::INSTANT)
                        .focusable(true)
                        .focus_ring(2.0, 1.0, c.border_focus)
                        .on_press(move |s: &mut App| {
                            s.settings_search = rune::TextEdit::new("");
                            s.open_settings(page);
                        })
                        .child(icon(settings_icon(e.page), 16.0).color(c.icon_muted))
                        .child(
                            col()
                                .gap(2.0)
                                .grow(1.0)
                                .min_w(0.0)
                                .child(
                                    text(e.title)
                                        .font(SET_ROW_TITLE)
                                        .color(c.text_base)
                                        .truncate(),
                                )
                                .child(
                                    text(e.page.title())
                                        .font(SET_UI)
                                        .color(c.text_muted)
                                        .truncate(),
                                ),
                        ),
                );
            }
        }
        if count == 0 {
            results = results.child(
                col()
                    .px(8.0)
                    .py(8.0)
                    .child(text("No settings match.").font(SET_UI).color(c.text_faint)),
            );
        }
        rail = rail.child(results);
    } else {
        let groups: [&[SettingsPage]; 2] = [
            &[
                SettingsPage::General,
                SettingsPage::Appearance,
                SettingsPage::Layout,
                SettingsPage::Shortcuts,
            ],
            &[SettingsPage::About],
        ];
        let mut nav = col().key("settings-nav").w_full().gap(20.0);
        for (g, group) in groups.iter().enumerate() {
            let mut group_col = col()
                .key(format!("settings-nav-group-{g}"))
                .w_full()
                .gap(4.0);
            for &page in group.iter() {
                let on = s.settings_page == page;
                let ink = if on { c.text_base } else { c.text_muted };
                let icon_ink = if on { c.icon_base } else { c.icon_muted };
                group_col = group_col.child(
                    row()
                        .key(format!("settings-nav-{}", page.id()))
                        .role("tab")
                        .label(page.title())
                        .focusable(true)
                        .w_full()
                        .h(32.0)
                        .px(8.0)
                        .gap(10.0)
                        .center_y()
                        .radius(6.0)
                        .fill(if on { c.layer_03 } else { Color::TRANSPARENT })
                        .hover(if on { c.layer_03 } else { c.layer_01 })
                        .hover_group()
                        .hover_motion(motion::INSTANT, motion::INSTANT)
                        .focus_ring(2.0, 1.0, c.border_focus)
                        .on_press(move |s: &mut App| s.open_settings(page))
                        .child(
                            icon(settings_icon(page), 16.0)
                                .color(icon_ink)
                                .group_color(c.text_base),
                        )
                        .child(
                            text(page.title())
                                .font(SET_UI)
                                .color(ink)
                                .group_color(c.text_base)
                                .truncate(),
                        ),
                );
            }
            nav = nav.child(group_col);
        }
        rail = rail.child(nav);
    }

    let header = col()
        .key("settings-header")
        .gap(6.0)
        .pt(6.0)
        .w_full()
        .child(
            text(s.settings_page.title())
                .font(SET_TITLE)
                .color(c.text_base),
        )
        .child(
            text(s.settings_page.description())
                .font(SET_DESC)
                .color(c.text_muted)
                .w_full()
                .wrap(),
        );
    let body = match s.settings_page {
        SettingsPage::General => settings_general(s, k),
        SettingsPage::Appearance => settings_appearance(s, k, overlays),
        SettingsPage::Layout => settings_layout(s, k, overlays),
        SettingsPage::Shortcuts => settings_shortcuts(k),
        SettingsPage::About => settings_about(s, k),
    };
    let page_col = col()
        .key(format!("settings-page-{}", s.settings_page.id()))
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .max_w(728.0)
        .ml(32.0)
        .pt(40.0)
        .pb(80.0)
        .gap(24.0)
        .transition(Transition::asymmetric(
            Transition::opacity(),
            Transition::identity(),
        ))
        .opacity_motion(Spring::new(0.18, 0.0))
        .child(header)
        .child(body)
        .child(settings_footer(s, k));

    col()
        .key("settings-scroll")
        .w_full()
        .h_full()
        .shrink()
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(
            row().w_full().px(24.0).justify_center().child(
                row()
                    .w_full()
                    .max_w(984.0)
                    .items_start()
                    .child(rail)
                    .child(page_col),
            ),
        )
}

fn settings_footer(s: &App, k: &Kit) -> El {
    let c = &k.c;
    col()
        .w_full()
        .gap(20.0)
        .child(rule(0.5, c.border_base).w_full())
        .child(
            row()
                .key("settings-tayvarn-link")
                .role("button")
                .label("Made by Tayvarn")
                .help("Open https://tayvarn.net")
                .self_start()
                .gap(10.0)
                .center_y()
                .ml(-8.0)
                .px(8.0)
                .py(6.0)
                .radius(6.0)
                .hover(c.hover)
                .press(c.pressed)
                .hover_motion(motion::INSTANT, motion::INSTANT)
                .focusable(true)
                .focus_ring(2.0, 1.0, c.border_focus)
                .on_press(|s: &mut App| {
                    s.open_tayvarn_website();
                })
                .child(crate::brand::tayvarn_wordmark(16.0, s.is_dark()))
                .child(
                    text("Made by Tayvarn")
                        .font(k.ty.text_xsmall_medium)
                        .color(c.text_faint),
                ),
        )
}

/// A settings card: `layer-01` fill, 8 pt corners, a hairline ring inside, rows split by rules.
fn settings_card(k: &Kit, key: &str, rows: Vec<El>) -> El {
    let c = &k.c;
    let n = rows.len();
    let mut list = col()
        .key(key)
        .w_full()
        .px(20.0)
        .radius(8.0)
        .fill(c.layer_01)
        .box_shadow(Shadow {
            spread: 0.5,
            color: c.border_muted,
            inset: true,
            ..Shadow::default()
        });
    for (i, r) in rows.into_iter().enumerate() {
        list = list.child(r);
        if i + 1 < n {
            list = list.child(rule(0.5, c.border_base).w_full());
        }
    }
    list
}

/// One settings row: title and description beside its control.
fn setting_row(k: &Kit, key: &str, title: &str, description: &str, control: El) -> El {
    let c = &k.c;
    row()
        .key(format!("setting-{key}"))
        .w_full()
        .gap(16.0)
        .py(16.0)
        .center_y()
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .gap(4.0)
                .child(
                    text(title.to_string())
                        .font(SET_ROW_TITLE)
                        .color(c.text_base)
                        .w_full()
                        .wrap(),
                )
                .child(
                    text(description.to_string())
                        .font(SET_BODY)
                        .color(c.text_muted)
                        .w_full()
                        .wrap(),
                ),
        )
        .child(row().key("control").shrink().justify_end().child(control))
}

fn setting_switch<F>(k: &Kit, key: &str, on: bool, on_toggle: F) -> El
where
    F: Fn(&mut App) + 'static,
{
    setting_switch_opt(k, key, on, false, on_toggle)
}

fn setting_switch_opt<F>(k: &Kit, key: &str, on: bool, disabled: bool, on_toggle: F) -> El
where
    F: Fn(&mut App) + 'static,
{
    Switch::new(on)
        .web()
        .disabled(disabled)
        .on_toggle(on_toggle)
        .build(k)
        .key(key.to_string())
        .padding(4.0)
}

fn settings_general(s: &App, k: &Kit) -> El {
    let st = &s.store.settings;
    let n = s.store.history.len();
    let history_desc = if n == 0 {
        "No recent connections are stored on this computer.".to_string()
    } else {
        format!(
            "{n} recent connections are stored on this computer. Clearing removes them from the home screen."
        )
    };
    let clear = Button::new("Clear history")
        .variant(ButtonVariant::Neutral)
        .control_size(ControlSize::Regular)
        .disabled(n == 0)
        .on_press(|s: &mut App| s.clear_history())
        .build(k)
        .key("settings-clear-history");
    settings_card(
        k,
        "settings-list",
        vec![
            setting_row(
                k,
                "remember-default",
                "Remember password by default",
                "Pre-fill Remember password when opening a new connection.",
                setting_switch(k, "settings-remember-default", st.remember_default, |s| {
                    s.update_settings(|st| st.remember_default = !st.remember_default);
                    s.apply_form_defaults();
                }),
            ),
            setting_row(
                k,
                "save-default",
                "Save connections by default",
                "Pre-fill Save connection so a new address is kept in the sidebar.",
                setting_switch(k, "settings-save-default", st.save_default, |s| {
                    s.update_settings(|st| st.save_default = !st.save_default);
                    s.apply_form_defaults();
                }),
            ),
            setting_row(
                k,
                "auto-reconnect",
                "Reconnect automatically",
                "Try once more when an established session drops unexpectedly.",
                setting_switch(k, "settings-auto-reconnect", st.auto_reconnect, |s| {
                    s.update_settings(|st| st.auto_reconnect = !st.auto_reconnect);
                }),
            ),
            setting_row(
                k,
                "hide-local-cursor",
                "Hide local cursor",
                "Hide your pointer over a connected remote screen so only the remote cursor is visible.",
                setting_switch(k, "settings-hide-local-cursor", st.hide_local_cursor, |s| {
                    s.update_settings(|st| st.hide_local_cursor = !st.hide_local_cursor);
                }),
            ),
            setting_row(
                k,
                "blur-recent-addresses",
                "Blur recent addresses",
                "Blur the address on recent connections until you hover over the row.",
                setting_switch(
                    k,
                    "settings-blur-recent-addresses",
                    st.blur_recent_addresses,
                    |s| {
                        s.update_settings(|st| {
                            st.blur_recent_addresses = !st.blur_recent_addresses
                        });
                    },
                ),
            ),
            setting_row(k, "history", "Connection history", &history_desc, clear),
        ],
    )
}

/// A read-only value in a field-like frame; the bundled font is set in its own face.
fn read_only_field(k: &Kit, name: &str) -> El {
    let c = &k.c;
    let style = TextStyle::new(13.0, 400.0).lh(16.0).tracking(-0.04);
    row()
        .w(200.0)
        .h(32.0)
        .px(12.0)
        .radius(8.0)
        .fill(c.layer_01)
        .border(1.0, c.border_muted)
        .center_y()
        .child(text(name.to_string()).font(style).color(c.text_muted))
}

fn settings_appearance(s: &App, k: &Kit, overlays: &mut Vec<El>) -> El {
    let st = &s.store.settings;
    // Framyne's dark and light token sets; Theme stays the single built-in theme.
    let scheme_opts = [
        SelectOption::new("dark", "Dark"),
        SelectOption::new("light", "Light"),
    ];
    let scheme_cur = if st.color_scheme == "light" {
        "light"
    } else {
        "dark"
    };
    let scheme = Select::options("settings-color-scheme", &scheme_opts)
        .current(Some(scheme_cur))
        .label("Color scheme")
        .open_state(&s.select_scheme, |s: &mut App| &mut s.select_scheme)
        .on_choose(|s: &mut App, id: &str, _: &mut Tx| {
            let v = if id == "light" { "light" } else { "dark" };
            s.update_settings(|st| st.color_scheme = v.to_string());
        })
        .build(k, overlays);

    let zoom_opts: Vec<SelectOption> = ZOOM_LEVELS
        .iter()
        .map(|z| SelectOption::new(z.to_string(), format!("{z}%")))
        .collect();
    let zoom_cur = st.zoom.to_string();
    let zoom = Select::options("settings-zoom", &zoom_opts)
        .current(Some(&zoom_cur))
        .label("Zoom")
        .open_state(&s.select_zoom, |s: &mut App| &mut s.select_zoom)
        .on_choose(|s: &mut App, id: &str, _: &mut Tx| {
            if let Ok(z) = id.parse::<u16>()
                && ZOOM_LEVELS.contains(&z)
            {
                s.update_settings(|st| st.zoom = z);
            }
        })
        .build(k, overlays);
    let motion_cur = match st.reduce_motion.as_str() {
        "on" => "on",
        "off" => "off",
        _ => "system",
    };
    let motion_opts = [
        SelectOption::new("system", "System"),
        SelectOption::new("on", "On"),
        SelectOption::new("off", "Off"),
    ];
    let motion = Select::options("settings-reduce-motion", &motion_opts)
        .current(Some(motion_cur))
        .label("Reduce motion")
        .open_state(&s.select_motion, |s: &mut App| &mut s.select_motion)
        .on_choose(|s: &mut App, id: &str, _: &mut Tx| {
            let v = match id {
                "on" => "on",
                "off" => "off",
                _ => "system",
            };
            s.update_settings(|st| st.reduce_motion = v.to_string());
        })
        .build(k, overlays);
    settings_card(
        k,
        "settings-list",
        vec![
            setting_row(
                k,
                "color-scheme",
                "Color scheme",
                "Framyne's dark or light colours for the interface and window chrome.",
                scheme,
            ),
            setting_row(
                k,
                "ui-font",
                "Font",
                "The interface typeface, bundled with Framyne.",
                read_only_field(k, "Outfit"),
            ),
            setting_row(
                k,
                "font-smoothing",
                "Font smoothing",
                "Use thinner grayscale text smoothing instead of the macOS default.",
                setting_switch(k, "settings-font-smoothing", st.font_smoothing, |s| {
                    s.update_settings(|st| st.font_smoothing = !st.font_smoothing);
                }),
            ),
            setting_row(
                k,
                "zoom",
                "Zoom",
                "Make text and controls larger across the app.",
                zoom,
            ),
            setting_row(
                k,
                "reduce-motion",
                "Reduce motion",
                "Reduce animations or match your system.",
                motion,
            ),
        ],
    )
}

/// Miniature layout sketches for the navigation radio cards.
#[derive(Clone, Copy, PartialEq, Eq)]
enum NavSketch {
    Sidebar,
    TopBar,
}

const NAV_CARD_W: f32 = 128.0;
const NAV_CARD_PREVIEW_H: f32 = 48.0;

fn nav_card_check(k: &Kit) -> El {
    let c = &k.c;
    el().key("check")
        .pin(None, Some(5.0), Some(5.0), None)
        .size(16.0, 16.0)
        .radius(8.0)
        .center()
        .fill(c.bg_accent)
        .box_shadow(Shadow {
            spread: 2.0,
            color: c.bg_base,
            ..Shadow::default()
        })
        .a11y_hidden()
        .child(icon(&theme_icons::CHECK_SMALL, 16.0).color(c.text_contrast))
}

fn nav_card_preview(k: &Kit, sketch: NavSketch, checked: bool) -> El {
    let c = &k.c;
    let accent = |f: f32| c.bg_accent.alpha(f);
    let active = |e: El, fill: Color| {
        if checked {
            e.fill(accent(0.4))
        } else {
            e.fill(fill).border(1.0, c.border_base)
        }
    };
    let frame = |inner: El| {
        inner
            .key("sketch")
            .w_full()
            .h(NAV_CARD_PREVIEW_H)
            .radius(5.0)
            .clip_soft(5.0)
            .fill(c.layer_01)
            .border(1.0, c.border_muted)
    };
    match sketch {
        NavSketch::TopBar => {
            let tab = |on: bool| {
                let t = el().w(24.0).h(8.0).radius(2.5);
                if on {
                    active(t, c.text_faint)
                } else {
                    t.fill(c.layer_03)
                }
            };
            let tabs = row()
                .key("sketch-tabs")
                .w_full()
                .h(18.0)
                .gap(3.0)
                .px(5.0)
                .center_y()
                .fill(c.layer_02)
                .border_sides([0.0, 0.0, 0.5, 0.0], c.border_muted);
            let tabs = (0..3).fold(tabs, |r, i| r.child(tab(i == 0)));
            frame(col().child(tabs).child(el().grow(1.0)))
        }
        NavSketch::Sidebar => {
            let list = col()
                .key("sketch-list")
                .w(38.0)
                .h_full()
                .px(4.0)
                .py(5.0)
                .gap(3.0)
                .fill(c.layer_02)
                .border_sides([0.0, 0.5, 0.0, 0.0], c.border_muted);
            let tab_row = |on: bool| {
                let r = row().h(7.0).w_full().center_y();
                if on {
                    return r.child(active(el().w_full().h(5.0).radius(2.0), c.layer_04));
                }
                r.px(2.0)
                    .gap(3.0)
                    .child(el().size(4.0, 4.0).radius(1.0).fill(c.layer_04))
                    .child(el().h(2.0).grow(1.0).radius(1.0).fill(c.layer_04))
            };
            let list = (0..4).fold(list, |l, i| l.child(tab_row(i == 1)));
            frame(row().child(list).child(el().grow(1.0)))
        }
    }
}

fn nav_mode_card<F>(k: &Kit, key: &str, label: &str, sketch: NavSketch, checked: bool, on: F) -> El
where
    F: Fn(&mut App) + 'static,
{
    let c = &k.c;
    let name = text(label.to_string())
        .font(TextStyle::new(12.0, 500.0).lh(16.0))
        .color(if checked { c.text_base } else { c.text_muted })
        .w_full()
        .shrink()
        .min_w(0.0)
        .align(Align::Center)
        .max_lines(2);
    let body = col()
        .w_full()
        .shrink()
        .min_w(0.0)
        .radius(8.0)
        .clip_soft(8.0)
        .child(
            col()
                .key("sketch-box")
                .w_full()
                .px(10.0)
                .pt(10.0)
                .a11y_hidden()
                .child(nav_card_preview(k, sketch, checked)),
        )
        .child(
            row()
                .key("name")
                .w_full()
                .px(8.0)
                .pt(4.0)
                .pb(8.0)
                .center()
                .child(name),
        );
    let mut card = el()
        .key(key)
        .role("radio")
        .label(label.to_string())
        .focusable(true)
        .focus_selected(checked)
        .focus_ring(2.0, 1.0, c.border_focus)
        .w(NAV_CARD_W)
        .shrink()
        .min_w(0.0)
        .radius(8.0)
        .fill(c.bg_base)
        .cursor(Cursor::Pointer)
        .on_press(on)
        .child(body);
    if checked {
        card = card.border(2.0, c.border_strong).child(nav_card_check(k));
    } else {
        card = card.border(1.0, c.border_muted).hover(c.hover);
    }
    card
}

fn nav_mode_row(k: &Kit, current_topbar: bool) -> El {
    let sidebar = nav_mode_card(
        k,
        "settings-tab-layout-sidebar",
        "Sidebar",
        NavSketch::Sidebar,
        !current_topbar,
        |s| s.update_settings(|st| st.tab_layout = "sidebar".into()),
    );
    let topbar = nav_mode_card(
        k,
        "settings-tab-layout-topbar",
        "Top bar",
        NavSketch::TopBar,
        current_topbar,
        |s| s.update_settings(|st| st.tab_layout = "topbar".into()),
    );
    setting_row(
        k,
        "tab-layout",
        "Navigation",
        "Show open sessions as a list in the sidebar or as tabs across the top bar.",
        row()
            .key("settings-tab-layout")
            .role("radiogroup")
            .label("Navigation")
            .gap(10.0)
            .center_y()
            .child(sidebar)
            .child(topbar),
    )
}

fn settings_layout(s: &App, k: &Kit, overlays: &mut Vec<El>) -> El {
    let st = &s.store.settings;
    let side_cur = if st.sidebar_side == "right" {
        "right"
    } else {
        "left"
    };
    let side_opts = [
        SelectOption::new("left", "Left"),
        SelectOption::new("right", "Right"),
    ];
    let side = Select::options("settings-sidebar-side", &side_opts)
        .current(Some(side_cur))
        .label("Sidebar side")
        .open_state(&s.select_side, |s: &mut App| &mut s.select_side)
        .on_choose(|s: &mut App, id: &str, _: &mut Tx| {
            let v = if id == "right" { "right" } else { "left" };
            s.update_settings(|st| st.sidebar_side = v.to_string());
        })
        .build(k, overlays);
    settings_card(
        k,
        "settings-list",
        vec![
            nav_mode_row(k, s.top_bar_tabs()),
            setting_row(
                k,
                "sidebar-side",
                "Sidebar side",
                "Place the sidebar on the left or right of the window. Sessions, saved connections and the Home form stay where they are.",
                side,
            ),
            setting_row(
                k,
                "sidebar-launch",
                "Sidebar on launch",
                "Start with the sidebar expanded. Toggling the sidebar also updates this.",
                setting_switch(k, "settings-sidebar-launch", st.sidebar_open, |s| {
                    let open = !s.store.settings.sidebar_open;
                    s.set_sidebar_open(open);
                }),
            ),
            setting_row(
                k,
                "compact-rows",
                "Compact rows",
                "Use denser rows across the sidebar and recent connections, covering more at once.",
                setting_switch(k, "settings-compact-rows", st.compact_rows, |s| {
                    s.update_settings(|st| st.compact_rows = !st.compact_rows);
                }),
            ),
            setting_row(
                k,
                "compact-avatars",
                "Show avatars in compact rows",
                "Keep the letter tiles beside compact sidebar and recent rows; turn off for a text-only list.",
                setting_switch_opt(
                    k,
                    "settings-compact-avatars",
                    st.compact_show_avatars,
                    !st.compact_rows,
                    |s| {
                        if s.store.settings.compact_rows {
                            s.update_settings(|st| {
                                st.compact_show_avatars = !st.compact_show_avatars
                            });
                        }
                    },
                ),
            ),
            setting_row(
                k,
                "compact-details",
                "Show recent details in compact rows",
                "Show the address and relative time beside compact recent connections.",
                setting_switch_opt(
                    k,
                    "settings-compact-details",
                    st.compact_show_details,
                    !st.compact_rows,
                    |s| {
                        if s.store.settings.compact_rows {
                            s.update_settings(|st| {
                                st.compact_show_details = !st.compact_show_details
                            });
                        }
                    },
                ),
            ),
            setting_row(
                k,
                "session-footer",
                "Session footer",
                "Show the thin hint and resolution strip under a connected session.",
                setting_switch(k, "settings-session-footer", st.show_session_footer, |s| {
                    s.update_settings(|st| st.show_session_footer = !st.show_session_footer);
                }),
            ),
        ],
    )
}

fn keycaps(k: &Kit, keys: &[String]) -> El {
    let c = &k.c;
    let mut r = row().gap(6.0).center_y();
    for key in keys {
        r = r.child(
            row()
                .h(24.0)
                .px(8.0)
                .radius(5.0)
                .fill(c.layer_02)
                .border(1.0, c.border_base)
                .center()
                .child(
                    text(key.clone())
                        .font(TextStyle::new(12.0, 530.0).lh(16.0))
                        .color(c.text_muted),
                ),
        );
    }
    r
}

fn settings_shortcuts(k: &Kit) -> El {
    let primary = if cfg!(target_os = "macos") {
        "⌘"
    } else {
        "Ctrl+"
    };
    settings_card(
        k,
        "settings-list",
        vec![
            setting_row(
                k,
                "shortcut-new",
                "New connection",
                "Open an empty connect form from anywhere.",
                keycaps(k, &[format!("{primary}N")]),
            ),
            setting_row(
                k,
                "shortcut-settings",
                "Open settings",
                "Show this Settings screen; Escape or Back to app returns.",
                keycaps(k, &[format!("{primary},")]),
            ),
            setting_row(
                k,
                "shortcut-zoom-in",
                "Zoom in",
                "Make text and controls larger across the app.",
                keycaps(k, &[format!("{primary}+")]),
            ),
            setting_row(
                k,
                "shortcut-zoom-out",
                "Zoom out",
                "Make text and controls smaller across the app.",
                keycaps(k, &[format!("{primary}-")]),
            ),
            setting_row(
                k,
                "shortcut-zoom-reset",
                "Reset zoom",
                "Return the interface to 100 %.",
                keycaps(k, &[format!("{primary}0")]),
            ),
            setting_row(
                k,
                "shortcut-close",
                "Close session",
                "Disconnect and close the active session.",
                keycaps(k, &[format!("{primary}W")]),
            ),
            setting_row(
                k,
                "shortcut-back",
                "Back to app",
                "Leave Settings and return to the previous view.",
                keycaps(k, &["Esc".to_string()]),
            ),
        ],
    )
}

fn value_text(k: &Kit, value: &str) -> El {
    text(value.to_string())
        .font(SET_UI)
        .color(k.c.text_base)
        .selectable(true)
}

fn settings_about(s: &App, k: &Kit) -> El {
    let c = &k.c;
    let current = update::current_version();
    let hero = row()
        .key("settings-about-hero")
        .w_full()
        .gap(14.0)
        .center_y()
        .child(mark(36.0, brand_ink(s.is_dark())))
        .child(
            col()
                .gap(4.0)
                .child(
                    text("Framyne")
                        .font(TextStyle::new(18.0, 500.0).lh(24.0).tracking(-0.3))
                        .color(c.text_base),
                )
                .child(
                    text("Remote screens, beautifully framed.")
                        .font(SET_UI)
                        .color(c.text_muted),
                ),
        );
    let check = |label: &str| {
        button(
            k,
            "about-check-updates",
            label,
            ButtonVariant::Neutral,
            ControlSize::Regular,
            |s| s.check_for_updates(),
        )
    };
    let (update_desc, update_control) = match &s.update {
        UpdateStatus::Idle => (
            "Check GitHub for the latest Framyne release.".to_string(),
            check("Check for updates"),
        ),
        UpdateStatus::Checking => (
            "Checking GitHub for the latest release…".to_string(),
            Button::new("Checking…".to_string())
                .variant(ButtonVariant::Neutral)
                .control_size(ControlSize::Regular)
                .disabled(true)
                .build(k)
                .key("about-check-updates"),
        ),
        UpdateStatus::UpToDate { latest } => (
            format!("You're up to date. The latest release on GitHub is {latest}."),
            check("Check again"),
        ),
        UpdateStatus::Available { latest, .. } => (
            format!(
                "Framyne {latest} is available on GitHub Releases. Download it for your platform."
            ),
            row()
                .key("about-update-actions")
                .gap(8.0)
                .center_y()
                .child(check("Check again"))
                .child(button(
                    k,
                    "about-download-update",
                    "Download update",
                    ButtonVariant::Submit,
                    ControlSize::Regular,
                    |s| {
                        s.open_update_page();
                    },
                )),
        ),
        UpdateStatus::Failed { message } => (
            format!("Couldn't check for updates. {message}"),
            check("Try again"),
        ),
    };
    let rows = vec![
        setting_row(
            k,
            "about-version",
            "Version",
            "The version of Framyne you are running.",
            value_text(k, current),
        ),
        setting_row(k, "about-updates", "Updates", &update_desc, update_control),
        setting_row(
            k,
            "about-fonts",
            "Fonts",
            "Outfit, SIL Open Font License 1.1.",
            value_text(k, "OFL 1.1"),
        ),
        setting_row(
            k,
            "about-license",
            "License",
            "Framyne is open source under the MIT License.",
            value_text(k, "MIT"),
        ),
        setting_row(
            k,
            "about-source",
            "Source",
            "github.com/Tayvarn/Framyne",
            value_text(k, "GitHub"),
        ),
    ];
    col()
        .w_full()
        .gap(24.0)
        .child(hero)
        .child(settings_card(k, "settings-list", rows))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::App;
    use rune::{Env, Runtime};

    fn demo() -> App {
        let mut a = App::for_test();
        a.now = 5.0;
        a.now_unix = 1_700_000_500;
        a.store.save_connection(
            "Studio Mac",
            "vnc://studio-mac.local:5900",
            "studio-mac.local:5900",
        );
        a.store
            .save_connection("Build box", "vnc://10.0.0.4:5901", "10.0.0.4:5901");
        a.store.record_history(
            "Studio Mac",
            "vnc://studio-mac.local:5900",
            1_700_000_480,
            true,
        );
        a.store
            .record_history("Lab box", "vnc://192.168.1.50:5900", 1_699_999_500, false);
        a
    }

    fn runtime(app: App) -> Runtime<App> {
        let mut rt = Runtime::new(
            app,
            view,
            (1180.0, 760.0),
            Env {
                system_dark: true,
                scale: 1.0,
            },
        );
        rt.frame(0.0);
        rt
    }

    #[test]
    fn home_renders_with_empty_and_populated_state() {
        let mut rt = runtime(App::for_test());
        assert!(rt.find("url").is_some());
        assert!(rt.find("connect").is_some());
        assert!(rt.find("saved-0").is_none());
        rt.frame(1.0 / 60.0);
        let rt = runtime(demo());
        assert!(rt.find("saved-0").is_some());
        assert!(rt.find("saved-1").is_some());
        assert!(rt.find("recent-0").is_some());
        assert!(rt.find("recent-1").is_some());
        assert!(rt.find("clear-history").is_some());
    }

    #[test]
    fn home_click_on_saved_connection_opens_a_connecting_session() {
        let mut rt = runtime(demo());
        let (x, y) = rt.find("saved-open-0").expect("saved card");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.sessions.len(), 1);
        assert_eq!(rt.state.sessions[0].title, "Studio Mac");
        assert!(rt.find("cancel-connecting").is_some());
        assert!(rt.find("session-open-1").is_some());
    }

    #[test]
    fn home_remove_saved_does_not_open_a_session() {
        let mut rt = runtime(demo());
        // Deleting lives under the three-dot menu, not as a bare trash button on the row.
        assert!(rt.find("saved-remove-0").is_none());
        click_key(&mut rt, "saved-menu-0-trigger");
        assert!(rt.find("saved-menu-connect-0").is_some());
        click_key(&mut rt, "saved-menu-delete-0");
        rt.frame(1.0 / 60.0);
        assert!(rt.state.sessions.is_empty());
        assert_eq!(rt.state.store.connections.len(), 1);
        assert_eq!(rt.state.store.connections[0].name, "Build box");
        assert_eq!(rt.state.saved_menu, None);
        assert!(rt.find("saved-menu-delete-0").is_none());
    }

    #[test]
    fn saved_connection_menu_renames_through_a_dialog() {
        let mut rt = runtime(demo());
        click_key(&mut rt, "saved-menu-0-trigger");
        assert!(rt.find("saved-menu-rename-0").is_some());
        click_key(&mut rt, "saved-menu-rename-0");
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.saved_menu, None);
        assert!(rt.state.rename.is_some());
        assert!(rt.find("rename-name").is_some());
        assert!(rt.find("rename-submit").is_some());
        assert!(rt.find("rename-cancel").is_some());

        // Submitting a blank name shows a validation error and leaves the dialog open.
        let mut blank = rune::TextEdit::new("");
        blank.text = "   ".into();
        rt.state.rename.as_mut().unwrap().name = blank;
        rt.frame(0.0);
        click_key(&mut rt, "rename-submit");
        assert!(rt.state.rename.is_some());
        let dialog = rt.state.rename.as_ref().unwrap();
        assert!(dialog.error.contains("Enter a name"));
        assert_eq!(rt.state.store.connections[0].name, "Studio Mac");
        assert!(rt.find("rename-name").is_some());

        // A valid name closes the dialog, updates the saved connection, and renames the row.
        let mut renamed = rune::TextEdit::new("");
        renamed.text = "  Design Studio  ".into();
        rt.state.rename.as_mut().unwrap().name = renamed;
        rt.frame(0.0);
        click_key(&mut rt, "rename-submit");
        rt.frame(1.0 / 60.0);
        assert!(rt.state.rename.is_none());
        assert_eq!(rt.state.store.connections[0].name, "Design Studio");
        assert!(rt.find("rename-name").is_none());
        assert_eq!(rt.state.sessions.len(), 0, "renaming opens no session");
    }

    #[test]
    fn saved_connection_menu_edits_logo_through_a_dialog() {
        let mut rt = runtime(demo());
        let original = element_fill(&rt, "saved-avatar-0");
        click_key(&mut rt, "saved-menu-0-trigger");
        let rename = rt.find("saved-menu-rename-0").expect("rename item");
        let edit = rt.find("saved-menu-edit-0").expect("edit item");
        assert!(
            edit.1 > rename.1,
            "Edit sits below Rename in the three-dot menu"
        );
        click_key(&mut rt, "saved-menu-edit-0");
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.saved_menu, None);
        assert!(rt.state.edit_logo.is_some());
        assert!(rt.find("edit-logo-icon").is_some());
        assert!(rt.find("edit-logo-color").is_some());
        assert!(rt.find("edit-logo-preview").is_some());
        assert!(rt.find("edit-logo-reset").is_some());
        assert!(rt.find("edit-logo-cancel").is_some());
        assert!(rt.find("edit-logo-save").is_some());

        // Editing the icon and colour updates the preview live.
        rt.update(|s, _| {
            let dialog = s.edit_logo.as_mut().unwrap();
            dialog.icon = rune::TextEdit::new("🚀");
            dialog.color = 0x123456;
        });
        for _ in 0..60 {
            rt.frame(1.0 / 60.0);
        }
        let preview = element_fill(&rt, "edit-logo-preview");
        let expected = Color::srgb(0x123456);
        assert!(
            (preview.0 - expected.r).abs() < 1e-5,
            "preview {preview:?} expected {expected:?} dialog {:?}",
            rt.state.edit_logo.as_ref().map(|d| d.color)
        );
        assert!(
            (preview.1 - expected.g).abs() < 1e-5,
            "preview {preview:?} expected {expected:?}"
        );
        assert!(
            (preview.2 - expected.b).abs() < 1e-5,
            "preview {preview:?} expected {expected:?}"
        );

        // Escape cancels the dialog and leaves the saved connection alone.
        rt.key(rune::KeyEvent {
            key: Key::Escape,
            mods: rune::Mods::default(),
        });
        rt.frame(1.0 / 60.0);
        assert!(rt.state.edit_logo.is_none());
        assert_eq!(rt.state.store.connections[0].icon, None);
        assert_eq!(rt.state.store.connections[0].color, None);

        // Saving a custom logo restyles the saved row and the connection's other tiles.
        click_key(&mut rt, "saved-menu-0-trigger");
        click_key(&mut rt, "saved-menu-edit-0");
        rt.frame(1.0 / 60.0);
        rt.update(|s, _| {
            let dialog = s.edit_logo.as_mut().unwrap();
            dialog.icon = rune::TextEdit::new("🚀");
            dialog.color = 0x123456;
        });
        rt.frame(1.0 / 60.0);
        click_key(&mut rt, "edit-logo-save");
        for _ in 0..60 {
            rt.frame(1.0 / 60.0);
        }
        assert!(rt.state.edit_logo.is_none());
        assert_eq!(rt.state.store.connections[0].icon.as_deref(), Some("🚀"));
        assert_eq!(rt.state.store.connections[0].color, Some(0x123456));
        let saved = element_fill(&rt, "saved-avatar-0");
        assert!((saved.0 - expected.r).abs() < 1e-5);
        assert!((saved.1 - expected.g).abs() < 1e-5);
        assert!((saved.2 - expected.b).abs() < 1e-5);

        // Reset restores the automatic logo, and saving it clears the custom fields.
        click_key(&mut rt, "saved-menu-0-trigger");
        click_key(&mut rt, "saved-menu-edit-0");
        rt.frame(1.0 / 60.0);
        click_key(&mut rt, "edit-logo-reset");
        let dialog = rt.state.edit_logo.as_ref().expect("still editing");
        assert!(dialog.icon.text.is_empty());
        assert_eq!(
            dialog.color,
            crate::store::default_logo_color("vnc://studio-mac.local:5900")
        );
        click_key(&mut rt, "edit-logo-save");
        for _ in 0..60 {
            rt.frame(1.0 / 60.0);
        }
        assert!(rt.state.edit_logo.is_none());
        assert_eq!(rt.state.store.connections[0].icon, None);
        assert_eq!(rt.state.store.connections[0].color, None);
        let restored = element_fill(&rt, "saved-avatar-0");
        assert!((restored.0 - original.0).abs() < 1e-5);
        assert!((restored.1 - original.1).abs() < 1e-5);
        assert!((restored.2 - original.2).abs() < 1e-5);
    }

    #[test]
    fn saved_menu_edit_logo_owns_the_keyboard_and_cancels() {
        let mut rt = app_runtime(demo());
        rt.frame(0.0);
        click_key(&mut rt, "saved-menu-0-trigger");
        click_key(&mut rt, "saved-menu-edit-0");
        rt.frame(1.0 / 60.0);
        assert!(rt.state.edit_logo.as_ref().unwrap().icon.focused);
        rt.key(rune::KeyEvent {
            key: Key::Command(','),
            mods: rune::Mods {
                cmd: true,
                ..rune::Mods::default()
            },
        });
        rt.frame(1.0 / 60.0);
        assert!(!rt.state.settings_open);
        assert!(rt.state.edit_logo.is_some());
        click_key(&mut rt, "edit-logo-cancel");
        rt.frame(1.0 / 60.0);
        assert!(rt.state.edit_logo.is_none());
        assert_eq!(rt.state.store.connections[0].icon, None);
    }

    #[test]
    fn connection_tiles_match_across_sessions_saved_and_recent() {
        let mut a = demo();
        let id = a.push_demo_session(
            "vnc://studio-mac.local:5900",
            "Studio Mac",
            Status::Connected { at: 5.0 },
            false,
        );
        a.active = None;
        let mut rt = runtime(a);
        let saved = element_fill(&rt, "saved-avatar-0");
        let session = element_fill(&rt, &format!("session-avatar-{id}"));
        let recent = element_fill(&rt, "recent-avatar-1");
        for other in [session, recent] {
            assert!(
                (saved.0 - other.0).abs() < 1e-5,
                "red {saved:?} vs {other:?}"
            );
            assert!(
                (saved.1 - other.1).abs() < 1e-5,
                "green {saved:?} vs {other:?}"
            );
            assert!(
                (saved.2 - other.2).abs() < 1e-5,
                "blue {saved:?} vs {other:?}"
            );
        }
        // A custom logo set on the saved connection reaches the session and history tiles too.
        rt.update(|s, _| {
            assert!(s.store.set_connection_logo(0, Some("★"), Some(0x123456)));
        });
        for _ in 0..60 {
            rt.frame(1.0 / 60.0);
        }
        let expected = Color::srgb(0x123456);
        for key in [
            "saved-avatar-0".to_string(),
            format!("session-avatar-{id}"),
            "recent-avatar-1".to_string(),
        ] {
            let fill = element_fill(&rt, &key);
            assert!((fill.0 - expected.r).abs() < 1e-5, "{key}: {fill:?}");
            assert!((fill.1 - expected.g).abs() < 1e-5, "{key}: {fill:?}");
            assert!((fill.2 - expected.b).abs() < 1e-5, "{key}: {fill:?}");
        }
    }

    #[test]
    fn rename_dialog_cancels_on_escape_and_cancel_button() {
        let mut rt = runtime(demo());
        click_key(&mut rt, "saved-menu-0-trigger");
        click_key(&mut rt, "saved-menu-rename-0");
        rt.frame(1.0 / 60.0);
        assert!(rt.state.rename.is_some());
        rt.key(rune::KeyEvent {
            key: Key::Escape,
            mods: rune::Mods::default(),
        });
        rt.frame(1.0 / 60.0);
        assert!(rt.state.rename.is_none());
        assert_eq!(rt.state.store.connections[0].name, "Studio Mac");

        click_key(&mut rt, "saved-menu-0-trigger");
        click_key(&mut rt, "saved-menu-rename-0");
        rt.frame(1.0 / 60.0);
        click_key(&mut rt, "rename-cancel");
        assert!(rt.state.rename.is_none());
        assert_eq!(rt.state.store.connections[0].name, "Studio Mac");
    }

    #[test]
    fn rename_dialog_focuses_the_name_and_owns_the_keyboard() {
        let mut rt = app_runtime(demo());
        rt.frame(0.0);
        click_key(&mut rt, "saved-menu-0-trigger");
        click_key(&mut rt, "saved-menu-rename-0");
        rt.frame(1.0 / 60.0);
        let dialog = rt.state.rename.as_ref().expect("rename dialog");
        assert!(dialog.name.focused, "the name field is focused on open");
        assert_eq!(dialog.name.selected(), "Studio Mac");

        // Window shortcuts do not fire behind the modal dialog.
        rt.key(rune::KeyEvent {
            key: Key::Command(','),
            mods: rune::Mods {
                cmd: true,
                ..rune::Mods::default()
            },
        });
        rt.frame(1.0 / 60.0);
        assert!(!rt.state.settings_open);
        assert!(rt.state.rename.is_some());

        // Escape closes only the dialog.
        rt.key(rune::KeyEvent {
            key: Key::Escape,
            mods: rune::Mods::default(),
        });
        rt.frame(1.0 / 60.0);
        assert!(rt.state.rename.is_none());
        assert!(!rt.state.settings_open);

        // Enter in the focused name field submits the new name.
        click_key(&mut rt, "saved-menu-0-trigger");
        click_key(&mut rt, "saved-menu-rename-0");
        rt.frame(1.0 / 60.0);
        {
            let d = rt.state.rename.as_mut().expect("rename dialog");
            d.name = rune::TextEdit::new("Design Studio");
        }
        rt.frame(1.0 / 60.0);
        rt.key(rune::KeyEvent {
            key: Key::Enter,
            mods: rune::Mods::default(),
        });
        rt.frame(1.0 / 60.0);
        assert!(rt.state.rename.is_none());
        assert_eq!(rt.state.store.connections[0].name, "Design Studio");
    }

    #[test]
    fn saved_connection_menu_connects_and_closes_on_escape() {
        let mut rt = runtime(demo());
        click_key(&mut rt, "saved-menu-0-trigger");
        assert_eq!(rt.state.saved_menu, Some(0));
        assert!(rt.find("saved-menu-connect-0").is_some());
        // Escape dismisses the menu without removing anything.
        rt.key(rune::KeyEvent {
            key: Key::Escape,
            mods: rune::Mods::default(),
        });
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.saved_menu, None);
        assert_eq!(rt.state.store.connections.len(), 2);
        assert!(rt.find("saved-menu-connect-0").is_none());
        // Connect from the menu opens a session and closes the menu.
        click_key(&mut rt, "saved-menu-0-trigger");
        click_key(&mut rt, "saved-menu-connect-0");
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.saved_menu, None);
        assert_eq!(rt.state.sessions.len(), 1);
        assert_eq!(rt.state.sessions[0].title, "Studio Mac");
        assert!(rt.find("saved-menu-connect-0").is_none());
    }

    #[test]
    fn saved_connection_menu_disconnects_when_already_connected() {
        let mut a = demo();
        a.connect_saved(0);
        let id = a.sessions[0].id;
        a.on_worker_event(
            id,
            crate::session::WorkerEvent::Ready {
                width: 64,
                height: 48,
                name: "Studio".into(),
            },
        );
        let mut rt = runtime(a);
        click_key(&mut rt, "saved-menu-0-trigger");
        rt.frame(1.0 / 60.0);
        click_key(&mut rt, "saved-menu-connect-0");
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.saved_menu, None);
        assert!(rt.state.sessions.is_empty());
        assert_eq!(rt.state.store.connections.len(), 2);
    }

    #[test]
    fn interactive_controls_show_pointer_and_disabled_controls_not_allowed() {
        let mut rt = runtime(demo());
        let cursor_at = |rt: &mut Runtime<App>, key: &str| {
            let (x, y) = rt.find(key).unwrap_or_else(|| panic!("missing {key}"));
            rt.pointer_move(x, y);
            rt.frame(1.0 / 60.0);
            rt.cursor()
        };
        // Kit buttons, clickable rows and the three-dot menu trigger show a pointing hand.
        assert_eq!(cursor_at(&mut rt, "connect"), Cursor::Pointer);
        assert_eq!(cursor_at(&mut rt, "recent-0"), Cursor::Pointer);
        assert_eq!(cursor_at(&mut rt, "saved-menu-0-trigger"), Cursor::Pointer);
        assert_eq!(cursor_at(&mut rt, "home"), Cursor::Pointer);
        // Text fields keep their I-beam cursor.
        assert_eq!(cursor_at(&mut rt, "url"), Cursor::Text);
        // Empty panel space keeps the default arrow.
        rt.pointer_move(1000.0, 700.0);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.cursor(), Cursor::Default);
        // A disabled control shows the barred circle.
        let mut a = App::for_test();
        a.open_settings(SettingsPage::General);
        let mut rt = runtime(a);
        assert_eq!(
            cursor_at(&mut rt, "settings-clear-history"),
            Cursor::NotAllowed
        );
        // Enabled controls on the same page show the pointer.
        assert_eq!(
            cursor_at(&mut rt, "settings-remember-default"),
            Cursor::Pointer
        );
    }

    #[test]
    fn hide_local_cursor_setting_toggles_and_hides_the_pointer_over_connected_screens() {
        // The General switch updates the preference.
        let mut a = demo();
        a.open_settings(SettingsPage::General);
        let mut rt = runtime(a);
        assert!(!rt.state.store.settings.hide_local_cursor);
        click_key(&mut rt, "settings-hide-local-cursor");
        assert!(rt.state.store.settings.hide_local_cursor);
        click_key(&mut rt, "settings-hide-local-cursor");
        assert!(!rt.state.store.settings.hide_local_cursor);

        // Off by default: the remote screen keeps the normal arrow cursor.
        let mut rt = shared_runtime(connected_demo());
        rt.frame(0.0);
        let (x, y) = rt.find("screen").expect("remote screen");
        rt.pointer_move(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.cursor(), Cursor::Default);

        // On: the pointer is hidden over the remote screen, but returns over the session chrome.
        rt.update(|s, _| s.update_settings(|st| st.hide_local_cursor = true));
        rt.pointer_move(x + 8.0, y + 8.0);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.cursor(), Cursor::Hidden);
        let (hx, hy) = rt.find("disconnect").expect("session header control");
        rt.pointer_move(hx, hy);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.cursor(), Cursor::Pointer);

        // The pop-out window follows the same setting over its remote surface.
        rt.pointer_move(x, y);
        rt.frame(1.0 / 60.0);
        click_key(&mut rt, "popout-toggle");
        let popout = rt.with_window("session-1", |w| {
            w.frame(1.0 / 60.0);
            let (px, py) = w.find("popout-screen").expect("popout remote screen");
            w.pointer_move(px, py);
            w.frame(1.0 / 60.0);
            w.cursor()
        });
        assert_eq!(popout, Some(Cursor::Hidden));

        // Turning the setting off restores the local pointer immediately.
        rt.update(|s, _| s.update_settings(|st| st.hide_local_cursor = false));
        let popout = rt.with_window("session-1", |w| {
            w.frame(1.0 / 60.0);
            let (px, py) = w.find("popout-screen").expect("popout remote screen");
            w.pointer_move(px + 8.0, py + 8.0);
            w.frame(1.0 / 60.0);
            w.cursor()
        });
        assert_eq!(popout, Some(Cursor::Default));
    }

    #[test]
    fn recent_addresses_blur_until_hovered_and_setting_toggles_it() {
        let mut a = demo();
        a.open_settings(SettingsPage::General);
        let mut rt = runtime(a);
        assert!(rt.state.store.settings.blur_recent_addresses);
        click_key(&mut rt, "settings-blur-recent-addresses");
        assert!(!rt.state.store.settings.blur_recent_addresses);
        click_key(&mut rt, "settings-blur-recent-addresses");
        assert!(rt.state.store.settings.blur_recent_addresses);

        // Every recent address starts blurred; hovering a row reveals only its address.
        let mut rt = runtime(demo());
        assert!(element_blur(&rt, "recent-address-0") > 0.0);
        assert!(element_blur(&rt, "recent-address-1") > 0.0);
        let (x, y) = rt.find("recent-0").expect("recent row");
        rt.pointer_move(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.recent_hover, Some(0));
        assert_eq!(element_blur(&rt, "recent-address-0"), 0.0);
        assert!(element_blur(&rt, "recent-address-1") > 0.0);

        let (x1, y1) = rt.find("recent-1").expect("second recent row");
        rt.pointer_move(x1, y1);
        rt.frame(1.0 / 60.0);
        assert!(element_blur(&rt, "recent-address-0") > 0.0);
        assert_eq!(element_blur(&rt, "recent-address-1"), 0.0);

        let (hx, hy) = rt.find("home-search").expect("search field");
        rt.pointer_move(hx, hy);
        rt.frame(1.0 / 60.0);
        assert!(element_blur(&rt, "recent-address-0") > 0.0);
        assert!(element_blur(&rt, "recent-address-1") > 0.0);

        // Turning the setting off shows every address without hovering.
        rt.update(|s, _| {
            s.update_settings(|st| st.blur_recent_addresses = false);
        });
        rt.frame(0.0);
        assert_eq!(element_blur(&rt, "recent-address-0"), 0.0);
        assert_eq!(element_blur(&rt, "recent-address-1"), 0.0);
    }

    #[test]
    fn form_remember_password_is_enabled_only_when_a_password_is_entered() {
        let mut rt = runtime(App::for_test());
        let cursor_at = |rt: &mut Runtime<App>, key: &str| {
            let (x, y) = rt.find(key).unwrap_or_else(|| panic!("missing {key}"));
            rt.pointer_move(x, y);
            rt.frame(1.0 / 60.0);
            rt.cursor()
        };
        // With an empty password there is nothing to remember, so the switch is disabled.
        assert_eq!(cursor_at(&mut rt, "form-remember"), Cursor::NotAllowed);
        assert!(rt.state.form.remember);
        click_key(&mut rt, "form-remember");
        assert!(rt.state.form.remember);
        // Entering a password enables the switch and lets it toggle.
        rt.update(|s, _| {
            s.form.password.text = "pw".into();
        });
        rt.frame(1.0 / 60.0);
        assert_eq!(cursor_at(&mut rt, "form-remember"), Cursor::Pointer);
        click_key(&mut rt, "form-remember");
        assert!(!rt.state.form.remember);
        click_key(&mut rt, "form-remember");
        assert!(rt.state.form.remember);
        // Clearing the password disables it again.
        rt.update(|s, _| {
            s.form.password.text.clear();
        });
        rt.frame(1.0 / 60.0);
        assert_eq!(cursor_at(&mut rt, "form-remember"), Cursor::NotAllowed);
    }

    #[test]
    fn zoom_shortcuts_change_the_interface_zoom_and_shortcuts_page_lists_them() {
        let mut rt = app_runtime(demo());
        rt.frame(0.0);
        let mods = rune::Mods {
            cmd: true,
            ..rune::Mods::default()
        };
        let key = |key| rune::KeyEvent { key, mods };
        // With nothing focused, the app-level key handler still receives the shortcut.
        rt.key(key(Key::Command('+')));
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.store.settings.zoom, 110);
        // With a control focused, the root preview receives it before the focused control.
        rt.update(|_, tx| tx.focus("url", false));
        rt.frame(1.0 / 60.0);
        rt.key(key(Key::Command('=')));
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.store.settings.zoom, 120);
        rt.key(key(Key::Command('-')));
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.store.settings.zoom, 110);
        rt.key(key(Key::Command('0')));
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.store.settings.zoom, 100);
        // Without the primary modifier the keys are not zoom shortcuts.
        rt.key(rune::KeyEvent {
            key: Key::Command('-'),
            mods: rune::Mods::default(),
        });
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.store.settings.zoom, 100);
        // The Shortcuts page lists them, and the Appearance select shows the current zoom.
        rt.update(|s, _| s.open_settings(SettingsPage::Shortcuts));
        rt.frame(1.0 / 60.0);
        assert!(rt.find("setting-shortcut-zoom-in").is_some());
        assert!(rt.find("setting-shortcut-zoom-out").is_some());
        assert!(rt.find("setting-shortcut-zoom-reset").is_some());
        rt.key(key(Key::Command('+')));
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.store.settings.zoom, 110);
        rt.update(|s, _| s.open_settings(SettingsPage::Appearance));
        rt.frame(1.0 / 60.0);
        assert!(rt.find("setting-zoom").is_some());
        assert!(rt.find("settings-zoom-trigger").is_some());
    }

    #[test]
    fn settings_general_defaults_apply_to_the_open_form_and_clear_history_works() {
        let mut a = demo();
        a.open_settings(SettingsPage::General);
        let mut rt = runtime(a);
        assert!(rt.state.form.remember);
        assert!(!rt.state.form.save);
        click_key(&mut rt, "settings-remember-default");
        click_key(&mut rt, "settings-save-default");
        rt.frame(1.0 / 60.0);
        assert!(!rt.state.store.settings.remember_default);
        assert!(rt.state.store.settings.save_default);
        // The form the user returns to already reflects the new defaults.
        assert!(!rt.state.form.remember);
        assert!(rt.state.form.save);
        // Clear history empties the list and disables the button.
        assert!(!rt.state.store.history.is_empty());
        click_key(&mut rt, "settings-clear-history");
        rt.frame(1.0 / 60.0);
        assert!(rt.state.store.history.is_empty());
        assert!(rt.state.form.error.is_empty());
        // Back to app lands on Home with the same defaults in the form.
        click_key(&mut rt, "settings-back");
        rt.frame(1.0 / 60.0);
        assert!(rt.find("form-remember").is_some());
        assert!(!rt.state.form.remember);
        assert!(rt.state.form.save);
        assert!(rt.find("recent-0").is_none());
    }

    #[test]
    fn settings_appearance_has_read_only_fonts_and_no_theme_row() {
        let mut a = demo();
        a.open_settings(SettingsPage::Appearance);
        let rt = runtime(a);
        // There is no Theme row (and no single-option select); the fonts are bundled values.
        assert!(rt.find("setting-theme").is_none());
        assert!(rt.find("settings-theme-trigger").is_none());
        assert!(rt.find("setting-ui-font").is_some());
        assert!(rt.find("setting-mono-font").is_none());
        // The real controls stay interactive.
        assert!(rt.find("settings-color-scheme-trigger").is_some());
        assert!(rt.find("settings-font-smoothing").is_some());
        assert!(rt.find("settings-zoom-trigger").is_some());
        assert!(rt.find("settings-reduce-motion-trigger").is_some());
    }

    #[test]
    fn settings_font_smoothing_switch_changes_text_smoothing() {
        let mut a = demo();
        a.open_settings(SettingsPage::Appearance);
        let mut rt = runtime(a);
        assert!(rt.state.store.settings.font_smoothing);
        assert_eq!(
            with_font_smoothing(el(), &rt.state).font_smoothing_value(),
            Some(rune::FontSmoothing::Off)
        );
        assert!(rt.find("setting-font-smoothing").is_some());
        click_key(&mut rt, "settings-font-smoothing");
        rt.frame(1.0 / 60.0);
        assert!(!rt.state.store.settings.font_smoothing);
        assert_eq!(
            with_font_smoothing(el(), &rt.state).font_smoothing_value(),
            Some(rune::FontSmoothing::On)
        );
        // The rail search finds the row through the settings index.
        rt.update(|s, _| {
            s.open_settings(SettingsPage::General);
            s.settings_search = rune::TextEdit::new("font smoothing");
        });
        rt.frame(1.0 / 60.0);
        let idx = SETTINGS_INDEX
            .iter()
            .position(|e| e.title == "Font smoothing")
            .expect("font smoothing in the settings index");
        assert!(rt.find(&format!("settings-result-{idx}")).is_some());
    }

    #[test]
    fn home_empty_submit_shows_inline_validation() {
        let mut rt = runtime(App::for_test());
        let (x, y) = rt.find("connect").expect("connect button");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(rt.state.sessions.is_empty());
        assert!(rt.state.form.error.contains("vnc://"));
    }

    #[test]
    fn session_views_render_for_every_status() {
        // Password prompt.
        let mut a = demo();
        a.connect_saved(0);
        let id = a.sessions[0].id;
        a.on_worker_event(id, crate::session::WorkerEvent::NeedPassword);
        let rt = runtime(a);
        assert!(rt.find("prompt-1").is_some());
        assert!(rt.find("prompt-remember-1").is_some());
        // Failed.
        let mut a = demo();
        a.connect_saved(0);
        let id = a.sessions[0].id;
        a.on_worker_event(
            id,
            crate::session::WorkerEvent::Failed {
                title: "Connection refused".into(),
                message: "The server refused the connection on port 5900.".into(),
                hint: "No VNC server seems to be listening there.".into(),
            },
        );
        let rt = runtime(a);
        assert!(rt.find("failed-retry-1").is_some());
        assert!(rt.find("failed-close-1").is_some());
        // Connected with synthetic pixels.
        let mut a = demo();
        a.connect_saved(0);
        let id = a.sessions[0].id;
        {
            let s = a.session(id).unwrap();
            let mut f = s.frame.lock().unwrap();
            f.fb = crate::framebuffer::Framebuffer::new(64, 48);
            for (i, px) in f.fb.pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                px[0] = (i % 200) as u8;
                px[1] = 60;
                px[2] = 200;
            }
            f.generation += 1;
        }
        a.now = 9.0;
        a.on_worker_event(
            id,
            crate::session::WorkerEvent::Ready {
                width: 64,
                height: 48,
                name: "Studio".into(),
            },
        );
        a.refresh_active_pixels();
        let mut rt = runtime(a);
        assert!(rt.find("screen").is_some());
        assert!(rt.find("disconnect").is_some());
        assert!(rt.find("home").is_some());
        // Back home via the sidebar Home row.
        let (x, y) = rt.find("home").expect("home");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.active, None);
        assert!(rt.find("url").is_some());
    }

    #[test]
    fn settings_renders_every_page_and_navigates() {
        let mut a = demo();
        a.open_settings(SettingsPage::General);
        let mut rt = runtime(a);
        for (page, key) in [
            (SettingsPage::General, "setting-remember-default"),
            (SettingsPage::Appearance, "setting-zoom"),
            (SettingsPage::Layout, "setting-sidebar-side"),
            (SettingsPage::Shortcuts, "setting-shortcut-new"),
            (SettingsPage::About, "setting-about-version"),
        ] {
            let (x, y) = rt
                .find(&format!("settings-nav-{}", page.id()))
                .expect("nav item");
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(1.0 / 60.0);
            assert_eq!(rt.state.settings_page, page);
            assert!(rt.find(key).is_some(), "missing {key}");
            assert!(rt.find("settings-back").is_some());
        }
        // The About page no longer carries an Interface row.
        assert!(rt.find("setting-about-interface").is_none());
        let (x, y) = rt.find("settings-back").expect("back");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(!rt.state.settings_open);
        assert!(rt.find("url").is_some());
    }

    #[test]
    fn settings_controls_change_layout_preferences() {
        let mut a = demo();
        a.open_settings(SettingsPage::Layout);
        let mut rt = runtime(a);
        let (x, y) = rt.find("settings-compact-rows").expect("compact switch");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(rt.state.store.settings.compact_rows);
        let (x, y) = rt.find("settings-sidebar-launch").expect("sidebar switch");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(!rt.state.store.settings.sidebar_open);
        assert!(!rt.state.sidebar_open);
        assert!(rt.find("open-sidebar").is_some());
        // With the sidebar on the right, sidebar and panel swap places and still render.
        rt.state
            .update_settings(|st| st.sidebar_side = "right".into());
        rt.state.open_settings(SettingsPage::Layout);
        rt.frame(1.0 / 60.0);
        assert!(rt.find("sidebar").is_some());
        assert!(rt.find("panel").is_some());
        // Compact rows, a sidebar on the right and a hidden footer still render a connected
        // session cleanly.
        let mut a = demo();
        a.update_settings(|st| {
            st.compact_rows = true;
            st.show_session_footer = false;
            st.sidebar_side = "right".into();
        });
        a.connect_saved(0);
        let id = a.sessions[0].id;
        a.on_worker_event(
            id,
            crate::session::WorkerEvent::Ready {
                width: 64,
                height: 48,
                name: "Studio".into(),
            },
        );
        {
            let s = a.session(id).unwrap();
            let mut f = s.frame.lock().unwrap();
            f.fb = crate::framebuffer::Framebuffer::new(64, 48);
            f.generation += 1;
        }
        a.refresh_active_pixels();
        let rt = runtime(a);
        assert!(rt.find("screen").is_some());
        assert!(rt.find("session-foot").is_none());
    }

    #[test]
    fn sidebar_session_highlight_stops_before_the_close_button() {
        let mut a = demo();
        let first = a.push_demo_session(
            "vnc://studio-mac.local:5900",
            "Studio Mac",
            Status::Connected { at: 5.0 },
            false,
        );
        let second = a.push_demo_session(
            "vnc://10.0.0.4:5901",
            "Build box",
            Status::Connecting {
                stage: "Connecting".into(),
            },
            false,
        );
        let mut rt = runtime(a);
        let kit = kit_for(&rt.state);

        // The selected session fills only its open area, like the saved row's hover state.
        let open = element_effective_fill(&rt, &format!("session-open-{second}"))
            .expect("selected session surface");
        let pressed = kit.c.pressed;
        assert_eq!(
            element_effective_fill(&rt, &format!("session-chip-{second}")),
            None,
            "session wrapper stays clear"
        );
        assert!((open.0 - pressed.r).abs() < 1e-5, "selected red: {open:?}");
        assert!(
            (open.1 - pressed.g).abs() < 1e-5,
            "selected green: {open:?}"
        );
        assert!((open.2 - pressed.b).abs() < 1e-5, "selected blue: {open:?}");
        assert!(
            rt.find(&format!("session-close-{second}")).is_some(),
            "close button stays outside the highlight"
        );

        // Hovering an unselected session likewise leaves its wrapper transparent.
        let (x, y) = rt
            .find(&format!("session-open-{first}"))
            .expect("first session");
        rt.pointer_move(x, y);
        rt.frame(1.0 / 60.0);
        let hovered = element_effective_fill(&rt, &format!("session-open-{first}"))
            .expect("hovered session surface");
        let hover = kit.c.hover;
        assert_eq!(
            element_effective_fill(&rt, &format!("session-chip-{first}")),
            None,
            "session wrapper stays clear on hover"
        );
        assert!((hovered.0 - hover.r).abs() < 1e-5, "hover red: {hovered:?}");
        assert!(
            (hovered.1 - hover.g).abs() < 1e-5,
            "hover green: {hovered:?}"
        );
        assert!(
            (hovered.2 - hover.b).abs() < 1e-5,
            "hover blue: {hovered:?}"
        );
    }

    #[test]
    fn connected_sessions_hide_the_status_dot_in_navigation_and_header() {
        let mut a = demo();
        let connected = a.push_demo_session(
            "vnc://studio-mac.local:5900",
            "Studio Mac",
            Status::Connected { at: 5.0 },
            false,
        );
        let connecting = a.push_demo_session(
            "vnc://10.0.0.4:5901",
            "Build box",
            Status::Connecting {
                stage: "Connecting".into(),
            },
            false,
        );
        a.select_session(connected);
        let rt = runtime(a);
        assert!(rt.find(&format!("session-status-{connected}")).is_none());
        assert!(rt.find(&format!("session-status-{connecting}")).is_some());
        assert!(rt.find("session-header-status").is_none());

        // Top bar tabs hide the connected dot too, but keep the connecting spinner and keep
        // the active tab highlight clear of its close button.
        let mut a = demo();
        let connected = a.push_demo_session(
            "vnc://studio-mac.local:5900",
            "Studio Mac",
            Status::Connected { at: 5.0 },
            false,
        );
        let connecting = a.push_demo_session(
            "vnc://10.0.0.4:5901",
            "Build box",
            Status::Connecting {
                stage: "Connecting".into(),
            },
            false,
        );
        a.select_session(connected);
        a.store.settings.tab_layout = "topbar".into();
        let rt = runtime(a);
        assert!(rt.find(&format!("top-tab-status-{connected}")).is_none());
        assert!(rt.find(&format!("top-tab-status-{connecting}")).is_some());
        let kit = kit_for(&rt.state);
        let open = element_effective_fill(&rt, &format!("top-tab-open-{connected}"))
            .expect("selected tab surface");
        let pressed = kit.c.pressed;
        assert!(
            (open.0 - pressed.r).abs() < 1e-5,
            "selected tab red: {open:?}"
        );
        assert!(
            (open.1 - pressed.g).abs() < 1e-5,
            "selected tab green: {open:?}"
        );
        assert!(
            (open.2 - pressed.b).abs() < 1e-5,
            "selected tab blue: {open:?}"
        );
        assert_eq!(
            element_effective_fill(&rt, &format!("top-tab-{connected}")),
            None,
            "tab wrapper stays clear"
        );
        assert!(rt.find(&format!("top-tab-close-{connected}")).is_some());
    }

    #[test]
    fn tab_layout_setting_switches_between_sidebar_and_top_bar_tabs() {
        let mut a = demo();
        let studio = a.push_demo_session(
            "vnc://studio-mac.local:5900",
            "Studio Mac",
            Status::Connected { at: 5.0 },
            false,
        );
        let build = a.push_demo_session(
            "vnc://10.0.0.4:5901",
            "Build box",
            Status::Connecting {
                stage: "Starting…".into(),
            },
            false,
        );
        let lab = a.push_demo_session(
            "vnc://192.168.1.50:5900",
            "Lab display",
            Status::Failed {
                title: "Connection refused".into(),
                message: "refused".into(),
                hint: "check".into(),
            },
            false,
        );
        a.select_session(studio);
        a.open_settings(SettingsPage::Layout);
        let mut rt = runtime(a);
        assert_eq!(rt.state.store.settings.tab_layout, "sidebar");
        assert!(rt.find("sidebar").is_some());
        assert!(rt.find("top-bar").is_none());
        assert!(rt.find("setting-tab-layout").is_some());
        assert!(rt.find("settings-tab-layout-sidebar").is_some());
        assert!(rt.find("settings-tab-layout-topbar").is_some());

        // Choosing Top bar removes the sidebar and puts session tabs across the top.
        click_key(&mut rt, "settings-tab-layout-topbar");
        assert_eq!(rt.state.store.settings.tab_layout, "topbar");
        assert!(rt.state.top_bar_tabs());
        assert!(rt.find("top-bar").is_some());
        assert!(rt.find("top-bar-tabs").is_some());
        assert!(rt.find("top-bar-actions").is_some());
        assert!(rt.find("top-new-connection").is_some());
        assert!(rt.find("sidebar").is_none());
        assert!(rt.find("open-sidebar").is_none());
        assert!(rt.find(&format!("top-tab-{studio}")).is_some());
        assert!(rt.find(&format!("top-tab-{build}")).is_some());
        assert!(rt.find(&format!("top-tab-{lab}")).is_some());

        // Tabs switch sessions and close them.
        click_key(&mut rt, &format!("top-tab-open-{build}"));
        assert_eq!(rt.state.active, Some(build));
        assert!(!rt.state.settings_open);
        click_key(&mut rt, &format!("top-tab-close-{lab}"));
        assert!(rt.state.session(lab).is_none());
        assert!(rt.find(&format!("top-tab-{lab}")).is_none());

        // Home keeps saved connections available now that the sidebar is hidden.
        click_key(&mut rt, "home");
        assert_eq!(rt.state.active, None);
        assert!(rt.find("home-saved").is_some());
        assert!(rt.find("saved-0").is_some());
        assert!(rt.find("saved-menu-0-trigger").is_some());

        // The top bar Settings button opens Settings and switching back restores the sidebar.
        click_key(&mut rt, "settings");
        assert!(rt.state.settings_open);
        assert_eq!(rt.state.settings_page, SettingsPage::General);
        rt.update(|s, _| s.open_settings(SettingsPage::Layout));
        rt.frame(1.0 / 60.0);
        click_key(&mut rt, "settings-tab-layout-sidebar");
        assert_eq!(rt.state.store.settings.tab_layout, "sidebar");
        assert!(rt.find("sidebar").is_some());
        assert!(rt.find("top-bar").is_none());
    }

    #[test]
    fn top_bar_empty_state_is_centred_and_new_connection_opens_a_fresh_form() {
        // With no sessions, the tab track still fills the bar and centres the placeholder.
        let mut a = demo();
        a.sessions.clear();
        a.store.settings.tab_layout = "topbar".into();
        let rt = runtime(a);
        let track = element_rect(&rt, "top-bar-tabs");
        let placeholder = rt
            .elements()
            .into_iter()
            .find(|e| e.text.as_deref() == Some("No open sessions"))
            .expect("empty tab track placeholder");
        let track_center = track[0] + track[2] / 2.0;
        let text_center = placeholder.rect[0] + placeholder.rect[2] / 2.0;
        assert!(
            (text_center - track_center).abs() < 30.0,
            "empty placeholder is centred in the track: {track:?} vs {:?}",
            placeholder.rect
        );

        // New connection leaves a session and returns to Home with an empty form.
        let mut a = demo();
        a.store.settings.tab_layout = "topbar".into();
        let id = a.push_demo_session(
            "vnc://studio-mac.local:5900",
            "Studio Mac",
            Status::Connected { at: 5.0 },
            false,
        );
        a.select_session(id);
        a.form.url = rune::TextEdit::new("vnc://stale:5900");
        let mut rt = runtime(a);
        click_key(&mut rt, "top-new-connection");
        assert_eq!(rt.state.active, None);
        assert!(!rt.state.settings_open);
        assert!(rt.state.form.url.text.is_empty());
        assert!(rt.find("url").is_some());
        assert!(rt.find("top-bar-tabs").is_some());
    }

    #[test]
    fn top_bar_clears_window_controls_without_moving_the_panel() {
        let mut a = demo();
        a.store.settings.tab_layout = "topbar".into();
        let mut rt = runtime(a);
        let brand_before = element_rect(&rt, "brand");
        let panel_before = element_rect(&rt, "panel");
        rt.set_chrome_insets(rune::ChromeInsets::new(67.0, 0.0, 0.0));
        for _ in 0..60 {
            rt.frame(1.0 / 60.0);
        }
        let brand_after = element_rect(&rt, "brand");
        let panel_after = element_rect(&rt, "panel");
        assert!(
            brand_after[0] >= 67.0,
            "top bar brand clears leading controls: {brand_after:?}"
        );
        assert!(
            (brand_after[1] - brand_before[1]).abs() < 0.5,
            "brand stays on the top bar row: {} -> {}",
            brand_before[1],
            brand_after[1]
        );
        assert!(
            (panel_after[1] - panel_before[1]).abs() < 0.5,
            "panel stays below the top bar: {} -> {}",
            panel_before[1],
            panel_after[1]
        );
    }

    #[test]
    fn compact_rows_tighten_lists_and_control_their_details() {
        // The two companion switches are only active once Compact rows is on.
        let mut a = demo();
        a.open_settings(SettingsPage::Layout);
        let mut rt = runtime(a);
        click_key(&mut rt, "settings-compact-avatars");
        assert!(rt.state.store.settings.compact_show_avatars);
        click_key(&mut rt, "settings-compact-rows");
        assert!(rt.state.store.settings.compact_rows);
        click_key(&mut rt, "settings-compact-avatars");
        click_key(&mut rt, "settings-compact-details");
        assert!(!rt.state.store.settings.compact_show_avatars);
        assert!(!rt.state.store.settings.compact_show_details);

        // Compact rows are measurably shorter in the sidebar and the home list.
        let mut regular = demo();
        let regular_id = regular.push_demo_session(
            "vnc://studio-mac.local:5900",
            "Studio Mac",
            Status::Connected { at: 5.0 },
            true,
        );
        regular.active = None;
        let regular_rt = runtime(regular);
        let regular_recent = element_rect(&regular_rt, "recent-0");
        let regular_saved = element_rect(&regular_rt, "saved-0");

        let mut compact = demo();
        let compact_id = compact.push_demo_session(
            "vnc://studio-mac.local:5900",
            "Studio Mac",
            Status::Connected { at: 5.0 },
            true,
        );
        compact.active = None;
        compact.store.settings.compact_rows = true;
        let mut rt = runtime(compact);
        assert_eq!(regular_id, compact_id);
        let compact_recent = element_rect(&rt, "recent-0");
        let compact_saved = element_rect(&rt, "saved-0");
        let compact_session = element_rect(&rt, &format!("session-chip-{compact_id}"));
        let compact_avatar = element_rect(&rt, "saved-avatar-0");
        assert!(
            compact_recent[3] + 6.0 <= regular_recent[3],
            "compact recent row {} vs {}",
            compact_recent[3],
            regular_recent[3]
        );
        assert!(
            compact_saved[3] + 4.0 <= regular_saved[3],
            "compact saved row {} vs {}",
            compact_saved[3],
            regular_saved[3]
        );
        assert!(
            compact_session[3] + 4.0 <= 32.0,
            "compact session row {}",
            compact_session[3]
        );
        assert_eq!(compact_avatar[3], 14.0);
        assert!(rt.find("recent-address-0").is_some());
        assert!(rt.find("recent-time-0").is_some());

        // Hidden avatars and details leave more room for names while keeping the rows pressable.
        rt.update(|s, _| {
            s.store.settings.compact_show_avatars = false;
            s.store.settings.compact_show_details = false;
        });
        rt.frame(0.0);
        assert!(rt.find("saved-avatar-0").is_none());
        assert!(rt.find(&format!("session-avatar-{compact_id}")).is_none());
        assert!(rt.find("recent-avatar-0").is_none());
        assert!(rt.find("recent-address-0").is_none());
        assert!(rt.find("recent-time-0").is_none());
        assert!(rt.find("recent-0").is_some());
    }

    #[test]
    fn settings_search_finds_rows_and_navigates() {
        let mut a = demo();
        a.open_settings(SettingsPage::General);
        a.settings_search = rune::TextEdit::new("zoom");
        let mut rt = runtime(a);
        let zoom_idx = SETTINGS_INDEX
            .iter()
            .position(|e| e.title == "Zoom")
            .expect("zoom in the settings index");
        let (x, y) = rt
            .find(&format!("settings-result-{zoom_idx}"))
            .expect("zoom result");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.settings_page, SettingsPage::Appearance);
        assert!(rt.state.settings_search.text.is_empty());
        assert!(rt.find("setting-zoom").is_some());
    }

    #[test]
    fn settings_search_matches_home_search_style() {
        let home = runtime(demo());
        let home_fill = element_fill(&home, "home-search");
        let home_rect = element_rect(&home, "home-search");

        let mut a = demo();
        a.open_settings(SettingsPage::General);
        let settings = runtime(a);
        let settings_fill = element_fill(&settings, "settings-search");
        let settings_rect = element_rect(&settings, "settings-search");

        assert_eq!(
            settings_fill, home_fill,
            "settings search box should share the home search fill"
        );
        assert!(
            (settings_rect[3] - home_rect[3]).abs() <= 0.5,
            "settings search height {} vs home search {}",
            settings_rect[3],
            home_rect[3]
        );
    }

    #[test]
    fn settings_zoom_renders_without_breaking_layout() {
        let mut a = demo();
        a.update_settings(|st| {
            st.zoom = 125;
            st.reduce_motion = "on".into();
        });
        let rt = runtime(a);
        assert!(rt.find("connect").is_some());
        assert!(rt.find("settings").is_some());
    }

    #[test]
    fn keyboard_shortcuts_drive_navigation() {
        let mut a = demo();
        let mods = rune::Mods {
            cmd: true,
            ..rune::Mods::NONE
        };
        assert!(shortcut_action(
            &mut a,
            &rune::KeyEvent {
                key: Key::Command(','),
                mods
            }
        ));
        assert!(a.settings_open);
        assert!(shortcut_action(
            &mut a,
            &rune::KeyEvent {
                key: Key::Escape,
                mods: rune::Mods::NONE
            }
        ));
        assert!(!a.settings_open);
        assert!(shortcut_action(
            &mut a,
            &rune::KeyEvent {
                key: Key::Command('n'),
                mods
            }
        ));
        assert_eq!(a.active, None);
        // Close session only acts when a session is active.
        assert!(!shortcut_action(
            &mut a,
            &rune::KeyEvent {
                key: Key::Command('w'),
                mods
            }
        ));
        a.connect_saved(0);
        assert!(shortcut_action(
            &mut a,
            &rune::KeyEvent {
                key: Key::Command('w'),
                mods
            }
        ));
        assert!(a.sessions.is_empty());
    }

    #[test]
    fn settings_selects_open_and_apply_choices() {
        let mut a = demo();
        a.open_settings(SettingsPage::Appearance);
        let mut rt = runtime(a);
        let (x, y) = rt.find("settings-zoom-trigger").expect("zoom trigger");
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(rt.state.select_zoom.is_open());
        let (x, y) = rt.find("settings-zoom-option-110").expect("110% option");
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(!rt.state.select_zoom.is_open());
        assert_eq!(rt.state.store.settings.zoom, 110);
        assert!(rt.find("settings-zoom-trigger").is_some());

        // Reduce motion accepts On/Off/System and stores the key the view reads back.
        let (x, y) = rt
            .find("settings-reduce-motion-trigger")
            .expect("motion trigger");
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        let (x, y) = rt
            .find("settings-reduce-motion-option-on")
            .expect("On option");
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.store.settings.reduce_motion, "on");
        assert!(!rt.state.select_motion.is_open());

        // Layout's sidebar side select flips the sidebar to the right.
        let (x, y) = rt.find("settings-nav-layout").expect("layout nav");
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.settings_page, SettingsPage::Layout);
        let (x, y) = rt
            .find("settings-sidebar-side-trigger")
            .expect("side trigger");
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(rt.state.select_side.is_open());
        let (x, y) = rt
            .find("settings-sidebar-side-option-right")
            .expect("Right option");
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.store.settings.sidebar_side, "right");
        assert!(!rt.state.select_side.is_open());
        // Escape closes an open select before it leaves Settings or clears the search.
        rt.state.settings_search = rune::TextEdit::new("keep me");
        let (x, y) = rt
            .find("settings-sidebar-side-trigger")
            .expect("side trigger");
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(rt.state.select_side.is_open());
        rt.key(rune::KeyEvent {
            key: Key::Escape,
            mods: rune::Mods::NONE,
        });
        rt.frame(1.0 / 60.0);
        assert!(!rt.state.select_side.is_open());
        assert!(rt.state.settings_open);
        assert_eq!(rt.state.settings_search.text, "keep me");
    }

    fn shared_runtime(app: App) -> rune::Runtime<App> {
        let mut spec = rune::AppSpec::<App>::new("Framyne", (1180.0, 760.0), App::for_test, view);
        spec.poll = Some(|s: &mut App, t: f64, tx: &mut Tx| s.poll(t, tx));
        spec.on_key = Some(global_key);
        rune::App::new(spec).with_state(app).headless_runtime(
            (1180.0, 760.0),
            Env {
                system_dark: true,
                scale: 1.0,
            },
        )
    }

    /// A headless runtime wired like the real app's AppSpec (poll and the app-level key
    /// fallback that runs when nothing is focused), without shared windows.
    fn app_runtime(app: App) -> Runtime<App> {
        let mut spec = rune::AppSpec::<App>::new("Framyne", (1180.0, 760.0), App::for_test, view);
        spec.poll = Some(|s: &mut App, t: f64, tx: &mut Tx| s.poll(t, tx));
        spec.on_key = Some(global_key);
        rune::App::new(spec).with_state(app).headless_runtime(
            (1180.0, 760.0),
            Env {
                system_dark: true,
                scale: 1.0,
            },
        )
    }

    fn connected_demo() -> App {
        let mut a = demo();
        a.push_demo_session(
            "vnc://studio-mac.local:5900",
            "Studio Mac",
            Status::Connected { at: 5.0 },
            true,
        );
        a
    }

    fn click_key(rt: &mut rune::Runtime<App>, key: &str) {
        let (x, y) = rt
            .find(key)
            .unwrap_or_else(|| panic!("missing element {key:?}"));
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
    }

    #[test]
    fn popout_window_opens_shows_the_screen_and_docks_back() {
        let mut rt = shared_runtime(connected_demo());
        rt.frame(0.0);
        assert!(rt.find("screen").is_some());
        assert!(rt.find("popout-toggle").is_some());

        click_key(&mut rt, "popout-toggle");
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.shared_window_keys(), vec!["session-1"]);
        assert!(rt.state.sessions[0].popped);
        assert!(rt.find("popped-stage").is_some());
        assert!(rt.find("screen").is_none());

        let first = rt.with_window("session-1", |w| {
            w.frame(1.0 / 60.0);
            (
                w.find("popout-screen").is_some(),
                w.find("popout-chrome").is_some(),
                w.find("popout-fullscreen").is_some(),
                w.find("popout-dock").is_some(),
                w.find("popout-status").is_none(),
                w.window_key().map(str::to_string),
            )
        });
        assert_eq!(
            first,
            Some((true, true, true, true, true, Some("session-1".into())))
        );

        // Full screen and F11 are harmless in headless runs; the window keeps its screen.
        let still_there = rt.with_window("session-1", |w| {
            let (x, y) = w.find("popout-fullscreen").expect("full screen button");
            w.pointer_move(x, y);
            w.pointer_down(x, y);
            w.pointer_up(x, y);
            w.frame(1.0 / 60.0);
            w.key(rune::KeyEvent {
                key: Key::Function(11),
                mods: rune::Mods::default(),
            });
            w.frame(1.0 / 60.0);
            w.find("popout-screen").is_some()
        });
        assert_eq!(still_there, Some(true));

        // Bring back from the main panel's placeholder closes the window and restores the stage.
        click_key(&mut rt, "popped-dock");
        assert!(rt.shared_window_keys().is_empty());
        assert!(!rt.state.sessions[0].popped);
        rt.frame(1.0 / 60.0);
        assert!(rt.find("screen").is_some());
        assert!(rt.find("popped-stage").is_none());
    }

    #[test]
    fn popout_dock_button_and_mod_w_return_the_session_to_main() {
        let mut rt = shared_runtime(connected_demo());
        rt.frame(0.0);
        click_key(&mut rt, "popout-toggle");
        assert_eq!(rt.shared_window_keys(), vec!["session-1"]);

        // The floating Dock button closes the pop-out window through its own close path.
        rt.with_window("session-1", |w| {
            w.frame(1.0 / 60.0);
            let (x, y) = w.find("popout-dock").expect("dock button");
            w.pointer_move(x, y);
            w.pointer_down(x, y);
            w.pointer_up(x, y);
            w.frame(1.0 / 60.0);
        });
        assert!(rt.shared_window_keys().is_empty());
        rt.frame(1.0 / 60.0);
        assert!(!rt.state.sessions[0].popped);
        assert!(rt.find("screen").is_some());

        // Mod+W inside a pop-out closes the window instead of the session.
        click_key(&mut rt, "popout-toggle");
        assert_eq!(rt.shared_window_keys(), vec!["session-1"]);
        rt.with_window("session-1", |w| {
            w.frame(1.0 / 60.0);
            w.key(rune::KeyEvent {
                key: Key::Command('w'),
                mods: rune::Mods {
                    cmd: true,
                    ..rune::Mods::default()
                },
            });
            w.frame(1.0 / 60.0);
        });
        assert!(rt.shared_window_keys().is_empty());
        rt.frame(1.0 / 60.0);
        assert!(!rt.state.sessions[0].popped);
        assert_eq!(rt.state.sessions.len(), 1);
        assert!(rt.find("screen").is_some());
    }

    #[test]
    fn closing_a_popout_window_returns_the_session_to_main() {
        let mut rt = shared_runtime(connected_demo());
        rt.frame(0.0);
        click_key(&mut rt, "popout-toggle");
        assert_eq!(rt.shared_window_keys(), vec!["session-1"]);
        // The window's own close button (window close request) docks the session back.
        assert!(rt.request_close_window("session-1"));
        assert!(rt.shared_window_keys().is_empty());
        rt.frame(1.0 / 60.0);
        assert!(!rt.state.sessions[0].popped);
        assert!(rt.state.sessions[0].popout.is_none());
        assert!(rt.find("screen").is_some());
        assert!(rt.find("popped-stage").is_none());
    }

    #[test]
    fn popouts_are_per_session_and_close_with_their_session() {
        let mut a = demo();
        a.push_demo_session(
            "vnc://studio-mac.local:5900",
            "Studio Mac",
            Status::Connected { at: 5.0 },
            true,
        );
        a.push_demo_session(
            "vnc://10.0.0.4:5901",
            "Build box",
            Status::Connected { at: 6.0 },
            true,
        );
        let mut rt = shared_runtime(a);
        rt.frame(0.0);
        // The second session is active; pop it out, then select and pop out the first.
        click_key(&mut rt, "popout-toggle");
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.shared_window_keys(), vec!["session-2"]);
        click_key(&mut rt, "session-open-1");
        rt.frame(1.0 / 60.0);
        click_key(&mut rt, "popout-toggle");
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.shared_window_keys(), vec!["session-2", "session-1"]);
        assert!(rt.state.sessions.iter().all(|s| s.popped));
        assert!(rt.find("popped-stage").is_some());

        // Disconnecting the active session (1) closes its pop-out and leaves the other alone.
        click_key(&mut rt, "disconnect");
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.shared_window_keys(), vec!["session-2"]);
        assert_eq!(rt.state.sessions.len(), 1);
        assert_eq!(rt.state.sessions[0].title, "Build box");
        let alive = rt.with_window("session-2", |w| {
            w.frame(1.0 / 60.0);
            (
                w.find("popout-screen").is_some(),
                w.find("popout-chrome").is_some(),
            )
        });
        assert_eq!(alive, Some((true, true)));
    }

    #[test]
    fn popped_session_shows_reconnecting_overlay_and_returns_on_failure() {
        // A listener that never sends a banner keeps the automatic reconnect in its
        // Connecting state for the whole test.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("listener");
        let port = listener.local_addr().expect("addr").port();
        let mut a = demo();
        a.update_settings(|st| st.auto_reconnect = true);
        a.push_demo_session(
            &format!("vnc://127.0.0.1:{port}"),
            "Studio Mac",
            Status::Connected { at: 5.0 },
            true,
        );
        let mut rt = shared_runtime(a);
        rt.frame(0.0);
        click_key(&mut rt, "popout-toggle");
        rt.frame(1.0 / 60.0);
        let id = rt.state.sessions[0].id;
        rt.with_window("session-1", |w| {
            w.frame(1.0 / 60.0);
            w.update(|s, _| {
                s.on_worker_event(
                    id,
                    crate::session::WorkerEvent::Closed {
                        title: "Connection closed".into(),
                        message: "closed".into(),
                        hint: "Try again.".into(),
                    },
                );
            });
            w.frame(1.0 / 60.0);
        });
        rt.frame(1.0 / 60.0);
        assert!(matches!(
            rt.state.sessions[0].status,
            Status::Connecting { .. }
        ));
        assert!(rt.state.sessions[0].popped);
        let shown = rt.with_window("session-1", |w| {
            w.frame(1.0 / 60.0);
            (
                w.find("popout-status").is_some(),
                w.find("popout-screen").is_some(),
            )
        });
        assert_eq!(shown, Some((true, true)));

        // A failed reconnect brings the session back to the main window's failure view.
        rt.with_window("session-1", |w| {
            w.update(|s, _| {
                s.on_worker_event(
                    id,
                    crate::session::WorkerEvent::Failed {
                        title: "Connection failed".into(),
                        message: "refused".into(),
                        hint: "Check the address.".into(),
                    },
                );
            });
            w.frame(1.0 / 60.0);
        });
        rt.frame(1.0 / 60.0);
        assert!(!rt.state.sessions[0].popped);
        assert!(rt.shared_window_keys().is_empty());
        assert!(rt.find("screen").is_none());
        assert!(rt.find("failed-card").is_some());
    }

    #[test]
    fn popout_window_forwards_keyboard_input_to_the_remote() {
        let mut a = connected_demo();
        let (tx, rx) = std::sync::mpsc::channel();
        a.sessions[0].cmd = Some(tx);
        let mut rt = shared_runtime(a);
        rt.frame(0.0);
        click_key(&mut rt, "popout-toggle");
        rt.with_window("session-1", |w| {
            w.frame(1.0 / 60.0);
            let (x, y) = w.find("popout-screen").expect("popout screen");
            w.pointer_move(x, y);
            w.pointer_down(x, y);
            w.pointer_up(x, y);
            w.frame(1.0 / 60.0);
            w.key(rune::KeyEvent {
                key: Key::Text("a".into()),
                mods: rune::Mods::default(),
            });
            w.frame(1.0 / 60.0);
        });
        let mut keys = Vec::new();
        while let Ok(cmd) = rx.try_recv() {
            if let crate::session::WorkerCmd::Key { keysym, down } = cmd {
                keys.push((keysym, down));
            }
        }
        assert_eq!(keys, vec![(0x61, true), (0x61, false)]);
    }

    fn element_fill(rt: &Runtime<App>, key: &str) -> (f32, f32, f32) {
        let e = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("missing element {key:?}"));
        (e.fill.r, e.fill.g, e.fill.b)
    }

    fn element_effective_fill(rt: &Runtime<App>, key: &str) -> Option<(f32, f32, f32)> {
        let e = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("missing element {key:?}"));
        e.effective_fill.map(|c| (c.r, c.g, c.b))
    }

    fn element_rect(rt: &Runtime<App>, key: &str) -> [f32; 4] {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("missing element {key:?}"))
            .rect
    }

    fn element_blur(rt: &Runtime<App>, key: &str) -> f32 {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("missing element {key:?}"))
            .blur
    }

    #[test]
    fn settings_color_scheme_switches_the_whole_interface() {
        let mut a = demo();
        a.open_settings(SettingsPage::Appearance);
        let mut rt = runtime(a);
        let dark = element_fill(&rt, "panel");
        assert!(dark.0 + dark.1 + dark.2 < 1.0, "dark panel: {dark:?}");
        click_key(&mut rt, "settings-color-scheme-trigger");
        click_key(&mut rt, "settings-color-scheme-option-light");
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.store.settings.color_scheme, "light");
        assert!(!rt.state.is_dark());
        assert_eq!(rt.state.window_scheme(), rune::ColorScheme::Light);
        let light = element_fill(&rt, "panel");
        assert!(light.0 + light.1 + light.2 > 2.4, "light panel: {light:?}");
        assert!(rt.find("setting-color-scheme").is_some());
        // The select shows Light and switches back to Dark.
        click_key(&mut rt, "settings-color-scheme-trigger");
        click_key(&mut rt, "settings-color-scheme-option-dark");
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.store.settings.color_scheme, "dark");
        let dark_again = element_fill(&rt, "panel");
        assert!(dark_again.0 + dark_again.1 + dark_again.2 < 1.0);
    }

    #[test]
    fn home_search_sits_with_recent_connections_and_the_list_is_tight() {
        let rt = runtime(demo());
        let url = rt.find("url").expect("url field");
        let search = rt.find("home-search").expect("search in recent header");
        let clear = rt.find("clear-history").expect("clear");
        assert!(
            search.1 > url.1 + 40.0,
            "search sits below the connect form: {search:?} vs {url:?}"
        );
        assert!(
            (search.1 - clear.1).abs() <= 4.0,
            "search shares the recent header line with Clear"
        );
        let head = element_rect(&rt, "recent-head");
        let group = element_rect(&rt, "recent-group-0");
        let first = element_rect(&rt, "recent-0");
        let gap_after_head = group[1] - (head[1] + head[3]);
        assert!(
            (0.0..=12.0).contains(&gap_after_head),
            "recent header to first group gap {gap_after_head}"
        );
        let gap_to_row = first[1] - (group[1] + group[3]);
        assert!(
            (0.0..=3.0).contains(&gap_to_row),
            "group label to first row gap {gap_to_row}"
        );
        // Without history there is nothing to filter, so the search stays out of the way.
        let empty = runtime(App::for_test());
        assert!(empty.find("home-search").is_none());
        assert!(empty.find("clear-history").is_none());
    }

    #[test]
    fn recent_search_matches_the_saved_connection_name() {
        // A legacy history entry recorded under its address is found and shown by the saved
        // name instead.
        let mut a = demo();
        a.store.connections[0].name = "Design Studio".into();
        a.store.history[1].name = "studio-mac.local:5900".into();
        a.home_search.text = "Design".into();
        let rt = runtime(a);
        assert!(rt.find("recent-1").is_some());
        assert!(rt.find("recent-0").is_none());
        // The stale recorded name is not what the list displays or matches.
        let mut a = demo();
        a.store.connections[0].name = "Design Studio".into();
        a.store.history[1].name = "Old label".into();
        a.home_search.text = "Old label".into();
        let rt = runtime(a);
        assert!(rt.find("recent-1").is_none());
        // The URL still matches.
        let mut a = demo();
        a.store.connections[0].name = "Design Studio".into();
        a.store.history[1].name = "Old label".into();
        a.home_search.text = "vnc://studio-mac.local:5900".into();
        let rt = runtime(a);
        assert!(rt.find("recent-1").is_some());
    }

    #[test]
    fn recent_rows_show_the_saved_name_beside_the_address() {
        // A legacy history entry recorded under its address still shows the saved name next to
        // the address, not in place of it.
        let mut a = demo();
        let i = a
            .store
            .history
            .iter()
            .position(|h| h.url == "vnc://studio-mac.local:5900")
            .expect("studio history entry");
        a.store.history[i].name = "studio-mac.local:5900".into();
        let rt = runtime(a);
        let elements = rt.elements();
        let name = elements
            .iter()
            .find(|e| e.key.as_deref() == Some(format!("recent-name-{i}").as_str()))
            .expect("recent name element");
        assert_eq!(name.text.as_deref(), Some("Studio Mac"));
        assert!(name.rect[2] > 0.0, "recent name collapsed: {:?}", name.rect);
        let addr = element_rect(&rt, &format!("recent-address-{i}"));
        assert!(addr[2] > 0.0, "recent address collapsed: {addr:?}");
        assert!(
            name.rect[0] + name.rect[2] < addr[0],
            "name {:?} overlaps address {addr:?}",
            name.rect
        );

        // Compact rows without details keep the name as the full-width label.
        let mut a = demo();
        a.store.settings.compact_rows = true;
        a.store.settings.compact_show_details = false;
        let rt = runtime(a);
        assert!(rt.find("recent-address-0").is_none());
        assert!(element_rect(&rt, "recent-name-0")[2] > 0.0);
    }

    #[test]
    fn window_controls_only_clear_the_corner_they_cover() {
        let mut rt = runtime(demo());
        let header_before = element_rect(&rt, "sidebar-header");
        let panel_before = element_rect(&rt, "panel");
        let brand_before = element_rect(&rt, "brand");
        rt.set_chrome_insets(rune::ChromeInsets::new(67.0, 0.0, 0.0));
        // The clearances ease into place on the layout spring.
        for _ in 0..60 {
            rt.frame(1.0 / 60.0);
        }
        let header_after = element_rect(&rt, "sidebar-header");
        let panel_after = element_rect(&rt, "panel");
        let brand_after = element_rect(&rt, "brand");
        // With the sidebar open on the left the panel is nowhere near the traffic lights, so it
        // keeps its normal 8 pt top frame instead of shifting down with the sidebar.
        assert!(
            (panel_after[1] - panel_before[1]).abs() < 0.5,
            "panel top should stay at its frame: {} -> {}",
            panel_before[1],
            panel_after[1]
        );
        // The brand shares the titlebar row beside the traffic lights instead of sitting below
        // them: it moves right past the controls and up into the compact top row.
        assert!(
            (header_after[1] - header_before[1] + 8.0).abs() < 0.5,
            "sidebar header rises into the titlebar row: {} -> {}",
            header_before[1],
            header_after[1]
        );
        assert!(
            brand_after[0] > 67.0 + 4.0,
            "brand sits beside the traffic lights ending at x 67: {brand_after:?}"
        );
        assert!(
            brand_after[1] < 10.0 && brand_after[1] + brand_after[3] <= 30.0,
            "brand shares the top titlebar band: {brand_after:?}"
        );
        assert!(
            brand_after[0] > brand_before[0] + 40.0,
            "brand shifts right past the controls: {brand_before:?} -> {brand_after:?}"
        );
        assert!(
            brand_after[3] >= 22.0,
            "brand header keeps its 22 pt lockup: {brand_after:?}"
        );
        let toggle = element_rect(&rt, "close-sidebar");
        assert!(
            brand_after[0] + brand_after[2] < toggle[0],
            "brand clears the sidebar toggle: {brand_after:?} vs {toggle:?}"
        );
        // The floating show-sidebar button also clears the lights, and collapsing the sidebar
        // puts the inset panel card's own corner below them too.
        click_key(&mut rt, "close-sidebar");
        for _ in 0..60 {
            rt.frame(1.0 / 60.0);
        }
        let floating = element_rect(&rt, "open-sidebar");
        assert!(
            floating[1] > 24.0 && floating[1] < 30.0,
            "floating button sits just below the lights: {floating:?}"
        );
        let panel_collapsed = element_rect(&rt, "panel");
        assert!(
            panel_collapsed[1] > 24.0 && panel_collapsed[1] < 30.0,
            "collapsed panel card sits below the lights: {panel_collapsed:?}"
        );
        // No controls over the content (native frame, full screen): back to the normal shell.
        rt.set_chrome_insets(rune::ChromeInsets::default());
        for _ in 0..60 {
            rt.frame(1.0 / 60.0);
        }
        let floating_after = element_rect(&rt, "open-sidebar");
        assert!((floating[1] - floating_after[1] - 10.0).abs() < 0.5);
        let panel_after_clear = element_rect(&rt, "panel");
        assert!(
            panel_after_clear[1] < 10.0,
            "panel returns to its 8 pt frame: {panel_after_clear:?}"
        );
    }

    #[test]
    fn window_controls_clear_the_pane_they_sit_over() {
        let mut app = demo();
        app.store.settings.sidebar_side = "right".into();
        let mut rt = runtime(app);
        let side_before = element_rect(&rt, "sidebar-header");
        let panel_before = element_rect(&rt, "panel");
        // Leading controls sit over the left-hand panel (sidebar on the right): the panel moves
        // down just enough to clear them while the right sidebar keeps its normal top inset.
        rt.set_chrome_insets(rune::ChromeInsets::new(67.0, 0.0, 0.0));
        for _ in 0..60 {
            rt.frame(1.0 / 60.0);
        }
        let side_after = element_rect(&rt, "sidebar-header");
        let panel_after = element_rect(&rt, "panel");
        assert!((side_after[1] - side_before[1]).abs() < 0.5);
        assert!(
            (panel_after[1] - panel_before[1] - 18.0).abs() < 0.5,
            "panel card under leading controls clears them: {} -> {}",
            panel_before[1],
            panel_after[1]
        );
        // Trailing controls mirror: the sidebar header moves below them and the left panel
        // stays put.
        rt.set_chrome_insets(rune::ChromeInsets::new(0.0, 67.0, 0.0));
        for _ in 0..60 {
            rt.frame(1.0 / 60.0);
        }
        let side_trailing = element_rect(&rt, "sidebar-header");
        let panel_trailing = element_rect(&rt, "panel");
        let side_brand = element_rect(&rt, "brand");
        assert!(
            (side_trailing[1] - side_before[1] - 11.0).abs() < 0.5,
            "right sidebar clears trailing controls: {} -> {}",
            side_before[1],
            side_trailing[1]
        );
        assert!(
            side_brand[1] > 24.0,
            "trailing controls push the right sidebar brand below the lights: {side_brand:?}"
        );
        assert!(
            (panel_trailing[1] - panel_before[1]).abs() < 0.5,
            "left panel stays at its frame: {} -> {}",
            panel_before[1],
            panel_trailing[1]
        );
    }

    #[test]
    fn popout_window_follows_the_light_scheme() {
        let mut a = connected_demo();
        a.update_settings(|st| st.color_scheme = "light".into());
        let mut rt = shared_runtime(a);
        rt.frame(0.0);
        click_key(&mut rt, "popout-toggle");
        rt.frame(1.0 / 60.0);
        let light = rt
            .with_window("session-1", |w| {
                w.frame(1.0 / 60.0);
                let e = w
                    .elements()
                    .into_iter()
                    .find(|e| e.key.as_deref() == Some("popout-root"))
                    .expect("popout root");
                (e.fill.r, e.fill.g, e.fill.b)
            })
            .expect("popout window");
        assert!(light.0 + light.1 + light.2 > 2.4, "light popout: {light:?}");
        // Switching the scheme while the pop-out is open reaches that window too.
        rt.with_window("session-1", |w| {
            w.update(|s, _| s.store.settings.color_scheme = "dark".into());
            w.frame(1.0 / 60.0);
        });
        let dark = rt
            .with_window("session-1", |w| {
                w.frame(1.0 / 60.0);
                let e = w
                    .elements()
                    .into_iter()
                    .find(|e| e.key.as_deref() == Some("popout-root"))
                    .expect("popout root");
                (e.fill.r, e.fill.g, e.fill.b)
            })
            .expect("popout window");
        assert!(dark.0 + dark.1 + dark.2 < 1.0, "dark popout: {dark:?}");
    }

    #[test]
    fn sidebar_has_one_home_entry_and_cmd_n_still_starts_a_fresh_form() {
        let mut rt = app_runtime(demo());
        rt.frame(0.0);
        assert!(rt.find("home").is_some());
        assert!(
            rt.find("new-connection").is_none(),
            "the duplicate New connection sidebar row is gone"
        );

        // Clicking Home from Settings returns to Home focused on the address field.
        rt.update(|s, _| {
            s.form.url = rune::TextEdit::new("vnc://partial");
            s.open_settings(SettingsPage::Shortcuts);
        });
        rt.frame(1.0 / 60.0);
        click_key(&mut rt, "home");
        rt.frame(1.0 / 60.0);
        assert!(!rt.state.settings_open);
        assert_eq!(rt.state.form.url.text, "vnc://partial");
        assert!(rt.state.form.url.focused);

        // Cmd+N on Home clears the form and focuses the address field again.
        let mods = rune::Mods {
            cmd: true,
            ..rune::Mods::default()
        };
        rt.key(rune::KeyEvent {
            key: Key::Command('n'),
            mods,
        });
        rt.frame(1.0 / 60.0);
        rt.frame(1.0 / 60.0);
        assert!(rt.state.form.url.text.is_empty());
        assert!(rt.state.form.url.focused);
        assert!(!rt.state.focus_home);
    }

    #[test]
    fn about_shows_update_check_states_and_download_button() {
        let mut a = demo();
        a.open_settings(SettingsPage::About);
        let rt = runtime(a);
        assert!(rt.find("setting-about-updates").is_some());
        assert!(rt.find("about-check-updates").is_some());
        assert!(rt.find("about-download-update").is_none());

        let mut a = demo();
        a.open_settings(SettingsPage::About);
        a.update = UpdateStatus::Available {
            latest: "99.0.0".into(),
            url: "https://github.com/Tayvarn/Framyne/releases/tag/v99.0.0".into(),
        };
        let rt = runtime(a);
        assert!(rt.find("about-download-update").is_some());
        assert!(rt.find("about-check-updates").is_some());
        let texts: Vec<String> = rt.elements().into_iter().filter_map(|e| e.text).collect();
        assert!(
            texts
                .iter()
                .any(|t| t.contains("Framyne 99.0.0 is available on GitHub Releases"))
        );

        let mut a = demo();
        a.open_settings(SettingsPage::About);
        a.update = UpdateStatus::UpToDate {
            latest: update::current_version().into(),
        };
        let rt = runtime(a);
        assert!(rt.find("about-download-update").is_none());
        let texts: Vec<String> = rt.elements().into_iter().filter_map(|e| e.text).collect();
        assert!(texts.iter().any(|t| t.contains("You're up to date")));

        let mut a = demo();
        a.open_settings(SettingsPage::About);
        a.update = UpdateStatus::Failed {
            message: "Could not reach GitHub.".into(),
        };
        let rt = runtime(a);
        assert!(rt.find("about-check-updates").is_some());
        assert!(rt.find("about-download-update").is_none());
    }

    #[test]
    fn footer_and_settings_pages_credit_tayvarn() {
        let rt = runtime(demo());
        let credit = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("made-by-tayvarn"))
            .expect("sidebar credit");
        assert_eq!(credit.text.as_deref(), Some("Made by Tayvarn"));

        for dark in [true, false] {
            for page in SettingsPage::ALL {
                let mut a = demo();
                if !dark {
                    a.store.settings.color_scheme = "light".into();
                }
                a.open_settings(page);
                let rt = runtime(a);
                assert!(
                    rt.find("setting-about-maker").is_none(),
                    "About no longer carries its own Made by row"
                );
                let wordmark = rt
                    .elements()
                    .into_iter()
                    .find(|e| e.key.as_deref() == Some("tayvarn-wordmark"))
                    .unwrap_or_else(|| panic!("{page:?} dark={dark} Tayvarn wordmark"));
                assert_eq!(wordmark.role, "img");
                assert_eq!(wordmark.label.as_deref(), Some("Tayvarn"));
                assert!(
                    wordmark.rect[2] > wordmark.rect[3] * 4.0,
                    "Tayvarn lockup keeps its wide aspect ratio: {:?}",
                    wordmark.rect
                );
                let link = rt
                    .elements()
                    .into_iter()
                    .find(|e| e.key.as_deref() == Some("settings-tayvarn-link"))
                    .unwrap_or_else(|| panic!("{page:?} dark={dark} Tayvarn link"));
                assert_eq!(link.role, "button");
                assert_eq!(link.label.as_deref(), Some("Made by Tayvarn"));
                assert!(
                    rt.elements()
                        .iter()
                        .any(|e| e.text.as_deref() == Some("Made by Tayvarn")),
                    "{page:?} dark={dark} footer text"
                );
            }
        }

        let mut a = demo();
        a.open_settings(SettingsPage::About);
        let rt = runtime(a);
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.text.as_deref() == Some("github.com/Tayvarn/Framyne")),
            "About source points at the Tayvarn repository"
        );
    }

    #[test]
    fn interface_text_has_no_third_party_theme_names() {
        let forbidden = concat!("open", "code");
        let mentions_forbidden =
            |texts: &[String]| texts.iter().any(|t| t.to_lowercase().contains(forbidden));
        let texts_of = |rt: &Runtime<App>| -> Vec<String> {
            rt.elements().into_iter().filter_map(|e| e.text).collect()
        };

        // Home and a connected session.
        let rt = runtime(demo());
        let texts = texts_of(&rt);
        assert!(!mentions_forbidden(&texts), "home texts: {texts:?}");
        let rt = runtime(connected_demo());
        let texts = texts_of(&rt);
        assert!(!mentions_forbidden(&texts), "connected texts: {texts:?}");

        // Every Settings page, dark and light, plus the rail search results.
        for dark in [true, false] {
            for page in SettingsPage::ALL {
                let mut a = demo();
                if !dark {
                    a.store.settings.color_scheme = "light".into();
                }
                a.open_settings(page);
                let rt = runtime(a);
                let texts = texts_of(&rt);
                assert!(
                    !mentions_forbidden(&texts),
                    "{page:?} dark={dark} texts: {texts:?}"
                );
            }
            let mut a = demo();
            if !dark {
                a.store.settings.color_scheme = "light".into();
            }
            a.open_settings(SettingsPage::General);
            a.settings_search = rune::TextEdit::new("theme");
            let rt = runtime(a);
            let texts = texts_of(&rt);
            assert!(
                !mentions_forbidden(&texts),
                "settings search dark={dark} texts: {texts:?}"
            );
        }

        // The bundled fonts are still shown in Appearance, and About has no
        // "Built with" row.
        let mut a = demo();
        a.open_settings(SettingsPage::Appearance);
        let rt = runtime(a);
        let texts = texts_of(&rt);
        assert!(texts.iter().any(|t| t == "Outfit"));
        assert!(!texts.iter().any(|t| t == "Inter" || t == "IBM Plex Mono"));
        let mut a = demo();
        a.open_settings(SettingsPage::About);
        let rt = runtime(a);
        assert!(rt.find("about-built").is_none());
        let texts = texts_of(&rt);
        assert!(
            !texts
                .iter()
                .any(|t| t.contains("Rune runtime") || t == "Built with" || t == "Rune")
        );
    }

    #[test]
    fn star_toast_shows_a_star_button_only_for_unstarred_users_with_two_sessions() {
        use crate::star::StarEvent;

        fn star_button(rt: &Runtime<App>) -> Option<[f32; 4]> {
            rt.elements()
                .into_iter()
                .find(|e| {
                    !e.exiting && e.role == "button" && e.label.as_deref() == Some("Star on GitHub")
                })
                .map(|e| e.rect)
        }

        // One session: no prompt even when gh says the repository is unstarred.
        let mut one = demo();
        one.push_demo_session(
            "vnc://studio-mac.local:5900",
            "Studio Mac",
            Status::Connected { at: 5.0 },
            false,
        );
        one.star_state = StarState::Checking;
        one.on_star_event(StarEvent::Checked(false));
        let rt = runtime(one);
        assert!(rt.find("framyne-star-toast").is_none());
        assert!(star_button(&rt).is_none());

        // Two sessions and not starred: the toast invites a star and fills MIT licensing.
        let mut two = demo();
        for title in ["Studio Mac", "Build box"] {
            two.push_demo_session(
                "vnc://studio-mac.local:5900",
                title,
                Status::Connected { at: 5.0 },
                false,
            );
        }
        two.star_state = StarState::Checking;
        two.on_star_event(StarEvent::Checked(false));
        let mut rt = runtime(two);
        rt.frame(1.0 / 60.0);
        assert!(rt.find("framyne-star-toast").is_some());
        let rect = star_button(&rt).expect("Star on GitHub button");
        assert!(
            rt.elements()
                .iter()
                .filter_map(|e| e.text.as_deref())
                .any(|t| t.contains("MIT License")),
            "the star toast says Framyne is MIT licensed"
        );
        // Pressing the star button starts starring and removes the action while it runs.
        let (x, y) = (rect[0] + rect[2] * 0.5, rect[1] + rect[3] * 0.5);
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.star_state, StarState::Starring);
        assert!(star_button(&rt).is_none());
        // Success dismisses the toast for good.
        rt.update(|s, _| s.on_star_event(StarEvent::Starred));
        rt.frame(1.0 / 60.0);
        assert!(!rt.state.star_toast_visible());
        assert!(rt.find("framyne-star-toast").is_none());

        // Already starred: the toast never appears.
        let mut starred = demo();
        for title in ["Studio Mac", "Build box"] {
            starred.push_demo_session(
                "vnc://studio-mac.local:5900",
                title,
                Status::Connected { at: 5.0 },
                false,
            );
        }
        starred.star_state = StarState::Checking;
        starred.on_star_event(StarEvent::Checked(true));
        let rt = runtime(starred);
        assert!(!rt.state.star_toast_visible());
        assert!(rt.find("framyne-star-toast").is_none());
    }
}
