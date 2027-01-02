//! App version and GitHub release update checks.
//!
//! The current version comes from the release tag when built by GitHub Actions (see
//! `build.rs`). Checking for updates asks GitHub for the latest published release, compares it
//! with the running version, and opens the release page in the user's browser so they can
//! download the installer for their platform.

use serde_json::Value;
use std::process::{Command, Stdio};

/// The GitHub repository that publishes Framyne releases.
pub const REPO: &str = "Tayvarn/Framyne";
/// Human-facing releases page.
pub const RELEASES_URL: &str = "https://github.com/Tayvarn/Framyne/releases";
/// Tayvarn's website, linked from Settings → About.
pub const TAYVARN_URL: &str = "https://tayvarn.net";
/// GitHub REST endpoint for the latest published release.
pub const LATEST_RELEASE_API: &str = "https://api.github.com/repos/Tayvarn/Framyne/releases/latest";

/// The version of this build: the GitHub release tag in official builds, otherwise the crate
/// version.
pub fn current_version() -> &'static str {
    env!("FRAMYNE_VERSION")
}

/// A published GitHub release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    /// Version without the leading `v`, e.g. `"0.8.3"`.
    pub version: String,
    /// Page the user should visit to download the release.
    pub url: String,
}

/// Removes a leading `v`/`V` and surrounding whitespace from a release tag.
pub fn normalize_version(tag: &str) -> String {
    tag.trim().trim_start_matches(['v', 'V']).to_string()
}

fn version_parts(version: &str) -> (Vec<u64>, Option<String>) {
    let version = normalize_version(version);
    let version = version.trim();
    let (core, pre) = match version.find(['-', '+']) {
        Some(i) => (&version[..i], Some(&version[i + 1..])),
        None => (version, None),
    };
    let nums = core
        .split('.')
        .map(|p| p.parse::<u64>().unwrap_or(0))
        .collect();
    let pre = pre.filter(|p| !p.is_empty()).map(str::to_string);
    (nums, pre)
}

/// Whether `latest` is a newer release than `current`.
pub fn is_newer(latest: &str, current: &str) -> bool {
    let (l, l_pre) = version_parts(latest);
    let (c, c_pre) = version_parts(current);
    let len = l.len().max(c.len());
    for i in 0..len {
        let lv = l.get(i).copied().unwrap_or(0);
        let cv = c.get(i).copied().unwrap_or(0);
        if lv != cv {
            return lv > cv;
        }
    }
    // Same core version: a final release is newer than a pre-release of it.
    l_pre.is_none() && c_pre.is_some()
}

/// Extracts the release version and download page from GitHub's latest-release JSON.
pub fn parse_latest(body: &str) -> Result<Release, String> {
    let root: Value = serde_json::from_str(body)
        .map_err(|_| "GitHub sent a reply Framyne could not read.".to_string())?;
    let tag = root
        .get("tag_name")
        .and_then(Value::as_str)
        .map(normalize_version)
        .filter(|v| !v.is_empty())
        .ok_or_else(|| "GitHub's reply did not include a release version.".to_string())?;
    let url = root
        .get("html_url")
        .and_then(Value::as_str)
        .filter(|u| u.starts_with("https://github.com/"))
        .unwrap_or(RELEASES_URL)
        .to_string();
    Ok(Release { version: tag, url })
}

/// Asks GitHub for the latest published release using the system `curl` command, keeping the
/// TLS stack out of Framyne's binary (the same helper-process approach used for credentials and
/// opening links).
pub fn fetch_latest() -> Result<Release, String> {
    let user_agent = format!("Framyne/{}", current_version());
    let output = Command::new("curl")
        .args([
            "-sS",
            "-L",
            "--connect-timeout",
            "6",
            "--max-time",
            "12",
            "--fail-with-body",
            "-H",
            "Accept: application/vnd.github+json",
            "-H",
            &format!("User-Agent: {user_agent}"),
            "-w",
            "\n%{http_code}",
            LATEST_RELEASE_API,
        ])
        .stdin(Stdio::null())
        .output()
        .map_err(|_| {
            "Could not check for updates: curl is not installed on this computer.".to_string()
        })?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let (body, status) = stdout.rsplit_once('\n').unwrap_or((&stdout, ""));
    if !output.status.success() && status.is_empty() {
        return Err(
            "Could not reach GitHub. Check your internet connection and try again.".to_string(),
        );
    }
    match status.trim() {
        "404" => Err("No published release was found on GitHub for Framyne.".to_string()),
        "200" => parse_latest(body),
        "" => {
            Err("Could not reach GitHub. Check your internet connection and try again.".to_string())
        }
        code => Err(format!("GitHub returned an unexpected response ({code}).")),
    }
}

