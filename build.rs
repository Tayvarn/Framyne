//! Stamps the app version at build time.
//!
//! Release builds on GitHub Actions pass `FRAMYNE_VERSION` from the release tag (`v0.8.3`),
//! so the version shown in the app always matches the GitHub release it was built for instead
//! of a hand-bumped number in `Cargo.toml`. Local builds fall back to the Cargo package
//! version.

fn main() {
    println!("cargo:rerun-if-env-changed=FRAMYNE_VERSION");
    let from_env = std::env::var("FRAMYNE_VERSION")
        .ok()
        .map(|v| v.trim().trim_start_matches(['v', 'V']).to_string())
        .filter(|v| v.chars().next().is_some_and(|c| c.is_ascii_digit()));
    let version = from_env.unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string());
    println!("cargo:rustc-env=FRAMYNE_VERSION={version}");
}
