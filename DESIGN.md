# DESIGN.md: github-desktop-rs

Direction source: Primer design tokens and layout geometry modeled after GitHub Desktop (v3.6.11: `renderer.css`, `_variables.scss`, `themes/_dark.scss`).

## Design Read
- Product: Native desktop Git client (zero Chromium/WebView, 1 process).
- Audience: Developers migrating from Electron GitHub Desktop who want identical visual layout with minimal RAM.
- Visual language: GitHub Desktop Primer functional chrome (flat surfaces, 1px hairline borders, crisp monospace diffs, dark top toolbar in both Light and Dark modes).
- Dial: ENERGY 1 / RHYTHM 1 / MOTION 1
  - ENERGY 1: Calm, high-density developer chrome with zero decorative gradients, glows, or marketing fluff.
  - RHYTHM 1: Deliberately structured desktop workspace (fixed 50px toolbar, resizable 250px left sidebar, main diff/commit canvas).
  - MOTION 1: Hover/active states only; spinner appears strictly while a real Git operation runs.

## Palette (Extracted from `renderer.css`, WCAG AA Verified)

### Light Mode
- Toolbar background: `#24292e` | text `#ffffff` (14.67:1) | secondary `#d1d5da` (9.95:1)
- Canvas background: `#ffffff` | alt surface `#f6f8fa` | border `#e1e4e8`
- Primary text: `#24292e` (14.67:1) | secondary text `#586069` (6.32:1 on `#ffffff`, 5.99:1 on `#f6f8fa`)
- Primary accent: `#0366d6` (active tab bar, selected active row, Commit button `#ffffff` text = 5.42:1, focus ring)
- Diff additions: bg `#e6ffed`, gutter `#cdffd8`, inline `#acf2bd`, text `#24292e` (13.89:1)
- Diff deletions: bg `#ffeef0`, gutter `#ffdce0`, inline `#fdb8c0`, text `#24292e` (13.09:1)
- Diff hunk header: bg `#f1f8ff`, gutter `#dbedff`, text `#586069`
- File status markers (paired with letter/icon badges, never color-only):
  - Added `A` `#22863a`, Modified `M` `#aa8507`, Deleted `D` `#cb2431`, Renamed `R` `#0366d6`, Conflicted `!` `#c24e00`

### Dark Mode
- Toolbar background: `#1d2125` | text `#f6f8fa` (15.21:1) | secondary `#959da5` (5.90:1)
- Canvas background: `#24292e` | box `#1d2125` | alt `#2b3137` | border `#141414` / `#2f363d`
- Primary text: `#f6f8fa` (13.78:1) | secondary text `#959da5` (5.34:1)
- Primary accent: `#0366d6` (hover `#0372ef`, button text `#ffffff` = 5.42:1)
- Diff additions: bg `#113a1b`, gutter `#0b2611`, inline `#22863a`, text `#f6f8fa` (11.99:1)
- Diff deletions: bg `#450c0f`, gutter `#2f090a`, inline `#b31d28`, text `#f6f8fa` (15.03:1)
- Diff hunk header: bg `#1d2125`, gutter `#171a1d`, text `#959da5`
- File status markers: Added `A` `#28a745`, Modified `M` `#dbab09`, Deleted `D` `#d73a49`, Renamed `R` `#0366d6`, Conflicted `!` `#f66a0a`

## Typography & Geometry
- UI font: compact macOS system sans (`Arial.ttf` 755 KB -> fallback `Helvetica.ttc` -> `SFNS.ttf`), base `12px`, small `11px`, micro `9px`, headings `14px`-`20px`.
- Code/diff font: macOS system `SFNSMono.ttf` (213 KB, fallback `Menlo.ttc`), `11.5px` monospace with tabular line numbers.
- Toolbar height: `50px`; dropdown buttons `230px` wide (Repository, Branch, Fetch/Pull/Push).
- Sidebar default width: `250px` (min `220px`, resizable); Tab bar height: `29px`; Border radius: `6px` for buttons/inputs/modals, `0px` for tabs and split panes.
- Icons: Custom vector geometric Octicons painted via `egui::Painter`; zero emoji in UI chrome.
