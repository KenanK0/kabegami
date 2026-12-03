# Kabegami: roadmap to v1 (Windows)

How v1 gets built, step by step. [SPEC.md](SPEC.md) says *what* Kabegami does; this file says *in
what order* and *how we check each step*.

The order is chosen so the app is usable every day from step 3: first replace the Windows
slideshow, then add the palette and the polished interface.

| Step | What | Status |
|---|---|---|
| 1 | Foundations | ✅ Done |
| 2 | Rust engine, same behaviour as the Python | ⬜ Next |
| 3 | Windows integration: Kabegami replaces the slideshow | ⬜ |
| 4 | Control palette (`Win+Alt+W`) | ⬜ |
| 5 | Interface | ⬜ |
| 6 | Polish: installer, updater, CI | ⬜ |

Work happens on the `kabegami` branch, with one commit at the end of each step. Each step ends
with the checks listed under it.

---

## Step 1: foundations ✅

- The Python fetcher moved to `legacy/` and still works (`.venv\Scripts\python legacy\main.py`;
  65 pytest cases pass).
- Cargo workspace:
  - `kabegami-core`: the engine, with types and `todo!()` stubs;
  - `kabegami-desktop`: the per-platform layer, stubs only;
  - `src-tauri`: the app, which only opens its window for now.
- Svelte 5 + Vite UI in `ui/`, with a placeholder page.
- The pytest suite is ported to Rust (`crates/kabegami-core/tests/`, 44 tests). The tests fail on
  the stubs, on purpose: they are the specification of step 2.
- GPL-3.0 licence, SPEC, READMEs. The GitHub repo is renamed `kabegami` and stays private.

Changes from the original plan, made during this step:
- **The engine is synchronous**: `ureq` plus a `CancelFlag`, run on a worker thread, instead of
  `reqwest`/`tokio`. This keeps the Python's lazy, one-page-at-a-time searches simple to port.
- **The UI is plain Svelte + Vite** (one HTML page per window), not SvelteKit.
- **The bundle identifier is `io.github.kenank0.kabegami`.** Changing it later would break
  autostart entries and the data folder.

---

## Step 2: Rust engine, same behaviour as the Python

**Goal:** `cargo test -p kabegami-core` is fully green. The Python modules are ported one by one,
in this order (each one unblocks the tests of the next):

| Python (`legacy/wallfetch/`) | Rust (`crates/kabegami-core/src/`) | Notes |
|---|---|---|
| `filters.py` | `filters.rs` | See below |
| `wallhaven.py` | `wallhaven.rs` | See below |
| `library.py` | `library.rs` (SQLite) | See below |
| `fetch.py` | `fetch.rs` | See below |
| `clean.py` | `recheck.rs` | See below |
| `config.py` | `settings.rs` + `legacy_import.rs` | See below |
| (new) | `rotation.rs` | See below |

### Notes per module

- **`filters.rs`**
  - **Blocklist**: same matching rules, same refusal texts, same order of checks.
    - The order is: favourites, blocked tag, upscaled, screenshot, missing work tag.
    - The `regex` crate has no look-around, so use consumed boundaries:
      `(?:^|[^\w-])(?:term1|term2…)(?:[^\w-]|$)`. That is equivalent when we only test whether a
      match exists.
    - The joiner between words is `[-\s]` and the plural suffix is `(?:e?s)?`. Terms are sorted
      longest first.
  - **`check_image`**: decodes the image fully, which is stricter than Pillow's `verify()`.
    - It accepts any of the configured ratios, within 2 %.
- **`wallhaven.rs`**
  - Same call policy:
    - at most one call per 1.4 s;
    - 4 attempts;
    - a 429 pauses 60 s, without counting as backoff;
    - a 5xx or a timeout backs off 5, 15 then 45 s;
    - any other 4xx is an immediate error;
    - a 404 gives `None`.
  - `purity=100` is hard-coded. `ratios` is sent as a comma-separated list.
  - Downloads use the same retries, but they are not throttled and not counted in `api_calls`.
  - `HttpTransport` uses `ureq` with a 30 s timeout and the `USER_AGENT`.
