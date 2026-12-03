# Kabegami

A desktop wallpaper manager. It curates wallpapers from Wallhaven (anime, video games and more),
applies a different one to each screen, lets you like, ban or skip the current one from the
keyboard, and never shows fanservice.

**Work in progress.** [docs/SPEC.md](docs/SPEC.md) describes what v1 will do, and
[docs/ROADMAP.md](docs/ROADMAP.md) how it gets built, step by step.

## Status

Step 1 of 6 (foundations) is done:
- the Rust workspace is in place;
- the engine has its types and stubs;
- the Python tests are ported to Rust. They fail on purpose until step 2 implements the engine.

Next: step 2, the Rust engine.

Until Kabegami replaces it, the original Python fetcher in [legacy/](legacy/) keeps filling the
wallpaper folder.

## Develop

You need Rust (rustup, stable MSVC toolchain), Node.js, and WebView2 (built into Windows 11).

```powershell
npm install
npm run tauri dev               # run the app
cargo test -p kabegami-core     # engine tests
npm run check                   # type-check the UI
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
