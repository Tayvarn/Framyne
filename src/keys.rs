//! X11 keysym mapping for forwarding keyboard input to the remote desktop.

/// Keysym for a Unicode scalar typed as text: Latin-1 maps to itself, everything else uses the
/// X11 Unicode keysym range `0x01000000 | codepoint`.
pub fn keysym_char(cp: u32) -> u32 {
    if (0x20..=0x7e).contains(&cp) {
        return cp;
    }
    if (0xa0..=0xff).contains(&cp) {
        return cp;
    }
    if cp < 0x20 || cp == 0x7f {
        return 0;
    }
    0x0100_0000 | cp
}

/// Keysym for a named key: X11 function/navigation keysyms, or 0 when unknown.
pub fn keysym_named(name: NamedKey) -> u32 {
    match name {
        NamedKey::Tab => 0xff09,
        NamedKey::Enter => 0xff0d,
        NamedKey::Escape => 0xff1b,
        NamedKey::Backspace => 0xff08,
        NamedKey::Space => 0x0020,
        NamedKey::Insert => 0xff63,
        NamedKey::Delete => 0xffff,
        NamedKey::Home => 0xff50,
        NamedKey::End => 0xff57,
        NamedKey::PageUp => 0xff55,
        NamedKey::PageDown => 0xff56,
        NamedKey::Left => 0xff51,
        NamedKey::Up => 0xff52,
        NamedKey::Right => 0xff53,
        NamedKey::Down => 0xff54,
        NamedKey::F(n) if (1..=12).contains(&n) => 0xffbe + (n as u32 - 1),
        NamedKey::F(_) => 0,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NamedKey {
    Tab,
    Enter,
    Escape,
    Backspace,
    Space,
    Insert,
    Delete,
    Home,
    End,
    PageUp,
    PageDown,
    Left,
    Up,
    Right,
    Down,
    F(u8),
}

/// Modifier state sent alongside a pointer or key event. The controller mask is always 0 (the
/// server tracks modifier keys from the key events themselves); kept for protocol clarity.
pub const MODIFIER_LEFT_SHIFT: u8 = 0;
pub const MODIFIER_NONE: u8 = 0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_maps_printable_ascii_to_itself() {
        assert_eq!(keysym_char(0x61), 0x61);
        assert_eq!(keysym_char(0x41), 0x41);
        assert_eq!(keysym_char(0x20), 0x20);
        assert_eq!(keysym_char(0x7e), 0x7e);
    }

    #[test]
    fn keys_maps_latin_1_and_wider_unicode() {
        assert_eq!(keysym_char(0xe9), 0xe9);
        assert_eq!(keysym_char(0x20ac), 0x0100_20ac);
        assert_eq!(keysym_char(0x1f600), 0x0101_f600);
        assert_eq!(keysym_char(0x09), 0);
    }

    #[test]
    fn keys_maps_named_keys_to_x11_keysyms() {
        assert_eq!(keysym_named(NamedKey::Enter), 0xff0d);
        assert_eq!(keysym_named(NamedKey::Escape), 0xff1b);
        assert_eq!(keysym_named(NamedKey::Backspace), 0xff08);
        assert_eq!(keysym_named(NamedKey::Tab), 0xff09);
        assert_eq!(keysym_named(NamedKey::Space), 0x20);
        assert_eq!(keysym_named(NamedKey::Left), 0xff51);
        assert_eq!(keysym_named(NamedKey::Down), 0xff54);
        assert_eq!(keysym_named(NamedKey::Delete), 0xffff);
        assert_eq!(keysym_named(NamedKey::Home), 0xff50);
        assert_eq!(keysym_named(NamedKey::PageDown), 0xff56);
        assert_eq!(keysym_named(NamedKey::F(1)), 0xffbe);
        assert_eq!(keysym_named(NamedKey::F(12)), 0xffc9);
        assert_eq!(keysym_named(NamedKey::F(13)), 0);
        assert_eq!(keysym_char(0x62), 0x62);
    }
}
