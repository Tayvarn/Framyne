//! VNC URL parsing and validation.
//!
//! Accepted form: `vnc://host[:port]` (a single trailing `/` is tolerated). The port defaults to
//! 5900. IPv6 literals must be bracketed: `vnc://[::1]:5901`.

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UrlError {
    Empty,
    MissingScheme,
    UnsupportedScheme,
    MissingHost,
    InvalidHost,
    InvalidPort,
    UserInfoNotAllowed,
    PathNotAllowed,
}

impl UrlError {
    /// Short, human-readable explanation for an invalid VNC URL.
    pub fn message(self) -> &'static str {
        match self {
            UrlError::Empty => "Enter a VNC address, for example vnc://192.168.1.20:5900",
            UrlError::MissingScheme => "The address must start with vnc://",
            UrlError::UnsupportedScheme => "Only vnc:// addresses are supported",
            UrlError::MissingHost => {
                "The address is missing a host name, for example vnc://host:5900"
            }
            UrlError::InvalidHost => "The host name contains characters that are not allowed",
            UrlError::InvalidPort => "The port must be a whole number between 1 and 65535",
            UrlError::UserInfoNotAllowed => {
                "User names and passwords cannot be part of the address; you will be asked for the password"
            }
            UrlError::PathNotAllowed => "A VNC address cannot have a path, query or fragment",
        }
    }
}

impl fmt::Display for UrlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message())
    }
}

impl std::error::Error for UrlError {}

/// A validated VNC endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VncUrl {
    /// Host without IPv6 brackets.
    pub host: String,
    pub port: u16,
    /// Canonical text form, used as storage key: `vnc://host:port`.
    pub canonical: String,
    /// Compact `host:port` for display.
    pub display: String,
    /// Host in URL form (IPv6 literals keep their brackets).
    pub host_url: String,
}

/// Parses `input` as a VNC URL.
pub fn parse(input: &str) -> Result<VncUrl, UrlError> {
    let s = input.trim();
    if s.is_empty() {
        return Err(UrlError::Empty);
    }
    let lower = s.to_ascii_lowercase();
    if let Some(rest) = lower.strip_prefix("vnc://") {
        // Keep the original casing of the address part.
        parse_authority(&s[s.len() - rest.len()..])
    } else if s.contains("://") {
        Err(UrlError::UnsupportedScheme)
    } else {
        Err(UrlError::MissingScheme)
    }
}

fn parse_authority(mut rest: &str) -> Result<VncUrl, UrlError> {
    if let Some(stripped) = rest.strip_suffix('/') {
        rest = stripped;
    }
    if rest.is_empty() {
        return Err(UrlError::MissingHost);
    }
    if rest.contains('/') || rest.contains('?') || rest.contains('#') {
        return Err(UrlError::PathNotAllowed);
    }
    if rest.contains('@') {
        return Err(UrlError::UserInfoNotAllowed);
    }
    if rest.chars().any(|c| (c as u32) <= 0x20 || c == '\u{7f}') {
        return Err(UrlError::InvalidHost);
    }

    let (host, host_url, port_text): (String, String, &str) =
        if let Some(after) = rest.strip_prefix('[') {
            let close = after.find(']').ok_or(UrlError::InvalidHost)?;
            let inner = &after[..close];
            if inner.is_empty() {
                return Err(UrlError::MissingHost);
            }
            if !valid_ipv6_literal(inner) {
                return Err(UrlError::InvalidHost);
            }
            let tail = &after[close + 1..];
            let port_text = if tail.is_empty() {
                ""
            } else if let Some(p) = tail.strip_prefix(':') {
                if p.is_empty() {
                    return Err(UrlError::InvalidPort);
                }
                p
            } else {
                return Err(UrlError::InvalidHost);
            };
            (inner.to_string(), format!("[{inner}]"), port_text)
        } else {
            if rest.contains('[') || rest.contains(']') {
                return Err(UrlError::InvalidHost);
            }
            match rest.find(':') {
                Some(i) => {
                    let host = &rest[..i];
                    let port = &rest[i + 1..];
                    if port.is_empty() || port.contains(':') {
                        return Err(UrlError::InvalidPort);
                    }
                    if host.is_empty() {
                        return Err(UrlError::MissingHost);
                    }
                    if !valid_hostname(host) {
                        return Err(UrlError::InvalidHost);
                    }
                    (host.to_string(), host.to_string(), port)
                }
                None => {
                    if !valid_hostname(rest) {
                        return Err(UrlError::InvalidHost);
                    }
                    (rest.to_string(), rest.to_string(), "")
                }
            }
        };

    let port: u16 = if port_text.is_empty() {
        5900
    } else {
        if port_text.len() > 5 || !port_text.bytes().all(|b| b.is_ascii_digit()) {
            return Err(UrlError::InvalidPort);
        }
        let parsed: u64 = port_text.parse().map_err(|_| UrlError::InvalidPort)?;
        if parsed == 0 || parsed > 65535 {
            return Err(UrlError::InvalidPort);
        }
        parsed as u16
    };

    Ok(VncUrl {
        canonical: format!("vnc://{host_url}:{port}"),
        display: format!("{host}:{port}"),
        host,
        host_url,
        port,
    })
}

fn valid_hostname(host: &str) -> bool {
    if host.len() > 253 || host.starts_with('-') || host.ends_with('-') {
        return false;
    }
    if host.starts_with('.') || host.ends_with('.') {
        return false;
    }
    let mut label_len = 0usize;
    for b in host.bytes() {
        let ok = b.is_ascii_alphanumeric() || b == b'-' || b == b'.' || b == b'_';
        if !ok {
            return false;
        }
        if b == b'.' {
            if label_len == 0 {
                return false;
            }
            label_len = 0;
        } else {
            if b == b'-' && label_len == 0 {
                return false;
            }
            label_len += 1;
            if label_len > 63 {
                return false;
            }
        }
    }
    label_len > 0
}

