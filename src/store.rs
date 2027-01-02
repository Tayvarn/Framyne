//! Persistent app data: saved connections and connection history.
//!
//! Everything here is pure data plus JSON encoding; file I/O lives in [`crate::paths`].
//! Passwords are never part of this model; they belong to [`crate::credentials`].

use serde::{Deserialize, Serialize};

pub const HISTORY_LIMIT: usize = 30;
pub const STORE_VERSION: u64 = 1;

/// Avatar tile colours for connections without a custom logo, chosen from the URL hash.
pub const LOGO_TONES: [u32; 9] = [
    0x8c2d61, 0x7a1f23, 0x263fa9, 0x361f83, 0x005a6e, 0x723d22, 0x196130, 0x68552b, 0x5c5c5c,
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedConnection {
    pub id: String,
    pub name: String,
    pub url: String,
    /// Optional custom tile label (one or two characters or an emoji).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// Optional custom tile background as 0xRRGGBB.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<u32>,
}

/// The tile shown for a connection in the sidebar, recent list and session header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionLogo {
    pub label: String,
    pub color: u32,
}

/// Stable default tile colour for a canonical URL, independent of list position.
pub fn default_logo_color(canonical: &str) -> u32 {
    LOGO_TONES[(fnv1a64(canonical) % LOGO_TONES.len() as u64) as usize]
}

/// The letter shown when a connection has no custom icon: the first alphanumeric character.
pub fn default_logo_label(name: &str) -> String {
    name.chars()
        .find(|c| c.is_alphanumeric())
        .map(|c| c.to_uppercase().collect::<String>())
        .unwrap_or_else(|| "?".to_string())
}

/// Trims a custom tile label and keeps at most two characters; blank means automatic.
pub fn normalize_logo_icon(text: &str) -> Option<String> {
    let clean: String = text.trim().chars().take(2).collect();
    if clean.is_empty() { None } else { Some(clean) }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub url: String,
    pub name: String,
    /// Unix time in seconds when the connection was attempted.
    pub at: u64,
    /// True when the server answered and a session was established.
    pub ok: bool,
}

/// User preferences edited on the Settings screen. Unknown fields in older files are ignored;
/// missing fields take their defaults, so the older `settings.theme` key simply disappears.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// `"dark"` or `"light"`.
    pub color_scheme: String,
    /// Interface zoom percentage: one of `ZOOM_LEVELS`.
    pub zoom: u16,
    /// Use thinner grayscale text smoothing instead of the macOS CoreText default.
    pub font_smoothing: bool,
    /// `"left"` or `"right"`.
    pub sidebar_side: String,
    /// How open sessions are shown: `"sidebar"` lists them beside the panel, `"topbar"`
    /// replaces the sidebar with tabs across the top of the window.
    pub tab_layout: String,
    /// Denser rows in the sidebar and the home list.
    pub compact_rows: bool,
    /// Show letter-tile avatars in compact sidebar and recent rows.
    pub compact_show_avatars: bool,
    /// Show addresses and relative times in compact recent rows.
    pub compact_show_details: bool,
    /// Blur addresses on recent connections until their row is hovered.
    pub blur_recent_addresses: bool,
    /// Show the thin hint and resolution strip under a connected session.
    pub show_session_footer: bool,
    /// Default for the connect form's Remember password switch.
    pub remember_default: bool,
    /// Default for the connect form's Save connection switch.
    pub save_default: bool,
    /// `"system"`, `"on"` or `"off"`.
    pub reduce_motion: String,
    /// Retry once when an established session drops unexpectedly.
    pub auto_reconnect: bool,
    /// Hide this computer's pointer over a connected remote screen so only the remote cursor shows.
    pub hide_local_cursor: bool,
}

/// Zoom levels offered on the Appearance page.
pub const ZOOM_LEVELS: [u16; 5] = [90, 100, 110, 120, 125];

