# Kabegami: roadmap to v1 (Windows)

How v1 gets built, step by step. [SPEC.md](SPEC.md) says *what* Kabegami does; this file says *in
what order* and *how we check each step*.

The order is chosen so the app is usable every day from step 3: first replace the Windows
slideshow, then add the palette and the polished interface.

| Step | What | Status |
|---|---|---|
| 1 | Foundations | ✅ Done |
| 2 | Rust engine, same behaviour as the Python | ✅ Done |
| 3 | Windows integration: Kabegami replaces the slideshow | ✅ Done |
| 4 | Control palette (`Win+Ctrl+W`) | ✅ Done |
| 5 | Interface | ✅ Done |
| 6 | Ready for other people: reliability, local folders | ✅ Done |
| 7 | Polish: installer, updater, CI | ⬜ Next |

Work happens on the `kabegami` branch, with one commit at the end of each step. Each step ends
with the checks listed under it.

The notes below often mention the Python script that Kabegami replaced (`legacy/`), and the import
of its data. Both were removed before publication.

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

## Step 2: Rust engine, same behaviour as the Python ✅

**Result**:
- `cargo test -p kabegami-core` is green: 84 tests (the 44 ported ones plus 40 new ones). Clippy
  and rustfmt are clean.
- **Compatibility on the real data**: importing the real `config.yaml` and `state.json` (read
  only, into a temporary database) gives:
  - the same 680 files, work by work;
  - the same 680 seen ids and 44 cursors;
  - the same 83 refusals, with their tag names;
  - nothing forgotten, nothing adopted.

  Rerun it with
  `KABEGAMI_LEGACY_CONFIG=legacy/config.yaml cargo test -p kabegami-core --test legacy_import -- --ignored`.
- **Real runs against Wallhaven**: the Python and the Rust engines ran on the same config, each in
  its own temporary folder. They ended with the same files (ids, names, md5), the same refusals,
  the same seen ids and the same cursors.
  - One Piece + Frieren: 10 files, 0 refusals. Rust took 1.7 min against Python's 2.2.
  - Discovery, 10 per run: 10 files and 5 refusals (pantyhose, thighs ×2, sideboob, thigh strap).

