//! Starring the Framyne repository on GitHub through the `gh` CLI.
//!
//! Once the user has two or more sessions, Framyne asks GitHub in the background whether they
//! have already starred the MIT-licensed repository. The prompt is skipped when `gh` is missing,
//! not signed in, offline, or reports an error, so a starred user is never asked again. The
//! star action uses the same CLI and runs off the interface thread.

use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::sync::mpsc::Sender;

pub const REPO: &str = "tayvarn/framyne";
pub const URL: &str = "https://github.com/tayvarn/framyne";

const STAR_ENDPOINT: &str = "/user/starred/tayvarn/framyne";
const ACCEPT_HEADER: &str = "Accept: application/vnd.github+json";

/// Result of a background GitHub star operation, sent back to the app's poll loop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StarEvent {
    /// The check finished: `true` means the user already starred the repository.
    Checked(bool),
    /// The check could not determine whether the repository is starred.
    CheckUnavailable,
    /// The repository was starred successfully.
    Starred,
    /// The star request failed with a short reason.
    StarFailed(String),
}

/// What the starred check found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckOutcome {
    Starred,
    NotStarred,
    Unavailable(String),
}

/// Arguments for checking whether the signed-in user starred Framyne.
pub fn check_args() -> [&'static str; 4] {
    ["api", "-H", ACCEPT_HEADER, STAR_ENDPOINT]
}

/// Arguments for starring Framyne as the signed-in user.
pub fn star_args() -> [&'static str; 4] {
    ["api", "--method", "PUT", STAR_ENDPOINT]
}

/// Paths to try when looking for the GitHub CLI, including desktop-app install locations that
/// may not be on a GUI process's minimal `PATH`.
fn gh_candidates() -> Vec<PathBuf> {
    let mut paths = vec![PathBuf::from("gh")];
    if cfg!(target_os = "macos") {
        paths.push(PathBuf::from("/opt/homebrew/bin/gh"));
        paths.push(PathBuf::from("/usr/local/bin/gh"));
    } else if cfg!(target_os = "linux") {
        paths.push(PathBuf::from("/usr/local/bin/gh"));
        paths.push(PathBuf::from("/usr/bin/gh"));
    } else if cfg!(target_os = "windows") {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            paths.push(
                PathBuf::from(local)
                    .join("Programs")
                    .join("GitHub CLI")
                    .join("gh.exe"),
            );
        }
        paths.push(PathBuf::from(r"C:\Program Files\GitHub CLI\gh.exe"));
    }
    paths
}

/// Runs `gh` with `args`, trying the PATH entry and common install paths.
fn run_gh(args: &[&str]) -> Result<Output, String> {
    let mut last_err = String::new();
    for program in gh_candidates() {
        match Command::new(&program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
        {
            Ok(out) => return Ok(out),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                last_err = e.to_string();
            }
            Err(e) => return Err(format!("could not run gh: {e}")),
        }
    }
    Err(format!(
        "could not run gh ({last_err}); is the GitHub CLI installed?"
    ))
}

fn short_detail(stderr: &str, stdout: &str) -> String {
    let raw = if !stderr.trim().is_empty() {
        stderr.trim()
    } else {
        stdout.trim()
    };
    let line = raw.lines().next().unwrap_or(raw).trim();
    if line.is_empty() {
        "gh returned an error".to_string()
    } else {
        line.chars().take(160).collect()
    }
}

/// Classifies the result of the starred check call.
pub fn classify_check(success: bool, stderr: &str) -> CheckOutcome {
    if success {
        return CheckOutcome::Starred;
    }
    let detail = stderr.trim();
    if detail.contains("404") || detail.to_ascii_lowercase().contains("not found") {
        CheckOutcome::NotStarred
    } else {
        let message = if detail.is_empty() {
            "gh returned an error".to_string()
        } else {
            short_detail(detail, "")
        };
        CheckOutcome::Unavailable(message)
    }
}

/// Checks with `gh` whether the signed-in user already starred Framyne.
pub fn run_check() -> CheckOutcome {
    match run_gh(&check_args()) {
        Ok(out) => classify_check(out.status.success(), &String::from_utf8_lossy(&out.stderr)),
        Err(detail) => CheckOutcome::Unavailable(detail),
    }
}

/// Stars Framyne with `gh`, returning a short error on failure.
pub fn run_star() -> Result<(), String> {
    match run_gh(&star_args())? {
        out if out.status.success() => Ok(()),
        out => Err(short_detail(
            &String::from_utf8_lossy(&out.stderr),
            &String::from_utf8_lossy(&out.stdout),
        )),
    }
}

/// Runs the starred check on a background thread and reports it to `tx`.
pub fn spawn_check(tx: Sender<StarEvent>, wake: Box<dyn Fn() + Send + Sync>) {
    std::thread::spawn(move || {
        let event = match run_check() {
            CheckOutcome::Starred => StarEvent::Checked(true),
            CheckOutcome::NotStarred => StarEvent::Checked(false),
            CheckOutcome::Unavailable(_) => StarEvent::CheckUnavailable,
        };
        let _ = tx.send(event);
        wake();
    });
}

/// Stars Framyne on a background thread and reports the result to `tx`.
pub fn spawn_star(tx: Sender<StarEvent>, wake: Box<dyn Fn() + Send + Sync>) {
    std::thread::spawn(move || {
        let event = match run_star() {
            Ok(()) => StarEvent::Starred,
            Err(detail) => StarEvent::StarFailed(detail),
        };
        let _ = tx.send(event);
        wake();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_asks_github_whether_framyne_is_starred() {
        let args = check_args();
        assert_eq!(args[0], "api");
        assert_eq!(args[1], "-H");
        assert_eq!(args[2], "Accept: application/vnd.github+json");
        assert_eq!(args[3], "/user/starred/tayvarn/framyne");
        assert_eq!(REPO, "tayvarn/framyne");
        assert_eq!(URL, "https://github.com/tayvarn/framyne");
        assert_eq!(gh_candidates()[0], PathBuf::from("gh"));
    }

    #[test]
    fn star_puts_a_star_for_framyne() {
        let args = star_args();
        assert_eq!(args[0], "api");
        assert_eq!(args[1], "--method");
        assert_eq!(args[2], "PUT");
        // The endpoint is shared with the check, so the star lands on the same repository.
        assert_eq!(check_args()[3], "/user/starred/tayvarn/framyne");
        assert!(args.contains(&"/user/starred/tayvarn/framyne"));
    }

    #[test]
    fn check_outcomes_distinguish_starred_unstarred_and_unavailable() {
        assert_eq!(classify_check(true, ""), CheckOutcome::Starred);
        assert_eq!(
            classify_check(false, "gh: Not Found (HTTP 404)\n"),
            CheckOutcome::NotStarred
        );
        match classify_check(false, "HTTP 401: Bad credentials\n") {
            CheckOutcome::Unavailable(msg) => assert!(msg.contains("401")),
            other => panic!("expected Unavailable, got {other:?}"),
        }
        match classify_check(false, "") {
            CheckOutcome::Unavailable(msg) => assert!(msg.contains("gh returned an error")),
            other => panic!("expected Unavailable, got {other:?}"),
        }
    }
}