fn valid_ipv6_literal(s: &str) -> bool {
    if s.is_empty() || s.len() > 45 {
        return false;
    }
    let mut colons = 0;
    for c in s.chars() {
        let hex = c.is_ascii_hexdigit();
        if c == ':' {
            colons += 1;
        } else if !(hex || c == '.') {
            return false;
        }
    }
    colons >= 2
}

#[cfg(test)]
mod tests {
    use super::*;

    fn err_of(input: &str) -> Option<UrlError> {
        parse(input).err()
    }

    #[test]
    fn parses_host_and_port() {
        let u = parse("vnc://192.168.1.20:5901").unwrap();
        assert_eq!(u.host, "192.168.1.20");
        assert_eq!(u.port, 5901);
        assert_eq!(u.canonical, "vnc://192.168.1.20:5901");
        assert_eq!(u.display, "192.168.1.20:5901");
    }

    #[test]
    fn defaults_port_to_5900() {
        let u = parse("vnc://tiny-box.taildd7242.ts.net").unwrap();
        assert_eq!(u.port, 5900);
        assert_eq!(u.canonical, "vnc://tiny-box.taildd7242.ts.net:5900");
    }

    #[test]
    fn trims_whitespace_and_one_trailing_slash() {
        let u = parse("  vnc://office-pc:5902/ ").unwrap();
        assert_eq!(u.host, "office-pc");
        assert_eq!(u.port, 5902);
        assert_eq!(u.canonical, "vnc://office-pc:5902");
    }

    #[test]
    fn parses_bracketed_ipv6() {
        let u = parse("vnc://[fd7a:115c:a1e0::1]:5905").unwrap();
        assert_eq!(u.host, "fd7a:115c:a1e0::1");
        assert_eq!(u.host_url, "[fd7a:115c:a1e0::1]");
        assert_eq!(u.port, 5905);
        assert_eq!(u.canonical, "vnc://[fd7a:115c:a1e0::1]:5905");
        let d = parse("vnc://[::1]").unwrap();
        assert_eq!(d.port, 5900);
        assert_eq!(d.canonical, "vnc://[::1]:5900");
    }

    #[test]
    fn accepts_uppercase_scheme_and_preserves_host_case() {
        let u = parse("VNC://Host.Example:5900").unwrap();
        assert_eq!(u.canonical, "vnc://Host.Example:5900");
    }

    #[test]
    fn rejects_empty_input() {
        assert_eq!(err_of(""), Some(UrlError::Empty));
        assert_eq!(err_of("   "), Some(UrlError::Empty));
    }

    #[test]
    fn rejects_missing_or_unsupported_scheme() {
        assert_eq!(err_of("192.168.1.5:5900"), Some(UrlError::MissingScheme));
        assert_eq!(
            err_of("http://example.com"),
            Some(UrlError::UnsupportedScheme)
        );
        assert_eq!(err_of("rdp://host:3389"), Some(UrlError::UnsupportedScheme));
    }

    #[test]
    fn rejects_missing_host() {
        assert_eq!(err_of("vnc://"), Some(UrlError::MissingHost));
        assert_eq!(err_of("vnc:///"), Some(UrlError::MissingHost));
        assert_eq!(err_of("vnc://:5900"), Some(UrlError::MissingHost));
        assert_eq!(err_of("vnc://[]"), Some(UrlError::MissingHost));
    }

    #[test]
    fn rejects_invalid_ports() {
        assert_eq!(err_of("vnc://host:"), Some(UrlError::InvalidPort));
        assert_eq!(err_of("vnc://host:0"), Some(UrlError::InvalidPort));
        assert_eq!(err_of("vnc://host:65536"), Some(UrlError::InvalidPort));
        assert_eq!(err_of("vnc://host:59a0"), Some(UrlError::InvalidPort));
        assert_eq!(err_of("vnc://host:-1"), Some(UrlError::InvalidPort));
        assert_eq!(err_of("vnc://host:1:2"), Some(UrlError::InvalidPort));
    }

    #[test]
    fn rejects_invalid_hosts() {
        assert_eq!(err_of("vnc://bad host:5900"), Some(UrlError::InvalidHost));
        assert_eq!(err_of("vnc://host!name"), Some(UrlError::InvalidHost));
        assert_eq!(
            err_of("vnc://-leading.example"),
            Some(UrlError::InvalidHost)
        );
        assert_eq!(err_of("vnc://[not-ipv6]"), Some(UrlError::InvalidHost));
        assert_eq!(err_of("vnc://[::1"), Some(UrlError::InvalidHost));
    }

    #[test]
    fn rejects_credentials_in_url() {
        assert_eq!(
            err_of("vnc://user:secret@host:5900"),
            Some(UrlError::UserInfoNotAllowed)
        );
    }

    #[test]
    fn rejects_paths_queries_fragments() {
        assert_eq!(
            err_of("vnc://host:5900/extra"),
            Some(UrlError::PathNotAllowed)
        );
        assert_eq!(
            err_of("vnc://host:5900?x=1"),
            Some(UrlError::PathNotAllowed)
        );
        assert_eq!(
            err_of("vnc://host:5900#top"),
            Some(UrlError::PathNotAllowed)
        );
    }

    #[test]
    fn error_messages_are_specific() {
        assert!(UrlError::Empty.message().contains("vnc://"));
        assert!(UrlError::InvalidPort.message().contains("65535"));
        assert!(UrlError::UnsupportedScheme.message().contains("vnc://"));
    }
}
