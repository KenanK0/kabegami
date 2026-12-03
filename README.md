# Kabegami

A desktop wallpaper manager. It curates wallpapers from Wallhaven (anime, video games and more),
applies a different one to each screen, lets you like, ban or skip the current one from the
keyboard, and never shows fanservice.

**Work in progress.** [docs/SPEC.md](docs/SPEC.md) describes what v1 will do, and
[docs/ROADMAP.md](docs/ROADMAP.md) how it gets built, step by step.

## Status

Steps 1 to 5 of 6 are done:
- the engine works and behaves like the Python fetcher:
  - Wallhaven client, filters, SQLite library, downloads, collection recheck, rotation, and the
    import of the Python data;
  - 96 tests;
  - real runs give the same files and refusals as the Python;
- Kabegami now runs the wallpaper instead of the Windows slideshow:
  - it lives in the tray and starts with Windows;
  - it changes the wallpaper every minute (the default) and on unlock, with a transition of its
    own: the new picture comes up like a photograph being developed, darkest tones first;
  - it downloads on its own: daily for the first week, then every 3 days, and never on battery
    saver or a metered connection;
- `Win+Ctrl+W` opens a palette over the desktop, dyed in the wallpaper's colours: `→`/`←` next
  and previous, `F` favourite, `B` ban (with a reason, and 10 s to undo with `Ctrl+Z`), `I` the
  wallpaper's details and tags, `Esc` to close. After 3 bans share a tag, it suggests blocking it.

- the window (from the tray) takes the colours of the wallpaper on show:
  - **Now**: the screens drawn to scale, each with its wallpaper;
  - **Collection**: each work's wallpapers, Favourites, History and Banned;
  - **adding a work**: type its name, pick its Wallhaven tags, and see what the next download
    would bring and what it would refuse, and why;
  - **Settings**: every change applies at once;
  - **the first run**: starter packs (anime, video games, nature, space, cities, minimal), then
    the folder;
  - in French and English.

The tray menu has the main actions too.

The Python fetcher in [legacy/](legacy/) is replaced: Kabegami imported its data and renamed its
`state.json`. Don't run it any more.

Data and logs live in `%APPDATA%\Kabegami`. The wallpapers stay where they are.

## Develop

You need Rust (rustup, stable MSVC toolchain), Node.js, and WebView2 (built into Windows 11).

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

## Layout

| Path | What it is |
|---|---|
| `crates/kabegami-core/` | The engine: sources, content filters, library (SQLite), downloads, rotation. No UI, no OS calls. |
| `crates/kabegami-desktop/` | The platform layer: list screens, apply a wallpaper per screen, stop the Windows slideshow, watch unlock, screen and sleep events. |
| `src-tauri/` | The desktop app: tray, windows, shortcut, scheduler. |
| `ui/` | The interface (Svelte 5 + TypeScript). |
| `scripts/` | Development helpers (pictures for the browser mocks). |
| `legacy/` | The original Python fetcher, replaced by Kabegami since step 3. |
| `docs/SPEC.md` | What Kabegami does and why. |
| `docs/ROADMAP.md` | The build steps to v1, what is done, and how each step is checked. |
| `docs/DESIGN.md` | The interface's design: tokens, type, wireframes, motion. |

## License

GPL-3.0-or-later. See [LICENSE](LICENSE).