/// Whether `url` is one of the HTTPS pages Framyne may open in the browser.
pub fn is_allowed_url(url: &str) -> bool {
    url.starts_with("https://github.com/")
        || url == TAYVARN_URL
        || url.starts_with("https://tayvarn.net/")
        || url.starts_with("https://tayvarn.net?")
        || url.starts_with("https://tayvarn.net#")
}

/// Opens an allowed Framyne or Tayvarn page in the user's default browser.
pub fn open_url(url: &str) -> bool {
    if !is_allowed_url(url) {
        return false;
    }
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = Command::new("open");
        c.arg(url);
        c
    };
    #[cfg(target_os = "windows")]
    let mut cmd = {
        let mut c = Command::new("cmd");
        c.args(["/C", "start", ""]).arg(url);
        c
    };
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let mut cmd = {
        let mut c = Command::new("xdg-open");
        c.arg(url);
        c
    };
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_normalise_and_compare_numerically() {
        assert_eq!(normalize_version(" v0.8.3 "), "0.8.3");
        assert_eq!(normalize_version("V1.0.0"), "1.0.0");
        assert!(is_newer("0.9.0", "0.8.2"));
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(is_newer("1.0.0", "0.99.99"));
        assert!(is_newer("v0.8.3", "0.8.2"));
        assert!(!is_newer("0.8.2", "0.8.2"));
        assert!(!is_newer("0.8.1", "0.8.2"));
        assert!(is_newer("0.8.2", "0.8.2-beta.1"));
        assert!(!is_newer("0.8.2-beta.1", "0.8.2"));
    }

    #[test]
    fn release_json_yields_version_and_download_page() {
        let body = r#"{
            "tag_name": "v0.8.3",
            "html_url": "https://github.com/Tayvarn/Framyne/releases/tag/v0.8.3",
            "name": "Framyne 0.8.3"
        }"#;
        let rel = parse_latest(body).unwrap();
        assert_eq!(rel.version, "0.8.3");
        assert_eq!(
            rel.url,
            "https://github.com/Tayvarn/Framyne/releases/tag/v0.8.3"
        );
    }

    #[test]
    fn release_json_falls_back_to_the_releases_page_and_rejects_bad_replies() {
        let body = r#"{"tag_name":"v1.2.0","html_url":"javascript:alert(1)"}"#;
        assert_eq!(parse_latest(body).unwrap().url, RELEASES_URL);
        let no_tag = r#"{"html_url":"https://github.com/Tayvarn/Framyne/releases"}"#;
        assert!(parse_latest(no_tag).is_err());
        assert!(parse_latest("not json").is_err());
    }

    #[test]
    fn current_version_is_a_plain_number() {
        let v = current_version();
        assert!(!v.is_empty());
        assert!(!v.starts_with('v'));
        assert!(v.chars().next().unwrap().is_ascii_digit());
    }

    #[test]
    fn open_url_only_accepts_framynes_own_https_pages() {
        assert_eq!(TAYVARN_URL, "https://tayvarn.net");
        assert!(is_allowed_url(TAYVARN_URL));
        assert!(is_allowed_url("https://tayvarn.net/"));
        assert!(is_allowed_url("https://tayvarn.net/brand"));
        assert!(is_allowed_url(RELEASES_URL));
        assert!(is_allowed_url("https://github.com/Tayvarn/Framyne"));
        assert!(!is_allowed_url("https://tayvarn.net.evil.example"));
        assert!(!is_allowed_url("https://evil.example/tayvarn.net"));
        assert!(!is_allowed_url("http://tayvarn.net"));
        assert!(!is_allowed_url("file:///etc/passwd"));
        assert!(!is_allowed_url("http://example.com"));
        assert!(!open_url("file:///etc/passwd"));
        assert!(!open_url("http://example.com"));
    }
}
