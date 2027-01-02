<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="branding/wordmark-light.svg">
    <img src="branding/wordmark-dark.svg" alt="Framyne" width="400">
  </picture>
</p>

<p align="center">
  <strong>A fast, native VNC client for Windows, macOS and Linux.</strong><br>
  Built in Rust with <a href="https://github.com/anomalyco/rune">Rune</a>.
</p>

<p align="center">
  <a href="https://github.com/Tayvarn/Framyne/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/Tayvarn/Framyne?style=flat-square&color=0369C9"></a>
  <a href="https://github.com/Tayvarn/Framyne/actions/workflows/ci.yml"><img alt="CI" src="https://img.shields.io/github/actions/workflow/status/Tayvarn/Framyne/ci.yml?branch=main&style=flat-square&label=ci"></a>
  <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-071521?style=flat-square"></a>
</p>

![Framyne home](docs/design/01-home.png)

![Framyne settings](docs/design/10-settings-layout.png)

![Framyne in light mode](docs/design/15-home-light.png)

Framyne is a desktop VNC client for connecting to remote screens over RFB. It talks to standard RFB 3.3, 3.7 and 3.8 servers using None or VNC Authentication security, and shows the remote framebuffer in a native window built with Rune and `rune-kit`.

## Features

- **Connect by URL** — enter a `vnc://host[:port]` address with inline validation. Port 5900 is used when none is given, and IPv6 literals such as `vnc://[fd7a::1]:5901` are supported.
- **Saved connections** — optionally name and save an address. Saved rows have a menu to connect (or disconnect when already connected), rename, edit the icon and colour, or delete. Each connection keeps the same tile across saved rows, sessions and recent history, with an optional custom icon and colour.
- **Multiple sessions** — keep several sessions open at once, listed in the sidebar or shown as tabs in a top bar.
- **Pop-out windows** — move a connected session into its own resizable window, toggle full screen with `F11`, and dock it back into the main window. Pop-outs keep running when the main window is closed.
- **Hide local cursor** — on by default, hides your computer's pointer over a connected remote screen so only the remote cursor is visible. The local pointer returns over Framyne's controls and when you leave the screen.
- **Passwords** — connect to servers using None or VNC Authentication security. **Remember password** stores secrets in the operating system's secure store: macOS Keychain, Windows Credential Manager, or Linux Secret Service via `secret-tool` (from `libsecret-tools`).
- **History** — recent connection attempts are grouped by day, searchable, and ready to reconnect. Up to 30 entries are kept.
- **Appearance and layout** — dark and light color schemes, interface zoom from 90% to 125%, font smoothing for thinner grayscale text, reduced motion, sidebar or top bar session tabs, sidebar side, compact rows (with optional avatars and recent details), and the session footer.
- **Settings** — searchable panes for General, Appearance, Layout, Shortcuts and About. The About pane shows the app version and checks GitHub Releases for updates, with a link to download a newer release.
- **Keyboard shortcuts** — open a new connection (`⌘N` / `Ctrl+N`), open Settings (`⌘,` / `Ctrl+,`), zoom in and out (`⌘+` / `⌘-`, or `Ctrl++` / `Ctrl+-`, with `⌘0` / `Ctrl+0` to reset), close the active session (`⌘W` / `Ctrl+W`), and leave Settings with `Esc`.
- **Native interface** — built with Rune's `rune-kit` components and theme tokens. See [docs/DESIGN.md](docs/DESIGN.md).
- **Star Framyne** — with two or more sessions open, Framyne checks the GitHub CLI (`gh`) for whether you already starred the MIT-licensed [Framyne repository](https://github.com/Tayvarn/Framyne). If you have not, a toast offers a **Star on GitHub** button that stars it through `gh`; if you already starred it, the toast never appears.

## Installation

Download the archive for your platform from the [latest release](https://github.com/Tayvarn/Framyne/releases/latest):

| Platform | Artifact |
| --- | --- |
| Linux x86-64 | `framyne-<version>-linux-x86_64.tar.gz` |
| macOS arm64 | `framyne-<version>-macos-arm64.dmg` |
| Windows x86-64 | `framyne-<version>-windows-x86_64.zip` |

Every release includes `SHA256SUMS.txt` so you can verify your download.

Framyne builds are unsigned (macOS builds are ad-hoc signed only), so Gatekeeper and SmartScreen may warn on first launch. On macOS, open the DMG and drag `Framyne.app` to Applications. If Gatekeeper blocks the first launch, right-click `Framyne.app` and choose **Open**, or clear the quarantine flag:

```sh
xattr -dr com.apple.quarantine /Applications/Framyne.app
```

Linux builds require a Vulkan driver (lavapipe works), X11 or Wayland, and the desktop libraries fontconfig, FreeType, D-Bus and xkbcommon.

## Build from source

You need Rust 1.99.1 (`rustup` installs it automatically from `rust-toolchain.toml`). On Linux, install the native packages listed in [`.github/workflows/ci.yml`](.github/workflows/ci.yml).

```sh
cargo build --release --locked
cargo test --all-targets --locked
cargo clippy --all-targets --locked -- -D warnings
bash tests/integration/run.sh target/release/framyne   # requires Docker
```

The VNC integration tests start real TigerVNC servers in Docker. `scripts/render_design.sh` regenerates the screenshots in `docs/design/` from the app's own scenes.

## Usage

Connect straight from the command line with one or more VNC URLs (each opens a session):

```sh
framyne vnc://192.168.1.20:5900
```

1. Enter an address such as `vnc://192.168.1.20:5900` and press Enter or click **Connect**.
2. Optionally add a name and password, and enable **Save connection** to keep it in the sidebar.
3. If the server requires a password, enter it on the **Password required** screen. Enable **Remember password** to save it in your system keychain.
4. Open more sessions from **Home**, the top bar's **New connection** action, or with `⌘N` / `Ctrl+N`. Switch, disconnect or close sessions in the sidebar or in the top bar tabs. Use the pop-out button in a connected session's header to open it in its own window.
5. Open **Settings** from the gear in the sidebar or top bar, or with `⌘,` / `Ctrl+,`. Use the rail or search to find a setting. **Back to app** or `Esc` returns to the previous view.

Settings, saved connections and history are stored in `framyne.json`:

| Platform | Location |
| --- | --- |
| Linux | `$XDG_CONFIG_HOME/framyne/framyne.json` (default `~/.config/framyne/framyne.json`) |
| macOS | `~/Library/Application Support/Framyne/framyne.json` |
| Windows | `%APPDATA%\Framyne\framyne.json` |

## Limitations

- Supports RFB 3.3, 3.7 and 3.8 with security types None and VNC Authentication, and the Raw, CopyRect and DesktopSize encodings. Tight, ZRLE, VeNCrypt, RA2 and TLS are not implemented.
- No clipboard UI, file transfer, audio, SSH tunnelling or colour-map pixel formats.
- One main window with sessions in the sidebar or top bar tabs; connected sessions can pop out, but there are no draggable tabs.

## Documentation

- [docs/DESIGN.md](docs/DESIGN.md) — interface overview and screenshots.
- [docs/BRANDING.md](docs/BRANDING.md) — logo, colours, typography and voice.
- [CONTRIBUTING.md](CONTRIBUTING.md) — development setup, tests, commit style and releases.
- [SECURITY.md](SECURITY.md) — reporting vulnerabilities privately.
- [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) — community expectations and enforcement.
- [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) — bundled fonts and third-party licenses.

## License

[MIT](LICENSE) © 2027 Fraser Griffiths. Framyne is a Tayvarn product. The interface bundles Outfit with Inter as a symbol fallback under the SIL Open Font License 1.1; see [docs/BRANDING.md](docs/BRANDING.md) and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for all bundled third-party components.