impl Default for Settings {
    fn default() -> Self {
        Settings {
            color_scheme: "dark".to_string(),
            zoom: 100,
            font_smoothing: true,
            sidebar_side: "left".to_string(),
            tab_layout: "sidebar".to_string(),
            compact_rows: false,
            compact_show_avatars: true,
            compact_show_details: true,
            blur_recent_addresses: true,
            show_session_footer: true,
            remember_default: true,
            save_default: false,
            reduce_motion: "system".to_string(),
            auto_reconnect: false,
            hide_local_cursor: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Store {
    #[serde(default = "default_version")]
    pub version: u64,
    #[serde(default)]
    pub connections: Vec<SavedConnection>,
    #[serde(default)]
    pub history: Vec<HistoryEntry>,
    #[serde(default)]
    pub settings: Settings,
}

fn default_version() -> u64 {
    STORE_VERSION
}

impl Default for Store {
    fn default() -> Self {
        Store {
            version: STORE_VERSION,
            connections: Vec::new(),
            history: Vec::new(),
            settings: Settings::default(),
        }
    }
}

/// Stable, filesystem-safe identifier for a canonical URL (FNV-1a 64-bit, 16 hex digits).
pub fn id_for(url: &str) -> String {
    format!("{:016x}", fnv1a64(url))
}

/// FNV-1a 64-bit hash, exposed for tests.
pub fn fnv1a64(text: &str) -> u64 {
    let mut h: u64 = 14695981039346656037;
    for b in text.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(1099511628211);
    }
    h
}

impl Store {
    pub fn new() -> Store {
        Store::default()
    }

    /// Finds a saved connection by its canonical URL.
    pub fn index_of_url(&self, canonical: &str) -> Option<usize> {
        self.connections.iter().position(|c| c.url == canonical)
    }

    /// Finds a saved connection by id.
    pub fn index_of_id(&self, id: &str) -> Option<usize> {
        self.connections.iter().position(|c| c.id == id)
    }

    /// Adds a saved connection, or renames the existing one with the same canonical URL.
    /// Returns its index. An empty name falls back to `fallback_name` (`host:port`).
    pub fn save_connection(&mut self, name: &str, canonical: &str, fallback_name: &str) -> usize {
        let clean = name.trim();
        let final_name = if clean.is_empty() {
            fallback_name
        } else {
            clean
        };
        let index = match self.index_of_url(canonical) {
            Some(i) => {
                self.connections[i].name = final_name.to_string();
                i
            }
            None => {
                self.connections.push(SavedConnection {
                    id: id_for(canonical),
                    name: final_name.to_string(),
                    url: canonical.to_string(),
                    icon: None,
                    color: None,
                });
                self.connections.len() - 1
            }
        };
        self.sync_history_name(canonical, final_name);
        index
    }

    /// Renames the saved connection at `index`. Returns false when out of range or the name is
    /// blank after trimming surrounding whitespace.
    pub fn rename_connection(&mut self, index: usize, name: &str) -> bool {
        let clean = name.trim();
        if clean.is_empty() {
            return false;
        }
        let Some(connection) = self.connections.get_mut(index) else {
            return false;
        };
        connection.name = clean.to_string();
        let url = connection.url.clone();
        self.sync_history_name(&url, clean);
        true
    }

    /// Updates the recorded name of history entries for a canonical URL.
    fn sync_history_name(&mut self, canonical: &str, name: &str) {
        for entry in &mut self.history {
            if entry.url == canonical {
                entry.name = name.to_string();
            }
        }
    }

    /// Sets the custom icon and colour for the saved connection at `index`. A blank icon and
    /// `None` colour restore the automatic logo. Returns false when out of range.
    pub fn set_connection_logo(
        &mut self,
        index: usize,
        icon: Option<&str>,
        color: Option<u32>,
    ) -> bool {
        let Some(connection) = self.connections.get_mut(index) else {
            return false;
        };
        connection.icon = icon.and_then(normalize_logo_icon);
        connection.color = color.map(|c| c & 0x00ff_ffff);
        true
    }

    /// The saved name for a canonical URL, when that URL has a saved connection.
    pub fn saved_name_for(&self, canonical: &str) -> Option<&str> {
        self.index_of_url(canonical)
            .map(|i| self.connections[i].name.as_str())
    }

    /// The name shown for a history entry: the saved connection's current name when its URL
    /// is saved, otherwise the name recorded with the entry.
    pub fn history_name<'a>(&'a self, entry: &'a HistoryEntry) -> &'a str {
        self.saved_name_for(&entry.url).unwrap_or(&entry.name)
    }

    /// Resolves the tile for a connection by its canonical URL. A saved connection's custom
    /// icon and colour apply to its sessions and history entries too, and its saved name gives
    /// the default initial, so the same connection looks identical everywhere.
    pub fn logo_for(&self, name: &str, canonical: &str) -> ConnectionLogo {
        let saved = self.index_of_url(canonical).map(|i| &self.connections[i]);
        let fallback_name = saved.map(|c| c.name.as_str()).unwrap_or(name);
        let label = saved
            .and_then(|c| c.icon.clone())
            .unwrap_or_else(|| default_logo_label(fallback_name));
        let color = saved
            .and_then(|c| c.color)
            .unwrap_or_else(|| default_logo_color(canonical));
        ConnectionLogo { label, color }
    }

    /// Removes the saved connection at `index`. Returns false when out of range.
    pub fn remove_connection(&mut self, index: usize) -> bool {
        if index >= self.connections.len() {
            return false;
        }
        self.connections.remove(index);
        true
    }

    /// Records a connection attempt at the top of the history, replacing any earlier entry for
    /// the same canonical URL, and keeping at most [`HISTORY_LIMIT`] entries.
    pub fn record_history(&mut self, name: &str, canonical: &str, at: u64, ok: bool) {
        let name = self.saved_name_for(canonical).unwrap_or(name).to_string();
        let mut next = Vec::with_capacity(self.history.len() + 1);
        next.push(HistoryEntry {
            url: canonical.to_string(),
            name,
            at,
            ok,
        });
        for e in &self.history {
            if e.url != canonical && next.len() < HISTORY_LIMIT {
                next.push(e.clone());
            }
        }
        self.history = next;
    }

    /// Empties the history list.
    pub fn clear_history(&mut self) {
        self.history.clear();
    }

    /// Serializes the store as JSON.
    pub fn encode(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{}".to_string())
    }

    /// Parses a store from JSON, returning a fresh store when the text is corrupt or incompatible.
    pub fn decode_or_new(text: &str) -> Store {
        match serde_json::from_str::<Store>(text) {
            Ok(parsed) if parsed.version <= STORE_VERSION => parsed,
            _ => Store::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn store_ids_are_stable_and_hex() {
        let a = id_for("vnc://host:5900");
        let b = id_for("vnc://host:5900");
        let c = id_for("vnc://host:5901");
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_eq!(a.len(), 16);
        assert!(
            a.bytes()
                .all(|ch| ch.is_ascii_digit() || (b'a'..=b'f').contains(&ch))
        );
    }

    #[test]
    fn store_saves_and_renames_connections_by_canonical_url() {
        let mut s = Store::new();
        let i = s.save_connection("Studio Mac", "vnc://studio:5900", "studio:5900");
        assert_eq!(i, 0);
        assert_eq!(s.connections.len(), 1);
        assert_eq!(s.connections[0].name, "Studio Mac");
        assert_eq!(s.connections[0].url, "vnc://studio:5900");
        assert_eq!(s.connections[0].id, id_for("vnc://studio:5900"));
        let j = s.save_connection("Design Mac", "vnc://studio:5900", "studio:5900");
        assert_eq!(j, 0);
        assert_eq!(s.connections.len(), 1);
        assert_eq!(s.connections[0].name, "Design Mac");
        let k = s.save_connection("  ", "vnc://lab:5901", "lab:5901");
        assert_eq!(k, 1);
        assert_eq!(s.connections[1].name, "lab:5901");
        let l = s.save_connection("Build box", "vnc://lab:5902", "lab:5902");
        assert_eq!(l, 2);
        assert_eq!(s.connections.len(), 3);
    }

    #[test]
    fn store_removes_saved_connections_by_index() {
        let mut s = Store::new();
        s.save_connection("A", "vnc://a:5900", "a:5900");
        s.save_connection("B", "vnc://b:5900", "b:5900");
        s.save_connection("C", "vnc://c:5900", "c:5900");
        assert!(s.remove_connection(1));
        assert_eq!(s.connections.len(), 2);
        assert_eq!(s.connections[0].name, "A");
        assert_eq!(s.connections[1].name, "C");
        assert!(!s.remove_connection(5));
        assert_eq!(s.index_of_url("vnc://c:5900"), Some(1));
        assert_eq!(s.index_of_url("vnc://b:5900"), None);
        assert_eq!(s.index_of_id(&s.connections[0].id), Some(0));
        assert_eq!(s.index_of_id("nope"), None);
    }

    #[test]
    fn store_renames_saved_connections_and_rejects_blank_names() {
        let mut s = Store::new();
        s.save_connection("A", "vnc://a:5900", "a:5900");
        s.save_connection("B", "vnc://b:5900", "b:5900");
        assert!(s.rename_connection(0, "  Studio  "));
        assert_eq!(s.connections[0].name, "Studio");
        assert_eq!(s.connections[0].url, "vnc://a:5900");
        assert!(!s.rename_connection(1, "   "));
        assert_eq!(s.connections[1].name, "B");
        assert!(!s.rename_connection(5, "Nope"));
        assert_eq!(s.connections.len(), 2);
    }

    #[test]
    fn store_history_name_prefers_the_saved_connection_name() {
        let url = "vnc://tiny-box.taildd7242.ts.net:5999";
        let mut s = Store::new();
        s.record_history("tiny-box.taildd7242.ts.net:5999", url, 10, true);
        assert_eq!(
            s.history_name(&s.history[0]),
            "tiny-box.taildd7242.ts.net:5999"
        );
        // Existing history entries pick up a saved name and follow later renames.
        s.save_connection("Tiny Box", url, "tiny-box.taildd7242.ts.net:5999");
        assert_eq!(s.history[0].name, "Tiny Box");
        assert_eq!(s.history_name(&s.history[0]), "Tiny Box");
        s.rename_connection(0, "Desk");
        assert_eq!(s.history[0].name, "Desk");
        assert_eq!(s.history_name(&s.history[0]), "Desk");
        // New history records use the saved name even when the caller passes the address.
        s.record_history("tiny-box.taildd7242.ts.net:5999", url, 20, true);
        assert_eq!(s.history[0].name, "Desk");
        // Legacy entries with a stale name still resolve, and removing the saved connection
        // falls back to the recorded name.
        s.history[0].name = "tiny-box.taildd7242.ts.net:5999".into();
        assert_eq!(s.history_name(&s.history[0]), "Desk");
        s.remove_connection(0);
        assert_eq!(
            s.history_name(&s.history[0]),
            "tiny-box.taildd7242.ts.net:5999"
        );
    }

    #[test]
    fn store_logo_defaults_are_stable_and_shared_by_url() {
        let studio = "vnc://studio:5900";
        let lab = "vnc://lab:5900";
        let mut s = Store::new();
        s.save_connection("Studio Mac", studio, "studio:5900");
        s.save_connection("Lab box", lab, "lab:5900");
        let studio_logo = s.logo_for("Studio Mac", studio);
        assert_eq!(studio_logo.label, "S");
        assert_eq!(studio_logo.color, default_logo_color(studio));
        assert!(LOGO_TONES.contains(&studio_logo.color));
        // The session, saved row and history all resolve to the same logo for the URL.
        assert_eq!(s.logo_for("Studio Mac", studio), studio_logo);
        assert_eq!(s.logo_for("Another name", studio), studio_logo);
        // Moving the saved connection in the list does not change its colour.
        s.save_connection("First", "vnc://first:5900", "first:5900");
        assert_eq!(
            s.logo_for("Studio Mac", studio).color,
            default_logo_color(studio)
        );
        let unsaved = s.logo_for("New host", "vnc://new.example:5900");
        assert_eq!(unsaved.label, "N");
        assert_eq!(unsaved.color, default_logo_color("vnc://new.example:5900"));
        assert_eq!(default_logo_label("  "), "?");
    }

    #[test]
    fn store_custom_logo_round_trips_and_resets() {
        let url = "vnc://studio:5900";
        let mut s = Store::new();
        s.save_connection("Studio Mac", url, "studio:5900");
        assert!(s.set_connection_logo(0, Some("  abcd  "), Some(0xff12_3456)));
        assert_eq!(s.connections[0].icon.as_deref(), Some("ab"));
        assert_eq!(s.connections[0].color, Some(0x0012_3456));
        let back = Store::decode_or_new(&s.encode());
        assert_eq!(back.connections[0].icon.as_deref(), Some("ab"));
        assert_eq!(back.connections[0].color, Some(0x0012_3456));
        let logo = back.logo_for("Studio Mac", url);
        assert_eq!(logo.label, "ab");
        assert_eq!(logo.color, 0x0012_3456);
        assert_eq!(normalize_logo_icon("  "), None);
        assert_eq!(normalize_logo_icon("🚀"), Some("🚀".into()));
        // Clearing the icon and colour restores the automatic logo.
        assert!(back.logo_for("Studio Mac", url) == logo);
        let mut cleared = back;
        assert!(cleared.set_connection_logo(0, None, None));
        let automatic = cleared.logo_for("Studio Mac", url);
        assert_eq!(automatic.label, "S");
        assert_eq!(automatic.color, default_logo_color(url));
        assert!(!cleared.set_connection_logo(99, Some("A"), None));
        // Older files without icon or colour load with automatic logos.
        let old = r#"{"version":1,"connections":[{"id":"abc","name":"Studio","url":"vnc://studio:5900"}]}"#;
        let parsed = Store::decode_or_new(old);
        assert_eq!(parsed.connections[0].icon, None);
        assert_eq!(parsed.connections[0].color, None);
    }

    #[test]
    fn store_history_records_newest_first_and_deduplicates() {
        let mut s = Store::new();
        s.record_history("A", "vnc://a:5900", 100, true);
        s.record_history("B", "vnc://b:5900", 200, false);
        s.record_history("A again", "vnc://a:5900", 300, true);
        assert_eq!(s.history.len(), 2);
        assert_eq!(s.history[0].url, "vnc://a:5900");
        assert_eq!(s.history[0].name, "A again");
        assert_eq!(s.history[0].at, 300);
        assert!(s.history[0].ok);
        assert_eq!(s.history[1].url, "vnc://b:5900");
        assert_eq!(s.history[1].at, 200);
        assert!(!s.history[1].ok);
    }

    #[test]
    fn store_history_keeps_at_most_thirty_entries() {
        let mut s = Store::new();
        for i in 0..45u64 {
            s.record_history(
                &format!("Host {i}"),
                &format!("vnc://host{i}:5900"),
                1000 + i,
                true,
            );
        }
        assert_eq!(s.history.len(), HISTORY_LIMIT);
        assert_eq!(s.history[0].url, "vnc://host44:5900");
        assert_eq!(s.history[29].url, "vnc://host15:5900");
        s.record_history("Host 20 again", "vnc://host20:5900", 2000, true);
        assert_eq!(s.history.len(), HISTORY_LIMIT);
        assert_eq!(s.history[0].name, "Host 20 again");
        assert_eq!(s.history[1].url, "vnc://host44:5900");
        let count = s
            .history
            .iter()
            .filter(|e| e.url == "vnc://host20:5900")
            .count();
        assert_eq!(count, 1);
    }

    #[test]
    fn store_clear_history_leaves_connections_alone() {
        let mut s = Store::new();
        s.save_connection("A", "vnc://a:5900", "a:5900");
        s.record_history("A", "vnc://a:5900", 1, true);
        s.clear_history();
        assert!(s.history.is_empty());
        assert_eq!(s.connections.len(), 1);
    }

    #[test]
    fn store_json_round_trip_keeps_every_field() {
        let mut s = Store::new();
        s.save_connection("Studio", "vnc://studio:5900", "studio:5900");
        s.record_history("Studio", "vnc://studio:5900", 1700000000, true);
        let text = s.encode();
        assert!(text.contains("Studio"));
        let back = Store::decode_or_new(&text);
        assert_eq!(back.version, 1);
        assert_eq!(back.connections.len(), 1);
        assert_eq!(back.connections[0].name, "Studio");
        assert_eq!(back.connections[0].url, "vnc://studio:5900");
        assert_eq!(back.history.len(), 1);
        assert_eq!(back.history[0].at, 1700000000);
        assert!(back.history[0].ok);
    }

    #[test]
    fn store_corrupt_or_future_json_yields_a_fresh_store() {
        let a = Store::decode_or_new("not json at all");
        assert!(a.connections.is_empty() && a.history.is_empty());
        let b = Store::decode_or_new(
            r#"{"version": 99, "connections": [], "history": [], "settings": {"theme": "dark"}}"#,
        );
        assert_eq!(b.version, 1);
        assert!(b.connections.is_empty());
        let c = Store::decode_or_new("{}");
        assert_eq!(c.version, 1);
        assert!(c.connections.is_empty() && c.history.is_empty());
    }

    #[test]
    fn store_settings_round_trip_and_old_files_get_defaults() {
        let mut s = Store::new();
        s.settings.color_scheme = "light".into();
        s.settings.zoom = 120;
        s.settings.font_smoothing = false;
        s.settings.sidebar_side = "right".into();
        s.settings.tab_layout = "topbar".into();
        s.settings.compact_rows = true;
        s.settings.compact_show_avatars = false;
        s.settings.compact_show_details = false;
        s.settings.blur_recent_addresses = false;
        s.settings.show_session_footer = false;
        s.settings.remember_default = false;
        s.settings.save_default = true;
        s.settings.reduce_motion = "on".into();
        s.settings.auto_reconnect = true;
        s.settings.hide_local_cursor = true;
        let back = Store::decode_or_new(&s.encode());
        assert_eq!(back.settings, s.settings);
        // An older file with only the removed theme setting gets defaults for everything new.
        let old = r#"{"version":1,"connections":[],"history":[],"settings":{"theme":"light"}}"#;
        let parsed = Store::decode_or_new(old);
        assert_eq!(parsed.settings, Settings::default());
        // A partial settings object keeps its known fields and defaults the rest.
        let partial = r#"{"version":1,"settings":{"zoom":110,"compact_rows":true}}"#;
        let parsed = Store::decode_or_new(partial);
        assert_eq!(parsed.settings.zoom, 110);
        assert!(parsed.settings.font_smoothing);
        assert!(parsed.settings.compact_rows);
        assert!(parsed.settings.compact_show_avatars);
        assert!(parsed.settings.compact_show_details);
        assert!(parsed.settings.blur_recent_addresses);
        assert_eq!(parsed.settings.sidebar_side, "left");
        assert_eq!(parsed.settings.tab_layout, "sidebar");
        assert_eq!(parsed.settings.color_scheme, "dark");
        // Older files that saved a collapsed sidebar load cleanly with the sidebar always shown.
        let legacy_collapsed = r#"{"version":1,"settings":{"sidebar_open":false}}"#;
        assert_eq!(
            Store::decode_or_new(legacy_collapsed).settings,
            Settings::default()
        );
    }

    #[test]
    fn store_reads_older_store_files_that_carried_a_theme_setting() {
        let old = r#"{"version":1,"connections":[{"id":"abc","name":"Studio","url":"vnc://studio:5900"}],"history":[{"url":"vnc://studio:5900","name":"Studio","at":42,"ok":true}],"settings":{"theme":"light"}}"#;
        let s = Store::decode_or_new(old);
        assert_eq!(s.connections.len(), 1);
        assert_eq!(s.history.len(), 1);
        assert_eq!(s.history[0].at, 42);
    }
}
