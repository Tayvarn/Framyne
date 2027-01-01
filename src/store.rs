//! Persistent app data: saved connections and connection history.
//!
//! Everything here is pure data plus JSON encoding; file I/O lives in [`crate::paths`].
//! Passwords are never part of this model; they belong to [`crate::credentials`].

use serde::{Deserialize, Serialize};

pub const HISTORY_LIMIT: usize = 30;
pub const STORE_VERSION: u64 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedConnection {
    pub id: String,
    pub name: String,
    pub url: String,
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
    /// Start with the sidebar expanded. Toggling the sidebar updates this.
    pub sidebar_open: bool,
    /// `"left"` or `"right"`.
    pub sidebar_side: String,
    /// Denser rows in the sidebar and the home list.
    pub compact_rows: bool,
    /// Show letter-tile avatars in compact sidebar and recent rows.
    pub compact_show_avatars: bool,
    /// Show addresses and relative times in compact recent rows.
    pub compact_show_details: bool,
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
            sidebar_open: true,
            sidebar_side: "left".to_string(),
            compact_rows: false,
            compact_show_avatars: true,
            compact_show_details: true,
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
        match self.index_of_url(canonical) {
            Some(i) => {
                self.connections[i].name = final_name.to_string();
                i
            }
            None => {
                self.connections.push(SavedConnection {
                    id: id_for(canonical),
                    name: final_name.to_string(),
                    url: canonical.to_string(),
                });
                self.connections.len() - 1
            }
        }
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
        true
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
        let mut next = Vec::with_capacity(self.history.len() + 1);
        next.push(HistoryEntry {
            url: canonical.to_string(),
            name: name.to_string(),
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
        s.settings.sidebar_open = false;
        s.settings.sidebar_side = "right".into();
        s.settings.compact_rows = true;
        s.settings.compact_show_avatars = false;
        s.settings.compact_show_details = false;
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
        assert!(parsed.settings.sidebar_open);
        assert_eq!(parsed.settings.sidebar_side, "left");
        assert_eq!(parsed.settings.color_scheme, "dark");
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
