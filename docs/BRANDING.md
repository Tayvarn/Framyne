# Framyne brand guide

**Tagline:** Remote screens, beautifully framed.

Framyne is a Tayvarn product. The sidebar footer reads "Made by Tayvarn" beside the version, and every Settings page ends with the official Tayvarn lockup — white on dark, black on light — beside "Made by Tayvarn"; clicking it opens [tayvarn.net](https://tayvarn.net).

Always write the product name as **Framyne** — capital F, lowercase `ramyne` — in prose, headings, UI copy, documentation and links (`github.com/Tayvarn/Framyne`). Lowercase `framyne` is reserved for the executable, crate name, config file and paths, identifiers and bundle names where the platform requires it.

Framyne's identity is quiet and engineered: Framyne blue, deep blue, Night, Slate and white; hairline borders; Outfit typography; and an open window frame with a cursor arrow. The app keeps its quiet dark grey and light interface themes and uses Framyne blue only as a small accent — the mark on light grounds, primary buttons, links and focus rings. Brand assets such as the mark, app icons and wordmark keep their own brand colours regardless of the interface theme. See [DESIGN.md](DESIGN.md) for the interface reference.

## Logo

The Framyne mark is an open rounded window frame with a cursor arrow entering it: a screen and a pointer together, drawn on a 48-unit grid. On the 48-unit grid the window outline is `M22 41H14a8 8 0 0 1-8-8V14a8 8 0 0 1 8-8h20a8 8 0 0 1 8 8v8`, stroked at width 5 with round caps and joins. The cursor is `M25 25l18 7-8 3-3 8z`, filled and stroked at width 3 with round joins. The mark is white on dark and blue grounds and Framyne blue on light grounds.

| Asset | File |
| --- | --- |
| Logo mark (Framyne blue, transparent ground) | [branding/mark.svg](../branding/mark.svg) |
| Square app icon artwork (Framyne blue ground, white mark) | [assets/icons/app-icon.svg](../assets/icons/app-icon.svg) |
| Rounded icon (23% corner radius) for previews and Linux | [branding/icon-rounded.svg](../branding/icon-rounded.svg) |
| Raster icons, 16–1024 px | `branding/icons/framyne-{16,24,32,48,64,128,256,512,1024}.png` |
| Wordmark for dark or blue grounds (all white) | [branding/wordmark-light.svg](../branding/wordmark-light.svg) |
| Wordmark for light grounds (blue mark, Night text) | [branding/wordmark-dark.svg](../branding/wordmark-dark.svg) |
| Windows icon | [assets/icons/framyne.ico](../assets/icons/framyne.ico) |
| macOS icon | [assets/icons/framyne.icns](../assets/icons/framyne.icns) |
| Tayvarn lockup, from tayvarn.net/brand | [branding/tayvarn-wordmark.svg](../branding/tayvarn-wordmark.svg) |

<p>
  <img src="../branding/icon-512.png" width="96" alt="Framyne icon">
  &nbsp;&nbsp;
  <img src="../branding/wordmark-light.svg" width="320" alt="Framyne wordmark" style="background:#0369C9">
</p>

The shipping app icon is a Framyne blue rounded square (23% corner radius) carrying the mark in white; the smaller sizes step to 32, 48, 64 and 128 px with proportionally scaled marks. The spec also defines Night (`#071521`) and white (`#FFFFFF`) icon grounds.

Regenerate the raster icons and platform containers with `./scripts/build_icons.sh` (requires `rsvg-convert` and ImageMagick). `scripts/make_wordmark_svg.py` rebuilds the wordmark and app-icon SVGs from `assets/fonts/Outfit.ttf`; `scripts/make_dmg_background.py` builds the macOS DMG artwork.

## Colour

| Role | Value | Use |
| --- | --- | --- |
| Framyne blue | `#0369C9` | Mark, buttons, links |
| Deep blue | `#024A91` | Hover and pressed |
| Night | `#071521` | Text, dark ground |
| Slate | `#52606D` | Secondary text |
| White | `#FFFFFF` | Main ground |
| Hairline | `#E4E4E7` | Borders and dividers |

The application interface keeps its quiet **dark grey** and **light** token sets: dark uses the deep `#080808` ground and `#161616` panel with neutral layers, and light uses white grounds and hairline borders. Framyne blue is a small accent only — the mark on light grounds, primary buttons, links and focus rings, with deep blue for hover and pressed. Night, Slate and the blue grounds stay on brand assets (mark, icons, wordmark and DMG background), not the app surfaces. Dark is the default; **Settings → Appearance → Color scheme** switches between Dark and Light, and the native window chrome follows the chosen scheme.

## Typography

- **Interface:** Outfit, the variable family (weight 100–900), for headings, labels, body text, fields, buttons and technical values.
- **Wordmark:** title-case `Framyne`, set in Outfit Medium (500) with −0.025em tracking and converted to outlines in `branding/wordmark-*.svg`. Do not retype it in another face.

Outfit is bundled in `assets/fonts/Outfit.ttf` and registered by the app, so no system installation or download is needed. It is licensed under the SIL Open Font License 1.1 (`assets/fonts/Outfit-OFL.txt`). Inter is bundled in `assets/fonts/InterVariable.ttf` as the symbol fallback (for example `⌘`); its license text is in `licenses/Inter-OFL.txt`, and [THIRD_PARTY_NOTICES.md](../THIRD_PARTY_NOTICES.md) lists all bundled third-party components.

| Role | Face | Size |
| --- | --- | --- |
| Display | Outfit 500, tracking −0.025em | 64 px |
| Heading | Outfit 500, tracking −0.015em | 32 px |
| Body | Outfit 400 | 18 px |
| Small | Outfit 400 | 14 px |

## Voice

Calm, specific and sentence case. Name actions with a verb and their object: "Connect", "Try again", "Close session", "Clear". Say what happened and what to do next: "The server refused the connection on port 5950.", "Authentication failed. Check the password and try again."

Avoid exclamation marks, hype and vague labels. Use "Close session" for a session and "Close" on a dialog. Match the interface labels exactly: "Color scheme", "Save connection", "Remember password".
