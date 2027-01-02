# Framyne design

Framyne is a native desktop VNC client built with [Rune](https://github.com/anomalyco/rune) and its `rune-kit` component library. The interface pairs a collapsible sidebar — or a top bar of session tabs — with a rounded main panel that shows either the Home form or the active remote session. It uses the bundled Outfit typeface and Framyne's window-cursor mark; the app keeps its quiet dark grey and light themes with Framyne blue as a small accent on the mark (light schemes), primary buttons, links and focus.

The design follows a few principles:

- **Quiet chrome, clear focus.** Hairline borders, restrained surfaces and a single blue accent keep attention on the remote screen.
- **Native behaviour.** Buttons, inputs, switches, selects, menus, dialogs, toasts and motion come from `rune-kit` rather than custom reimplementations.
- **Immediate feedback.** Settings apply as soon as they change, connection errors explain what happened and what to do next, and controls show clear hover, focus, disabled and pressed states.
- **Two complete themes.** Dark and light token sets cover the whole interface, the brand mark and the native window chrome.

## Layout

**Sidebar.** The sidebar holds the Framyne window-cursor mark and Outfit wordmark, the collapse toggle, a **Home** row, the **Sessions** list, the **Saved** list, and the **Settings** row with the version footer. Toggling the sidebar updates the **Sidebar on launch** setting. When collapsed, a floating button restores it. Saved connection rows have a three-dot menu with **Connect** (or **Disconnect** when that address already has a session), **Rename**, **Edit** and **Delete**. A connection's tile follows its canonical URL, so saved rows, session rows, the session header and recent history show the same tile; **Edit** can set a custom one- or two-character icon or emoji and background colour.

**Top bar tabs.** With **Navigation** set to **Top bar**, the sidebar is replaced by a 52 pt bar across the top holding the brand, a **Home** button, a bordered tab track, a **New connection** action and a **Settings** button, with a hairline along its bottom edge. A vertical hairline separates the brand from the navigation. The track holds the open sessions as horizontally scrolling tabs (tile, title, optional status mark and close button); the selected tab uses a bordered pill. Selecting a tab shows that session and closing one removes it; an empty track centres a terminal glyph with "No open sessions". **New connection** opens the Home form with an empty address field. Saved connections move into a **Saved connections** section on Home, where they keep the same connect and three-dot menu as the sidebar. The bar keeps clear of overlaid window controls along the leading or trailing edge, and the main panel spans the full width below it.

**Home.** The connect form has the title "Connect to a screen", a URL field with inline validation, a **Connect** button, optional name and password fields, **Remember password** and **Save connection** switches, and a keychain note. **Remember password** stays disabled until a password is entered. Below it, **Recent connections** groups history into Today, Yesterday and Older; a search field beside the heading filters the list, and **Clear** empties it. With no history, a short empty-state note replaces the list. Recent addresses are blurred until their row is hovered; **Blur recent addresses** in Settings turns this off. In top bar tabs mode, **Saved connections** sits above the recent list.

**Session.** The session header shows the session tile, name, address, live status (`Connected · 0:04`, `Connecting…`, `Password required`, `Failed`), a pop-out button and **Disconnect** / **Close**. A connected session shows the remote framebuffer aspect-fitted in a rounded frame, with an optional footer showing input hints, framebuffer dimensions and the server name. With **Hide local cursor** enabled, the local pointer is hidden while it is over the remote screen — in the main panel and in pop-out windows — so only the server-drawn remote cursor shows; it returns over the session header, sidebar and other controls.

**Connecting, password and error states.** These are centred cards in the main panel: a spinner with title, address, stage, elapsed time and **Cancel**; a password form with an inline error, remember switch, and **Cancel** / **Connect**; and a failure card with title, message, hint, address and **Close** / **Try again**.

**Pop-out window.** A connected session can open in its own resizable window, keyed to the session and scaled to fit the remote screen. It starts at the framebuffer's native size when that fits comfortably, otherwise scaled down. A floating pill holds **Full screen** and **Dock back**; `F11` toggles full screen and `⌘W` / `Ctrl+W` closes the window. The main panel shows a placeholder with **Show window** and **Bring back** while the session is popped out. Pop-out windows keep the app running when the main window closes; closing the last window quits.

**Settings.** The Settings screen has a rail with **Back to app**, a search field and grouped navigation for **General**, **Appearance**, **Layout**, **Shortcuts** and **About**. Typing in search replaces the navigation with matching setting rows and opens the chosen page. Pages use a title, a one-line description, a card of hairline-separated rows with the control on the right, and a footer with the Tayvarn lockup and "Made by Tayvarn".

- **General** — default states for Remember password and Save connection, automatic reconnect, **Hide local cursor**, **Blur recent addresses**, and **Clear history**.
- **Appearance** — **Color scheme** (Dark / Light), a read-only Font (`Outfit`) row, **Font smoothing** (thinner grayscale text than the macOS default, on by default), **Zoom** (90–125%) and **Reduce motion** (System / On / Off).
- **Layout** — **Navigation** (Sidebar / Top bar), shown as two preview cards of the window with the sessions down the side or across the top, then **Sidebar side** (Left / Right), **Sidebar on launch**, **Compact rows**, and **Session footer**. Compact rows uses denser sidebar and recent rows with smaller tiles and tighter group spacing; while it is enabled, **Show avatars in compact rows** and **Show recent details in compact rows** can hide avatars or addresses and times for a text-only list.
- **Shortcuts** — the window-level keyboard shortcuts: new connection, open settings, zoom in/out/reset, close session and back to app.
- **About** — version, **Check for updates** with the GitHub release status and **Download update** when a newer release exists, plus Fonts, License and Source rows.

**Dialogs and toasts.** Rename uses a small modal dialog with a text field and **Cancel** / **Rename**. Edit uses a modal with a live tile preview, an icon field, a colour picker with suggested swatches, and **Reset** / **Cancel** / **Save**. Toasts, such as the notice when the system password store is unavailable, appear with a title, description, icon and close button.

Settings are saved with connections and history in `framyne.json`; older files without newer settings keys load with defaults. See [BRANDING.md](BRANDING.md) for colour, typography and voice guidelines.

## Screenshots

Screenshots are rendered headlessly from the app's own Rune scenes at 1180 × 760 logical points on a 2× display. Regenerate them with `scripts/render_design.sh`.

| Screen | File |
| --- | --- |
| Home with saved connections and history | [design/01-home.png](design/01-home.png) |
| Home, first run | [design/02-home-empty.png](design/02-home-empty.png) |
| Connecting | [design/03-connecting.png](design/03-connecting.png) |
| Password prompt after a failed attempt | [design/04-password.png](design/04-password.png) |
| Connection failed | [design/05-failed.png](design/05-failed.png) |
| Connected session | [design/06-connected.png](design/06-connected.png) |
| Multiple sessions | [design/07-multi-session.png](design/07-multi-session.png) |
| Settings — General | [design/08-settings-general.png](design/08-settings-general.png) |
| Settings — Appearance | [design/09-settings-appearance.png](design/09-settings-appearance.png) |
| Settings — Layout | [design/10-settings-layout.png](design/10-settings-layout.png) |
| Settings — Shortcuts | [design/11-settings-shortcuts.png](design/11-settings-shortcuts.png) |
| Settings — About | [design/12-settings-about.png](design/12-settings-about.png) |
| Popped-out session placeholder | [design/13-session-popped.png](design/13-session-popped.png) |
| Home in light mode | [design/15-home-light.png](design/15-home-light.png) |
| Connected session in light mode | [design/16-connected-light.png](design/16-connected-light.png) |
| Settings — Appearance in light mode | [design/17-settings-light.png](design/17-settings-light.png) |
| Top bar tabs with multiple sessions | [design/18-top-tabs.png](design/18-top-tabs.png) |
| Top bar tabs with no open sessions | [design/19-top-tabs-empty.png](design/19-top-tabs-empty.png) |

![Home](design/01-home.png)

## Platform notes

- The shell clears only the corner overlaid window controls cover on macOS traffic lights and similar caption buttons. On a leading sidebar the header shares the titlebar row with the controls: the compact Framyne lockup sits just to their right and the sidebar toggle at the far right, so the header no longer stacks beneath them. When controls cover the trailing side or the main panel's own side, that pane moves below them — the sidebar header drops from its normal top inset to just clear the controls, and the panel's whole inset card shifts from its 8 pt top frame to 26 pt. In top bar tabs mode the bar's brand and controls move along past the leading or trailing controls instead. A revealed full-screen menu bar still reserves its height across the top.
- On macOS, pop-outs use a standard titled window so the traffic lights sit in the title bar rather than over the remote screen. Other platforms keep their native window frames.
- Rune's accessibility roles and labels are set on controls, though screen-reader coverage is not yet part of the test suite.

## Scope

Framyne deliberately supports a focused subset of VNC:

- RFB 3.3, 3.7 and 3.8; None and VNC Authentication security; Raw, CopyRect and DesktopSize encodings.
- Dark and light themes only.
- One main window with sessions in the sidebar or top bar tabs and optional pop-out windows; no draggable tabs.
- No clipboard UI, file transfer, audio, SSH tunnelling, VeNCrypt/Tight/RA2 security or colour-map pixel formats.
