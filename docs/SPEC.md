# Kabegami: product spec (v1)

Kabegami (壁紙, "wallpaper" in Japanese) is a desktop wallpaper manager. It aims to do better than
John's Background Switcher, whose own FAQ admits random-only selection, no per-screen sets and no
content filtering. These decisions come from the design interview of 2026-12-03. Change them
deliberately, not by accident.

## Promise

- **Never NSFW, even on request.** Wallhaven is always queried SFW-only. A tag blocklist (strict by
  default, editable) refuses fanservice, matching whole words: `ass` blocks `big ass`, never `glasses`.
- **Your folder stays yours.** Images are plain files. Kabegami only ever deletes files it downloaded.
- **Zero telemetry.** The app only talks to image sources and to the update check.

## Platforms

One codebase: Tauri 2, with a Rust core and a Svelte 5 + TypeScript UI. What differs per OS lives
behind `kabegami-desktop`'s `Desktop` trait.

| Platform | Status |
|---|---|
| Windows | v1 |
| macOS 12 and later | Experimental from v1: free, without an Apple account, tested on GitHub's Macs only. It stays so until people with Macs have tried it. |
| Linux | Best effort, later. Each desktop needs its own code, and GNOME has no per-screen wallpaper. |

## How it behaves

- **Kabegami replaces the Windows slideshow.** It lives in the tray, starts with Windows, and picks
  and applies each wallpaper itself.
- **Rotation**:
  - every minute by default (a user setting) and on every unlock; never while the session is
    locked, since nobody sees it;
  - **its own transition, "develop"**: the new wallpaper comes up like a photograph in the
    developer bath, darkest tones first, then the mid-tones, then the highlights, in soft patches
    that follow the picture's shapes (1.6 s). It can be turned off;
  - a shuffle with no repeats: every wallpaper is shown once before any comes back;
  - never the same work twice in a row;
  - favourites come back about twice as often.
- **Screens**: each screen is recognised by a stable id and remembered when re-plugged. Three modes:
  - **coordinated** (default): one work, then a different image per screen, each fitted to its ratio;
  - **independent**;
  - **panorama**.

  The ratios of every screen ever seen are added to the searches. On the first run, the minimum
  resolution is 2560×1440 if a screen is that big or bigger, 1920×1080 otherwise.
- **Downloads** run in the background, with a catch-up at startup:
  - daily during the first week, then every 3 days;
  - never in battery saver or on a metered connection;
  - light on data: in automatic runs, a work that already has all its wallpapers only gets a fifth
    of its usual new ones (about 1 GB a month for 30 works, instead of 5). "Download now" still
    brings them all;
  - three modes: automatic, manual only, or automatic with a summary notification (the default).

  Every former `config.yaml` setting is editable in the UI, and there is a "Download now" button
  with live progress.

## Control

One global shortcut, `Win+Ctrl+W`, opens a palette over the desktop:

| Key | Action |
|---|---|
| `→` / `←` | Next / previous (history) |
| `F` | Favourite: kept forever, outside the per-work cap, shown more often |
| `B` | Ban: one-click reason, then a 10 s "Banned · Undo" toast, then the file is deleted and the id remembered |
| `I` | Info card: work, tags, resolution, Wallhaven link |
| `Esc` | Close |

Per-action shortcuts are optional. After 3 bans share a tag that is not blocked yet, Kabegami
*suggests* blocking it. It never blocks the tag on its own.

## Curation

- **Add a work by name.** Kabegami finds the matching Wallhaven tags:
  - first from the website's tag search page;
  - falling back to the API: a text search, then the tags of about 15 results, ranked by frequency.

  You tick the right tags, then see a preview of what would be downloaded **and what would be
  refused, with the reason**.
- **Starter packs** for new users: Anime, Video games, Nature, Space, Cities, Minimal.
- **Check my collection again** after the rules change: Kabegami previews what would go, then
  applies it once you confirm. (The engine does it; the interface has no button yet.)

## Sources

v1 has two:
- **Wallhaven**, with the uploader and the source of each wallpaper shown on its info card. The
  pictures belong to their authors.
- **The user's own folders**: their pictures join the rotation, and can be favourites or banned,
  but Kabegami never changes, moves or deletes a file there. Banning one only stops showing it.

Sources are pluggable. A source without tags is accepted only if its content is curated at the
origin (Bing image of the day, NASA APOD), never a raw feed like Reddit. Unsplash is ruled out: its
API terms forbid wallpaper apps.

## Interface

- **Direction "Chameleon"**:
  - the UI has no fixed palette: it takes its colours from the current wallpaper, with WCAG AA
    contrast enforced;
  - the info card is laid out like a museum label.

  The colour is the one bold move; everything else stays sober.
- **Main screen**:
  - the current wallpaper(s), one per screen;
  - the collection by work;
  - Favourites, History, and Banned (with the reasons).
- **Languages**: French and English from day one.

## After v1

- **v1.1 "ambiance"**:
  - light wallpapers by day, dark ones in the evening (brightness is measured at download time
    from v1);
  - follow the Windows dark theme;
  - "day of <work>";
  - a weight slider per work;
  - a colour filter in the collection.
- **Later**: lock screen (if Windows allows it cleanly without admin rights), the transition on
  macOS, more sources.
- **Never**: animated or video wallpapers, desktop widgets.

## Publishing

- Free and open source (GPL-3.0). The repository is private until the first beta.
- Updates through GitHub Releases. The updater can only read public releases, so it goes live with
  publication.
- Code signing: SignPath, free for open source, once the first release is out (see
  [RELEASING.md](RELEASING.md)). Azure's signing is not open to individuals in Europe.
