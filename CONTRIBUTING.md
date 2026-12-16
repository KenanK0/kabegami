# Contributing

Bug reports and ideas are welcome in the [issues](https://github.com/KenanK0/kabegami/issues). For
a bug, say which version of Windows or macOS you have, and attach the last file of
`%APPDATA%\Kabegami\logs` (`~/Library/Application Support/Kabegami/logs` on a Mac). Read it first: it names your wallpapers and their folders.

Before a big change, open an issue: [docs/SPEC.md](docs/SPEC.md) lists what Kabegami will never do
(NSFW, animated wallpapers, widgets, telemetry).

## Develop

You need Rust (rustup), Node.js, and on Windows WebView2 (built into Windows 11) and the MSVC
toolchain, on a Mac Xcode's command line tools. The commands below are for Windows.

```powershell
npm install
npm run tauri dev               # run the app
cargo test --workspace          # engine and app tests
npm run check                   # type-check the UI
npm test                        # UI tests: contrast, translations

# the interface in a browser, on a fake engine (no Tauri), for screenshots
python scripts/mock_pictures.py # optional: a few of your own pictures for the mocks
npm run dev                     # then http://localhost:1420/?mock (also ?mock=first, ?mock=empty)

# the everyday app: build it, then run it once; it then starts with Windows, in the tray
npm run build; cargo build --release -p kabegami --features custom-protocol
.\target\release\kabegami.exe --hidden

# the platform layer alone: screens, slideshow state, battery saver, metered connection
cargo run -p kabegami-desktop --example screens

# one real download run into a scratch folder (never the real wallpaper folder)
cargo run -p kabegami-core --example fetch -- C:\Temp\kabegami-try "One Piece"

# tag search and previews against the real Wallhaven, nothing downloaded
cargo run -p kabegami-core --example preview -- find Frieren
cargo run -p kabegami-core --example preview -- pack nature
```

Without a Mac, the Mac's platform layer can still be type-checked; the CI does the rest:

```powershell
rustup target add aarch64-apple-darwin
cargo clippy -p kabegami-desktop --target aarch64-apple-darwin -- -D warnings
```

## Layout

| Path | What it is |
|---|---|
| `crates/kabegami-core/` | The engine: sources, content filters, library (SQLite), downloads, rotation. No UI, no OS calls. |
| `crates/kabegami-desktop/` | The platform layer: list screens, apply a wallpaper per screen, stop the Windows slideshow, watch unlock, screen and sleep events. |
| `src-tauri/` | The desktop app: tray, windows, shortcut, scheduler. |
| `ui/` | The interface (Svelte 5 + TypeScript). |
| `scripts/` | Development and release helpers. |
| `docs/SPEC.md` | What Kabegami does and why. |
| `docs/ROADMAP.md` | The build steps to v1, what is done, and how each step is checked. |
| `docs/RELEASING.md` | How a version is released. |
| `docs/DESIGN.md` | The interface's design: tokens, type, wireframes, motion. |

## Before a pull request

```powershell
npm run check; npm test; npm run build
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

By contributing, you agree that your work is under the [GPL-3.0-or-later](LICENSE).
