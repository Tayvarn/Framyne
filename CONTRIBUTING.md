# Contributing to Framyne

Thanks for taking the time to contribute. Bug reports, fixes, tests and documentation improvements are all welcome. By participating, you agree to the [Code of Conduct](CODE_OF_CONDUCT.md). Please report security problems privately as described in [SECURITY.md](SECURITY.md), not in public issues.

## Ground rules

- **Keep dependencies minimal.** Framyne uses Rune and its companion crates (`rune-kit` and the theme package, pinned to the same revision), `serde`/`serde_json`, and `ureq` for the update check. New dependencies need a short justification in the pull request: what they replace, their licence, and why the standard library or Rune cannot do it. Update `Cargo.lock` and refresh `THIRD_PARTY_NOTICES.md` and `licenses/` in the same pull request when dependencies or bundled assets change.
- **Keep the scope focused.** Windows, macOS and Linux desktops; VNC over RFB 3.3/3.7/3.8. Changes to the project name, supported platforms or scope should be agreed with the maintainer first.

## Development setup

You need Rust 1.99.1 (pinned in `rust-toolchain.toml`; `rustup` installs it automatically). On Linux, install the native packages Rune needs:

```sh
sudo apt-get install -y --no-install-recommends \
  ca-certificates lld libvulkan1 mesa-vulkan-drivers \
  libxkbcommon-dev libwayland-dev libx11-dev libxcb1-dev \
  libxcursor-dev libxrandr-dev libxi-dev libxext-dev \
  libfontconfig-dev libfreetype-dev libdbus-1-dev pkg-config
```

The first build compiles Rune from its pinned git revision and takes several minutes. Later builds are incremental.

```sh
cargo build --release --locked             # target/release/framyne
cargo test --all-targets --locked          # unit, protocol and headless UI tests
cargo clippy --all-targets --locked -- -D warnings
cargo fmt --check
cargo run                              # launch the app
```

### Integration tests

The integration suite builds a TigerVNC container and drives the release binary's `--selftest-connect` mode through the same session worker and protocol code as the UI:

```sh
bash tests/integration/run.sh target/release/framyne
```

### Design screenshots

The screenshots in `docs/design/` are rendered headlessly from the app's own scenes:

```sh
cargo run --features dev-tools -- --snap /tmp/home.png --scene welcome
./scripts/render_design.sh
```

The `--snap` CLI and scene definitions live in `src/main.rs` and `demo_scene` in `src/app.rs`. The `dev-tools` feature is never enabled in release builds.

## Pull requests

- Commit subjects and pull request titles follow Conventional Commits: `type(scope): imperative summary`, lowercase, no trailing period, at most 72 characters (for example `fix(rfb): handle split framebuffer rectangles`).
- Keep each pull request focused. Describe what changed, why, and how it was tested.
- CI (`.github/workflows/ci.yml`) must pass: formatting, Clippy, tests on Linux, macOS and Windows, a release-profile compile check, plus the Docker integration suite on Linux. Pushes to `main` also build the release binaries on all three platforms to warm the caches used by tag releases.
- Update documentation when behaviour or controls change. Keep `README.md`, `docs/DESIGN.md` and in-app wording consistent.

## Release process

Releases are cut from `main`, and the tag matches the version in `Cargo.toml`:

1. Update `version` in `Cargo.toml` and run `cargo check --all-targets` so `Cargo.lock` records the same version. Merge the change through a pull request with green CI.
2. Tag the merged commit on `main` and push the tag:

```sh
git tag v0.8.3
git push origin v0.8.3
```

Pushing a `v*` tag runs `.github/workflows/release.yml`, which verifies that the tag matches `Cargo.toml`, builds Linux x86-64, macOS arm64 and Windows x86-64 artifacts on native runners, writes `SHA256SUMS.txt` and publishes a GitHub Release. The workflow passes the tag as `FRAMYNE_VERSION`, and `build.rs` stamps that version into the app, so the version shown in Framyne always matches the release tag.

The release workflow packages unsigned artifacts (macOS is ad-hoc signed only), includes `LICENSE`, `THIRD_PARTY_NOTICES.md` and the license files under `licenses/`, and never enables the `dev-tools` feature.

## Reporting bugs

Open an issue using the bug report template at [github.com/Tayvarn/Framyne/issues](https://github.com/Tayvarn/Framyne/issues) with:

- the Framyne version (shown in **Settings → About**);
- your operating system and desktop session (X11, Wayland, Windows or macOS);
- the VNC server software and version;
- steps to reproduce and the exact error message shown by Framyne.