- **`library.rs`**: SQLite through `rusqlite`.
  - Tables: `images`, `seen`, `cursors`, `rejections`, `tags`, `works`, `screens`, `history`,
    `bans`, `fetch_runs`.
  - **What it keeps from the Python**:
    - file names `[Work] id.ext`, a `.part` file then an atomic rename, and never overwriting;
    - untracked files are never deleted;
    - `open` reconciles: a missing file is forgotten but stays seen, and a correctly named file is
      adopted;
    - rotation goes oldest first, by `added_at` and then an explicit `seq` column (which replaces
      the Python dict's key order);
    - an unreadable database is moved aside to `library.db.corrupt-<time>` and rebuilt from the
      folder.
  - **What it improves**: `sanitize_for_windows` also handles reserved names (CON, NUL, COM1…),
    trailing dots and length.
- **`fetch.rs`**: same algorithm.
  - Works run in the user's order. Discovery runs last and gets the unused slots, capped at its
    own `cap`.
  - Two attempts per work, with `reset_cycle` between them.
  - **Lazy, pull-based streams**. Model them as state machines that take
    `&mut dyn WallhavenApi` on each pull, so the client is never borrowed twice:
    - the work's tags take turns, one item at a time;
    - first the monthly toplist (3 pages, no cursor), then the favourites, starting from the saved
      cursor;
    - the cursor is saved before each page is fetched;
    - the stream ends at the first item below `min_favorites`.
  - Each candidate is checked in this order:
    1. already owned or seen;
    2. cached refusal, checked again against this work;
    3. `/w/{id}`;
    4. download;
    5. `check_image`;
    6. md5 duplicate;
    7. store.
  - An error stays confined to its work.
  - `CancelFlag` is checked before each API call or download and right after each download.
- **`recheck.rs`**: the rule-checking core of `clean.py`. It finds:
  - works no longer in the list;
  - duplicate images (the oldest survives);
  - blocked tags and missing work tags (with a `TagCache`);
  - bad images;
  - files over the cap (the oldest go first).

  `apply` deletes them and records why.
- **`settings.rs` / `legacy_import.rs`**
  - Validation errors are shown in the UI.
  - `config.yaml` is imported once, with `serde_yaml_ng`; `aliases` are dropped.
  - `state.json` v2 is imported into SQLite, keeping `seen`, `cursor` and `rejected`.
- **`rotation.rs`**:
  - a shuffle with no repeats, never the same work twice in a row, favourites ×2;
  - coordinated, independent and panorama modes, one image per screen fitted to its ratio.

### Behaviour fixed on purpose (not copied from the Python)

1. `reset_cycle` reports a change only when something seen before can come back. Python also
   reported one whenever a cursor existed, which caused a useless second pass.
2. A failed download is no longer retried forever: give up after 3 runs.
3. Refusals no longer repeat their tag lists. Tag names live once in a shared `tags` table, and
   `seen`, `cursor` and refusals of works removed from the list are purged.
4. Files of a work removed from the list: the UI asks whether to keep or delete them. Python
   never rotated them again.
5. There is one file-name parser instead of two regexes.
6. One SQLite transaction per image, instead of rewriting and fsyncing all the state after every
   image.

### Tests to add (behaviour the Python tests never covered)

- Settings validation, `sanitize_for_windows`.
- Interleaving of a work's several tags.
- Categories `110` and `010`, and the 3 toplist pages.
- A 429 on the last attempt, the immediate error on another 4xx, the throttle delay, and the
  `api_calls` count.
- A cached refusal checked again for another work, and permanent refusals.
- The `jpg` extension fallback, `.part` cleanup, and the discovery cap.
- Rotation, and the legacy import.

### Checks

- `cargo test -p kabegami-core` is fully green.
- **Compatibility**: importing a copy of the real `state.json` and `config.yaml` gives the same
  file count per work, the same `seen` and cursors, and no download at all.
- **A real run**: `cargo run -p kabegami-core --example fetch -- <temp folder>` on two works gives
  the same refusals as the Python log.

---

## Step 3: Windows integration (Kabegami replaces the slideshow)

- **`kabegami-desktop/src/windows.rs`**, with the `windows` crate:
  - `IDesktopWallpaper` (COM): `GetMonitorDevicePathAt` gives each screen's stable id;
  - `GetMonitorRECT` in physical pixels;
  - `SetWallpaper(monitor, path)` and `SetPosition(DWPOS_FILL)`;
  - check that the Windows slideshow stops (the `BackgroundType` registry value goes from 2 to
    0). If not, turn it off explicitly.
- **A hidden message window** on its own thread:
  - `WTSRegisterSessionNotification` triggers a change on unlock;
  - `WM_DISPLAYCHANGE` notices a screen being plugged in or out;
  - `WM_POWERBROADCAST` triggers a catch-up after sleep.
- **Saving mode**:
  - battery saver: `GetSystemPowerStatus().SystemStatusFlag`;
  - metered connection: WinRT `GetConnectionCost()`.
- **Scheduler**:
  - rotation every N minutes (30 by default) and on unlock;
  - downloads daily for the first 7 days, then every 3 days, based on `last_fetch_at`;
  - a catch-up at startup;
  - downloads are postponed in saving mode.
- **Screens** are remembered by id, and their ratios are added to the searches.
- **Tray menu**: Next, Previous, Favourite, Ban, Info, Pause, Download now, Open, Quit. Plus the
  `autostart` (`--hidden`) and `single-instance` plugins.
- **Legacy import on first launch**, with no download. From then on Kabegami is the only program
  that manages the folder; stop running `legacy/main.py`.

**Checks**, on the real PC:
- the slideshow is off;
- with rotation set to 1 minute, the wallpaper changes, and it also changes after `Win+L` and
  unlocking;
- the external monitor gets a wallpaper of its own ratio within seconds and is recognised when
  re-plugged;
- nothing is downloaded in battery saver (check the logs);
- after a reboot, the app is in the tray;
- the 680 existing files are imported without a single download.

---

## Step 4: control palette

- **A `palette` window**: transparent, undecorated, always on top, kept off the taskbar.
  - It is created hidden at startup so it shows instantly on the screen under the mouse.
- **The `Super+Alt+W` global shortcut**: if registering it fails, a notification lets the user
  pick another one. Per-action shortcuts are optional.
- **Keys**:
  - `→` / `←`: history;
  - `F`: favourite (outside the cap, ×2);
  - `B`: ban (one-click reason, a 10 s "Banned · Undo" toast, then delete and remember the id);
  - `I`: info card;
  - `Esc`: close.
- **Tag suggestion**: after 3 bans that share a tag not in the blocklist, Kabegami suggests
  blocking it. It never adds the tag itself.
- **Memory**: the main window is destroyed, not hidden, when closed. The target is under 80 MB
  at rest.

**Checks**:
- the palette opens instantly;
- every key works, and Undo restores a ban;
- a banned wallpaper never comes back;
- memory, read in Task Manager with the main window closed, stays under 80 MB.

---

## Step 5: interface

- **Start with the `frontend-design` skill**: tokens, type, ASCII wireframes and an anti-cliché
  review, then the code.
- **The UI also runs in a browser** with mocked IPC (`@tauri-apps/api/mocks`), so screens can be
  screenshotted and critiqued.
- **"Chameleon"**:
  - at download time, Rust extracts a 5-colour palette (k-means in Oklab), the brightness and a
    thumbnail;
  - the UI derives its CSS variables from the current wallpaper's palette, enforcing WCAG AA
    contrast through OKLCH lightness;
  - it moves smoothly to the new colours on each change.
- **Screens**:
  - **Home**: the current wallpaper(s), one per screen, with the museum-label info card;
  - **Collection**: by work, plus Favourites, History and Banned;
  - **Works**: add a work by name, with a preview of what would be accepted **and what would be
    refused, with the reason**;
  - **Settings**: everything that was in `config.yaml`, plus rotation, the multi-screen mode, the
    download mode, shortcuts, language and startup;
  - **First run**: starter packs and folder choice.
- **Tag search** (`tag_search.rs`):
  - scrape `https://wallhaven.cc/tag/search?q=` with `scraper`;
  - fall back to the API (`search?q=`, then `/w/{id}` on about 15 results, tags ranked by
    frequency);
  - stay under 45 calls a minute and cache the results.
- **Packs**: Anime and Video games come from the 33 works of `legacy/config.yaml`. Nature, Space,
  Cities and Minimal are built with the tag search, checking each preview.
- **i18n**: FR (source) and EN, typed keys, `Intl.PluralRules`, and a test that both files have
  the same keys.
- **Thumbnails** are served through Tauri's `asset` protocol, scoped to the app data folder and the
  library folders.

**Checks**:
- screenshots of every screen in the browser with mocked IPC;
- adding "Frieren" end to end;
- switching between FR and EN;
- contrast tests on extreme wallpapers (all white, all black, saturated).

---

## Step 6: polish

- NSIS installer (`npm run tauri build`) and summary notifications.
- The `updater` plugin, with a `tauri signer generate` key pair. The private key never goes in
  the repo. **Known limit**: the updater cannot read the Releases of a private repo, so it goes
  live when the repo is published.
- GitHub Actions: `cargo test`, `clippy`, UI tests and the Windows build on every push. The macOS
  compile check is manual only, because macOS minutes cost 10× more on a private repo.
- Rewrite README and GUIDE for Kabegami.

**Checks**: the installer installs, the app starts with Windows, and CI is green.

---

## After v1

See the "After v1" section of [SPEC.md](SPEC.md): the v1.1 "ambiance", the lock screen, macOS,
more sources.

## Development notes

- Rust lives in `%USERPROFILE%\.cargo\bin`. In Git Bash, run `export PATH="$HOME/.cargo/bin:$PATH"`
  if `cargo` is not found.
- The first `cargo build -p kabegami` takes about 15 minutes; after that it takes seconds.
  Dependencies are optimised even in debug builds (see the root `Cargo.toml`), so image and SQLite
  tests stay fast.
- `cargo test -p kabegami-core --no-fail-fast` runs every test file even when one fails.