**Changes from the plan, made during this step**:
- **Only the tables step 2 needs exist**: `images` (now with each picture's size), `seen`,
  `cursors`, `tags`, `rejections` and `download_failures`.
  - `works`, `screens`, `history`, `bans` and `fetch_runs` come with the step that uses them.
  - The schema is versioned with `PRAGMA user_version`, so each step adds a migration.
- **`sanitize_for_windows` does not need to handle reserved names or trailing dots.** The name
  always sits inside brackets (`[CON] abc.png` is a valid file name). It does turn brackets into
  parentheses, drop control characters and cut names at 80 characters.
- **Rotation puts the screen's shape first.**
  - A picture fitting the screen wins, even if it was already shown, over one Windows would crop.
  - In coordinated mode, the work is chosen by the screen with the most fitting pictures left.
  - In independent mode, the screens of one round always show different works.
- **Recheck refusals**:
  - tag failures are refused with their tags;
  - broken images and wallpapers gone from Wallhaven are refused for good;
  - files over the cap, duplicates and files of unlisted works are deleted without being refused,
    so they can come back.

  The tag cache expires after 7 days.
- **The legacy import only reads.**
  - `state.json` sits in `output_dir`, next to `all/`, not inside it.
  - The import refuses to run on a library that already has data.
  - It does not import `seen` and cursors of works no longer in `config.yaml`.
  - Moving `state.json` aside, so the Python script stops, is the app's job (step 3).
- **The fetcher reports progress** through `FetchEvent`s (work started, downloaded, refused, work
  finished). The UI will listen to them.
- `settings.json` (the app settings around `EngineConfig`) moves to step 3, which is the first
  step to need it.

**The plan as it was written before the step.** The Python modules are ported one by one, in this
order (each one unblocks the tests of the next):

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

## Step 3: Windows integration (Kabegami replaces the slideshow) ✅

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
  - rotation every N minutes (1 by default) and on unlock;
  - downloads daily for the first 7 days, then every 3 days, based on `last_fetch_at`;
  - a catch-up at startup;
  - downloads are postponed in saving mode.
- **Screens** are remembered by id, and their ratios are added to the searches.
- **Tray menu**: Next, Previous, Favourite, Ban, Info, Pause, Download now, Open, Quit. Plus the
  `autostart` (`--hidden`) and `single-instance` plugins.
- **Legacy import on first launch**, with no download (`legacy_import::import`). From then on
  Kabegami is the only program that manages the folder. Rename `state.json` to
  `state.json.imported`, so `legacy/main.py` cannot write to the folder any more.
- **`settings.json`** in `%APPDATA%\Kabegami`:
  - the `EngineConfig`, plus the rotation interval, the multi-screen mode and the download mode;
  - unknown fields are ignored, and missing ones take their default.
- **The rotation state** (`RotationState`, serializable) is saved after each change, so a pass
  carries over a restart.

**Checks**, on the real PC:
- the slideshow is off;
- with rotation set to 1 minute, the wallpaper changes, and it also changes after `Win+L` and
  unlocking;
- the external monitor gets a wallpaper of its own ratio within seconds and is recognised when
  re-plugged;
- nothing is downloaded in battery saver (check the logs);
- after a reboot, the app is in the tray;
- the 680 existing files are imported without a single download.

### Results (2026-12-03, on the real PC: a 1920×1080 laptop screen and a 1920×1080 Samsung)

- **Import, first launch**: 680 files of 34 works, 83 refusals, 680 seen ids, 44 cursors,
  nothing forgotten or adopted, no download. `state.json` is backed up and renamed.
- **The slideshow** is off (`BackgroundType` 0) and stays off.
- **Rotation**: a change every minute, on both screens, each with its own picture. Each change
  takes about 3.3 s from start to end: 0.8 s to prepare, 1.6 s of transition, then the change
  underneath.
- **Checked by hand**: the transition, a change after `Win+L` and unlocking, the Samsung
  unplugged and plugged back in, and the app back in the tray after a reboot.
- **Battery saver**: the check runs before each automatic download; the first one is due on
  2026-12-04.
- **Memory**: 33 MB at rest (release build, no window open).
- 95 tests: 90 for the engine, 5 for the transition.

### How it was built

- **No tokio**: the engine is synchronous, so the app runs one `kabegami-engine` thread that
  receives every event (timer, tray, system, end of a download) as a `Command` on one channel.
  Its state needs no lock. Downloads run on a `kabegami-fetch` thread with their own SQLite
  connection, and are cancelled through `CancelFlag`.
- **The slideshow**: `IDesktopWallpaper::SetWallpaper` leaves it running. Turning it off takes
  `SystemParametersInfoW(SPI_SETDESKWALLPAPER)` plus `BackgroundType = 0` in the registry, done
  once, before the first change.
- **System events**: the hidden window is a real top-level window, because message-only windows
  never receive broadcasts such as `WM_DISPLAYCHANGE`. Screen changes are acted on 3 s after the
  last message.
- **Library schema v2**:
  - `images.favourite`: favourites are outside the cap, in downloads and in the recheck;
  - `meta`: `installed_at`, `last_fetch_at`, `rotation_state`;
  - `screens`: every screen ever plugged in;
  - `history`: one round per change, the last 1 000 rounds, for Previous.
- **Ban** = delete the file + refuse the id for good (reason `banned`).
- **Searched ratios**: Wallhaven only accepts its own list (16x9, 21x9…). A screen's exact ratio
  is accepted by `check_image`, and searched as the nearest Wallhaven ratio, within 5 %.
- **Windows**: `tauri.conf.json` declares none. The main window is created when asked for and
  destroyed when closed; closing it keeps the app in the tray, and only Quit exits.
- **Start with Windows**: enabled again on every launch, so the entry always points at the exe
  that last ran (debug, release or installed).
- **First launch**: `--import-legacy <config.yaml>`, or, in a debug build, the repository's
  `legacy/config.yaml` if its `state.json` is still there. `state.json` is copied to
  `%APPDATA%\Kabegami\legacy-backup\`, then renamed `state.json.imported`. Its modification time
  becomes `last_fetch_at`, so the import never triggers a download.
- **Logs**: `%APPDATA%\Kabegami\logs\kabegami.<date>.log`, one file a day, 7 kept.
- **Transition "develop"** (asked for during the checks: Windows changes the wallpaper at once):
  - the pixel work is in `kabegami-desktop/src/transition.rs`, the same on every system and
    tested: each pixel of the new picture turns over at a time set by its blurred tone (dark
    first), with a soft front; 3 ms a 1920×1080 frame;
  - `windows_overlay.rs` draws it on the desktop, the way live-wallpaper apps do: a window behind
    the icons (a child of the `WorkerW` that Progman creates on message `0x052C`; on the 24H2
    "raised desktop", a layered child of Progman placed below `SHELLDLL_DefView`, as Lively does);
  - the window first shows the wallpaper already there (`GetWallpaper`, drawn as "fill"), the
    real wallpaper is changed underneath, then the frames play, timed by `DwmFlush`;
  - each screen is prepared on its own thread (decoding and scaling: ~0.8 s);
  - wherever it cannot be shown, the change is instant. 24H2 is not tried yet (this PC runs 23H2).
- **Locked session**: no change while locked; on unlock, the change waits 1 s for the lock screen
  to fade, so the transition is seen.
- **Plugging a screen** changes the wallpapers 3 s after the last message, unless the regular change
  already covered every screen.
- **Tray texts** follow the system language (FR/EN), in `src-tauri/src/i18n.rs`.
- `cargo run -p kabegami-desktop --example screens [set|transition|span|stop-slideshow|watch|frame-time]`
  tries the platform layer on its own.

Known limits, left for later steps:
- a screen change while paused still picks new wallpapers (a new screen needs one of its shape);
- a portrait screen is never filled, because `atleast` (1920×1080) rules out portrait pictures.

---

## Step 4: control palette ✅

- **A `palette` window**: transparent, undecorated, always on top, kept off the taskbar.
  - It is created hidden at startup so it shows instantly on the screen under the mouse.
- **The `Win+Ctrl+W` global shortcut** (`Super+Ctrl+W` in `settings.json`): if registering it
  fails, a notification says so. Per-action shortcuts are optional.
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

### Results (2026-12-03, on the real PC, release build)

- **Opens instantly**: fully drawn 150 ms after the shortcut, at the bottom of the screen under
  the mouse.
- **Checked by hand**: `→` and `←` through the history, `F`, `I`, `B` with a reason, then
  `Ctrl+Z` twice: both wallpapers came back.
- **A banned wallpaper never comes back**: tested (`tests/bans.rs`), even when another work's
  search would bring it back.
- **Memory**: 11.6 MB at rest with the palette ready, 15.9 MB after using it. Measured as Task
  Manager does: the private working set of `kabegami.exe` and its WebView2 processes. Before the
  palette rested when hidden: 91 MB.
- 101 tests: 96 for the engine, 5 for the transition.

### How it was built

- **The shortcut is `Win+Ctrl+W`, not `Win+Alt+W`**: the Xbox Game Bar holds `Win+Alt+W` on many
  PCs (broadcast), and it did on this one. `Win+Ctrl+W` has no Windows use.
- **The palette's page rests when hidden**: WebView2 is suspended (`TrySuspend`, with
  `IsVisible` false) and set to `MemoryUsageTargetLevel` low, and Windows trims it to almost
  nothing. It wakes in well under a frame. The page says when it has loaded (`palette_ready`)
  before it is first suspended. While hidden it gets no updates: the latest view comes with the
  opening.
- **The engine publishes what the palette shows** (`PaletteView`, in `src-tauri/src/palette.rs`)
  after every change; the palette never waits for the engine, which may be in a transition. A
  change under way shows as a thread along the card's top edge.
- **Several `→` presses during a transition** make one move: the engine adds up the queued
  steps and shows only the round reached.
- **A ban from the palette** is pending for 10 s: the picture is left out of the rotation and the
  history at once, and its screen gets another one (`Mode::Independent` on that screen alone).
  The Undo bar shows and goes at once, without waiting for the transition. Undo puts the picture
  back on its screen; otherwise the ban becomes final (file deleted, id refused). A ban from the
  tray is final at once.
- **Library schema v3**: `image_tags` (every downloaded wallpaper keeps its tags), `tagged`, and
  `swatch`. A ban keeps its tags in the refusal; a ban without known tags fetches them afterwards.
- **Tag suggestion**: `kabegami-core/src/suggest.rs`. A tag shared by 3 bans, not blocked yet,
  not one of a work's own tags, and not dismissed (meta `dismissed_tag_suggestions`). Blocking it
  adds its name to the blocklist in `settings.json`.
- **Thumbnails and colours** (`kabegami-core/src/thumbs.rs`): a 480 px JPEG in
  `%APPDATA%\Kabegami\thumbs`, and two colours of the picture (dominant, and the most vivid
  one, in OKLab), kept in the library. The card is dyed with them (`oklch(from …)`), light or
  dark after the picture.
- **The card** is a museum label: the work's name in Newsreader italic (bundled, via
  `@fontsource-variable`), Segoe UI for the rest, the keys along the bottom as buttons. With
  several screens, a small map shows which one it acts on (`Tab` changes it).
- **The pages follow the app's language** (`palette.html?lang=…`), not WebView2's.
- **Release builds**: a plain `cargo build --release` served the pages from the dev server; it
  needs `--features custom-protocol` (which `tauri build` adds). The `release` profile now uses
  thin LTO (7 min instead of 18); the slowest, smallest build is the `dist` profile, for the
  installer.

Known limits, left for later steps:
- the shortcut can only be changed in `settings.json` (done at step 5: Settings changes it);
- a change from the palette takes about 4 s with the transition; keys pressed meanwhile wait.

---

## Step 5: interface ✅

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

### Results (2026-12-03)

- **Every screen screenshotted in the browser** with mocked IPC (headless Edge): Now, Collection
  (a work, Favourites, History, Banned, the empty library), adding a work with its preview,
  Settings and the first run, in French and English.
- **Extreme wallpapers**: all white and all yellow in light mode, all black and all red in dark
  mode. The text keeps AA contrast on every one; 27 tests check it on extreme colours, in both
  modes.
- **Checked in the real app** (release build), driven through WebView2's DevTools port, so
  nothing was clicked on the user's desktop:
  - pictures come through the `kabegami://` protocol, and the CSP lets them and Wallhaven's
    thumbnails in;
  - the collection shows the real library: 34 works, the history, the bans;
  - **adding "Frieren"**:
    - the tag search answers in 0.2 s from its cache;
    - ticking the Frieren tag streams the preview: 18 wallpapers in 2.4 s ("0 new, 14 already
      here, 4 refused": upscaled, screenshot);
    - saving is refused, as it should be, because Frieren is already followed; the settings
      stay untouched;
  - **adding a work Kabegami has never seen** (Sakamoto Days): 5 wallpapers in 9 s. Wallhaven
    has only 26 for it, and only 5 at 16:9 and 1920×1080 or more;
  - **FR ↔ EN** from Settings: the window changes at once, the tray menu is relabelled, and the
    palette loads again in the new language, then rests again 60 ms later.
- **Found in the real app, and fixed**: after a language change the palette was gone, so the
  shortcut did nothing. Destroying a window is deferred, so making it again failed on its label.
  The palette now loads its page again instead.
- 161 tests: 129 in Rust (engine and app), 32 for the interface (contrast, translations).

### How it was built

- **Works are part of the Collection**, not a separate screen: "+ Add a work" at the end of the
  list, and Edit and Remove on a work's own shelf. Removing a work asks whether its wallpapers go
  too. Favourites are always kept.
- **Chameleon uses the two colours of step 4** (dominant and most vivid, in OKLab) and not a
  5-colour palette: two were enough to derive ground, raised, line, ink, soft ink, accent and
  on-accent (`ui/src/lib/chameleon.ts`). Each text colour's OKLCH lightness is pushed until it
  reaches 4.5:1. The colours are registered with `@property` and move over 600 ms. Light or dark
  follows Windows.
- **Pictures come through a protocol of the app's own**, `kabegami://` (on Windows,
  `http://kabegami.localhost/thumb/<id>` and `/image/<id>`; `src-tauri/src/protocol.rs`), and
  not through the `asset` protocol. It answers only with library ids, never a path. Thumbnails
  are made on first use, on a thread of their own.
- **A CSP** at last: own pages, `data:`, the protocol, and `th.wallhaven.cc` for previews.
  Tauri adds nonces to the CSP, and a nonce makes browsers ignore `'unsafe-inline'`, so
  `style-src` is left as written (`dangerousDisableAssetCspModification`): the screens drawn to
  scale need inline styles.
- **The window reads the library through its own connection**, and every change goes through the
  engine (`src-tauri/src/window.rs`, `engine/collection.rs`), so the engine's state stays right.
  The engine also sends its view to the main window (`kabegami:view`), so Now stays live.
- **Settings apply at once**: the window sends a JSON patch, and the engine merges it, checks it,
  then applies it:
  - a shortcut another app holds is refused, and the old one kept;
  - the start with Windows is switched;
  - the language changes live in the window, the tray and the palette.

  A refusal comes back as a list of problems with codes, shown under the field, in the user's
  language.
- **Tag search** (`kabegami-core/src/tag_search.rs`):
  - it reads Wallhaven's tag search page, and falls back to the API when the page has nothing;
  - results are ranked: the exact name first, then names with every word typed, then by
    wallpaper count;
  - searches are cached for 7 days in the library.
- **Preview** (`kabegami-core/src/preview.rs`): the next download's own candidates and verdicts,
  streamed over a Tauri channel one by one, and stopped when a newer one starts. It uses what the
  library already knows (its wallpapers, its refusals), so a known work answers in about 2 s.
  Otherwise each wallpaper's tags cost one API call, 1.4 s apart.
- **Library schema v4**: refusals remember their work, and the `tag_searches` cache. Bans can be
  listed and lifted.
- **Starter packs** are JSON files built into the engine (`kabegami-core/packs/`). Theme names
  are translated; series names are not. Each pack shows 4 sample wallpapers. Every sample was
  previewed against the strict filter with `examples/preview.rs`, then looked at. Five were
  turned down: a collage, an almost black picture, a logo with a gun, an advert, a figure.
- **The browser mocks** (`ui/src/lib/mock.ts`) are a small fake engine:
  - scenes: `?mock`, `?mock=first`, `?mock=empty`;
  - colours: `&swatch=white|black|red|yellow|blue|green&scheme=light|dark`;
  - `&pick=<n>` ticks a tag, so the preview can be screenshotted.

  `scripts/mock_pictures.py` copies a few of the user's own pictures into `ui/dev-public/`,
  which git ignores and only the dev server serves. The mocks are imported only in dev, so none
  of it reaches the build.

Known limits, left for later:
- **The wallpaper folder** is chosen on the first run. Settings shows it and opens it, but does
  not move it (that means moving the files).
- **"Check my collection again"** after a change to the blocklist is still only in the engine
  (`recheck`). The interface has no button for it yet.
- **The first run's last step** (`setup_finish`) was not run on the real PC, because it would
  replace the settings. It was tested in the browser, and its packs by `tests/packs.rs`.

---

## Step 6: ready for other people ✅

Until now Kabegami ran on one PC, its author's. This step is about what goes wrong, or is missing,
on anybody else's.

**Nothing is lost, nothing fails silently**:
- **An unplugged drive used to empty the library**, favourites included, and the next download
  would then delete the files that had lost their heart. Now a wallpaper folder out of reach is
  left as it is (the rotation waits, the user is told once), and a file that vanished then came
  back gets its favourite, its date and its tags again (schema v5, `forgotten`).
- **A damaged `settings.json`** is set aside, and the copy made at the last good start is used
  (`settings.json.bak`); with no copy, the first run starts again.
- **A missing blocklist** in `settings.json` is the strict one, not an empty one.
- **A failure to start, or a crash**, is written to `logs\crash.log` and shown in a message box. A
  release build has no console: it used to just vanish.
- **A folder that cannot be written to** is refused, with a message, on the first run too.
- **The engine is tested** (`src-tauri/src/engine/tests.rs`): what it asks of the app goes through
  a trait (`src-tauri/src/shell.rs`), so it runs on a pretend desktop, with no window.

**For any PC**:
- **The user's own folders** (`kabegami-core/src/local.rs`): looked at on a thread at startup,
  when they change in Settings, and every hour. A picture's id is `local` + the md5 of its path,
  so it can be a favourite, banned, and in the history like any other. Pictures under 1280×720
  are left out. Schema v6.
- **Lighter automatic downloads**, **a higher minimum resolution for big screens**, and **credits**:
  see [SPEC.md](SPEC.md).

---

## Step 7: polish

- **Installer** (NSIS, for the current user, no administrator rights). The uninstaller also removes
  the "start with Windows" entry (`src-tauri/windows/hooks.nsh`), and the settings and library only
  if the user ticks the box. The wallpapers always stay.
- **Updates** (`src-tauri/src/update.rs`): looks at the GitHub releases once a day, can be turned
  off, and installs only when asked. It cannot read the releases of a private repository, so it
  goes live when the repository is published.
- **Starting with Windows** (`crates/kabegami-desktop/src/autostart.rs`) replaces Tauri's
  `autostart` plugin, which wrote the entry for every user when run as administrator (the
  uninstaller could not remove it), did not quote the path, and undid a block set in the Task
  Manager at every launch. The CI found the first one.
- **The manifest** (`src-tauri/windows/app.manifest`) declares Windows 8 and later: without it,
  Windows refuses the layered child windows that the transition needs on Windows 11 24H2.
- **CI** (`.github/workflows/`): every push is tested, then the installer is built, installed, run
  and uninstalled on a clean Windows (`scripts/smoke-test.ps1`). A `v*` tag drafts a release: see
  [RELEASING.md](RELEASING.md).
- **Licences** of everything inside the app: `scripts/third-party.mjs` writes `THIRD-PARTY.txt`,
  installed next to the app.
- **README** for users, [CONTRIBUTING.md](../CONTRIBUTING.md) for developers.

**Checks**: CI is green. Still to try on real computers: Windows 10, and the transition on
Windows 11 24H2.

---

## macOS (experimental)

**Work**:
- `kabegami-desktop/src/macos.rs`: screens by their stable UUID, a wallpaper per screen, a panorama
  cut per screen, lock, sleep, screens and virtual desktops, Low Power Mode, costly connections.
- A wallpaper set on a Mac only goes to the Space on show: `SystemEvent::SpaceChanged` makes the
  engine set the same one again when another Space comes on show.
- Starting at login: a launch agent in `~/Library/LaunchAgents`, never for an app run from its disk
  image.
- In the Dock only while the window is open; a one-colour icon in the menu bar.
- One `.dmg` for Apple silicon and Intel, signed "ad hoc" (no Apple account).

**Checks**: the CI installs it on GitHub's Macs, checks the wallpaper, the login entry and quitting,
and keeps pictures of the screen. Never tried: several screens, several Spaces, unlock, sleep, a
downloaded app's first launch, a real update.

## After v1

See the "After v1" section of [SPEC.md](SPEC.md): the v1.1 "ambiance", the lock screen, the
transition on macOS, more sources.

## Development notes

- Rust lives in `%USERPROFILE%\.cargo\bin`. In Git Bash, run `export PATH="$HOME/.cargo/bin:$PATH"`
  if `cargo` is not found.
- The first `cargo build -p kabegami` takes about 15 minutes; after that it takes seconds.
  Dependencies are optimised even in debug builds (see the root `Cargo.toml`), so image and SQLite
  tests stay fast.
- `cargo test -p kabegami-core --no-fail-fast` runs every test file even when one fails.
- `cargo run -p kabegami-core --example fetch -- <folder> [work...]`
  runs one real download into `<folder>`, never into the real wallpaper folder. Run it twice to
  see the cycle carry on.
- Don't edit Rust through shell scripts (`sed`, Python heredocs): they turned `\b` into a
  backspace character in a regex. Use the editor tools.
- **To drive the real app without touching the desktop** (no clicks, no keys), start it with
  WebView2's DevTools port, on this machine only:

  ```powershell
  $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=9333"
  .\target\release\kabegami.exe
  ```

  `http://127.0.0.1:9333/json/list` lists the pages. Through each page's WebSocket (Chrome
  DevTools Protocol), `Runtime.evaluate` runs code in the page: it can call
  `window.__TAURI_INTERNALS__.invoke(...)` or click elements. Events the page listens to need
  `{ bubbles: true }`, because Svelte 5 listens at the root. `Page.navigate` opens a screen
  (`?page=collection&add=Frieren`). `Page.captureScreenshot` takes a picture of the page.
  Restart the app normally afterwards, so the port closes.
- To capture a window from PowerShell, make the process DPI-aware first
  (`SetProcessDPIAware`). Without it, `GetWindowRect` gives scaled sizes and `PrintWindow`
  crops the window.
