# github-desktop-rs

A native Rust Git client for macOS that follows GitHub Desktop's layout and keyboard shortcuts without Electron or Chromium. It renders in a single Metal-backed process (`eframe` / `egui` over `wgpu`) and delegates repository operations directly to the system `git` binary.

![Changes view](assets/screenshot-main.jpg)

![History and diff view](assets/screenshot-history.jpg)

## Footprint vs Electron

Measured locally on macOS against GitHub Desktop 3.6.11:

| Metric | GitHub Desktop 3.6.11 (Electron) | github-desktop-rs (Rust + Metal) |
| :--- | :--- | :--- |
| Active processes | 4 (Chromium main and helpers) | 1 |
| Idle memory | 224 MB (`footprint`) | ~21 MB RSS (~39 MB heap) |
| App bundle size | 1.1 GB | 5.0 MB |

Memory rises briefly during initial startup and GitHub metadata fetches, then settles back to idle levels.

## Features

### Local Git workflow

- Repository switcher with custom aliases, clone (URL or GitHub account list), create, and add local repository
- Branch switcher (local and remote), create, rename, delete, merge, rebase, and branch switch guard (stash or bring changes)
- Partial line and hunk staging (`git apply --cached --unidiff-zero -`)
- Unified and split diff viewer with syntax highlighting (Rust, JS/TS, Python, C/C++/Go/C#/Java, JSON, YAML/TOML, Shell, CSS, SQL), ignore-whitespace toggle (`-w`), and configurable context lines (`3`, `10`, `25`)
- Image diff viewer (PNG, JPEG, GIF, WebP) with 2-up and swipe comparison modes
- Commit form with amend, summary suggestion, co-author picker, undo last commit, and `#` issue / `@` author / `:` shortcode autocomplete
- History context menu: revert, cherry-pick, create branch from commit, create or delete tag, soft/mixed reset, and squash with parent
- Merge and rebase conflict resolver (`Ours`, `Theirs`, mark resolved, continue, abort)
- Push rejection detection with `--force-with-lease` option, Changes file filter (`Cmd+L`), stash list, and Git worktrees

### GitHub integration

- Sign in with one click using an existing `gh` CLI session or a Personal Access Token (GitHub.com and GitHub Enterprise Server)
- Pull Requests tab in the branch dropdown with direct local checkout (`pull/<N>/head`)
- CI check runs status pill, branch rulesets lookup, and local repository publish (`POST /user/repos`)

### macOS integration and safety

- Native macOS menu bar (`muda`) and GitHub Desktop shortcuts (`Cmd+1` Changes, `Cmd+2` History, `Cmd+B` Branch, `Cmd+T` Repository, `Cmd+L` Filter, `Cmd+Shift+F` Fetch, `Cmd+P` Push, `Cmd+Shift+P` Pull, `Cmd+,` Preferences)
- Native FSEvents file watcher (`notify`, 450 ms debounce) and desktop notifications (`osascript`)
- Pre-commit secret scanner that pauses commits matching common token and private key patterns
- Repository settings dialog for `origin`/`upstream` remotes, local `user.name`/`user.email`, `.gitignore`, and Git LFS tracking
- Optional `github` CLI launcher installer (`~/.local/bin/github`) inside Preferences

## Requirements

- macOS with Metal support
- Rust toolchain (Edition 2024, `rustc` 1.85+)
- System `git` and `/usr/bin/curl`
- Optional: `gh` CLI for 1-click GitHub sign-in, `git-lfs` for LFS tracking

## Build and Run

```bash
git clone https://github.com/Jov1114/github-desktop-rs.git
cd github-desktop-rs
cargo build --release
./target/release/github-desktop-rs
```

To open a specific repository from the terminal:

```bash
./target/release/github-desktop-rs /path/to/repo
```

### Build a macOS `.app` Bundle

```bash
cargo build --release
APP="dist/GitHub Desktop-rs.app"
mkdir -p "$APP/Contents/MacOS"
cp target/release/github-desktop-rs "$APP/Contents/MacOS/github-desktop-rs"
cat > "$APP/Contents/Info.plist" << 'EOF'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleExecutable</key><string>github-desktop-rs</string>
  <key>CFBundleIdentifier</key><string>com.local.github-desktop-rs</string>
  <key>CFBundleName</key><string>GitHub Desktop Rust</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>0.2.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
EOF
codesign --force --deep --sign - "$APP"
open "$APP"
```

## Security and Local Data

- User preferences and repository lists stay on disk at `~/Library/Application Support/github-desktop-rs/config.json`. No tokens or passwords are written to config files.
- GitHub tokens are stored in macOS Keychain via `/usr/bin/security` and passed to `/usr/bin/curl` over stdin (`-K -`), keeping credentials out of process argument lists (`ps`).
- The app collects no telemetry.

## Tests

```bash
cargo test
```

## Design Notes

Color tokens, contrast ratios, and layout metrics live in [DESIGN.md](DESIGN.md).

## Disclaimer

`github-desktop-rs` is an independent open-source project and is not affiliated with or endorsed by GitHub, Inc.
