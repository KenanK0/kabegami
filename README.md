# Kabegami

A desktop wallpaper manager. It curates wallpapers from Wallhaven (anime, video games and more),
applies a different one to each screen, lets you like, ban or skip the current one from the
keyboard, and never shows fanservice.

**Work in progress.** [docs/SPEC.md](docs/SPEC.md) describes what v1 will do, and
[docs/ROADMAP.md](docs/ROADMAP.md) how it gets built, step by step.

## Status

Steps 1 and 2 of 6 are done:
- the Rust workspace is in place;
- the engine works and behaves like the Python fetcher:
  - Wallhaven client, filters, SQLite library, downloads, collection recheck, rotation, and the
    import of the Python data;
  - 84 tests;
  - real runs give the same files and refusals as the Python.

Next: step 3, where Kabegami takes over the wallpaper from the Windows slideshow.

Until Kabegami replaces it, the original Python fetcher in [legacy/](legacy/) keeps filling the
wallpaper folder.

## Develop

You need Rust (rustup, stable MSVC toolchain), Node.js, and WebView2 (built into Windows 11).

```powershell
npm install
npm run tauri dev               # run the app
cargo test -p kabegami-core     # engine tests
npm run check                   # type-check the UI

# one real download run into a scratch folder (never the real wallpaper folder)
cargo run -p kabegami-core --example fetch -- C:\Temp\kabegami-try "One Piece"
```

## Layout

| Path | What it is |
|---|---|
| `crates/kabegami-core/` | The engine: sources, content filters, library (SQLite), downloads, rotation. No UI, no OS calls. |
| `crates/kabegami-desktop/` | The platform layer: list screens, apply a wallpaper per screen. |
| `src-tauri/` | The desktop app: tray, windows, shortcut, scheduler. |
| `ui/` | The interface (Svelte 5 + TypeScript). |
| `legacy/` | The original Python fetcher, kept working until Kabegami takes over. |
| `docs/SPEC.md` | What Kabegami does and why. |
| `docs/ROADMAP.md` | The build steps to v1, what is done, and how each step is checked. |

## License

GPL-3.0-or-later. See [LICENSE](LICENSE).
