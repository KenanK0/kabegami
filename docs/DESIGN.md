# Kabegami: interface design

The design plan for step 5, written before the code and checked against the usual defaults of
generated interfaces. [SPEC.md](SPEC.md) says what the app does; this file says how it looks and
why.

## Subject

Kabegami hangs pictures on a desktop. Its user follows anime and games, cares about how things
look, and opens the window rarely: to see what is on the screens now, to tidy the collection, to
add a work, or to change a setting. Most of the time the app lives in the tray and the palette.

The metaphor is a **small museum**: the desktop is the exhibition room, each wallpaper is a work on
the wall with its label, and the collection is the reserve, sorted by work. The metaphor shows in
the layout (labels, works hung to scale), never in the words: the interface says "Favourites",
"History" and "Banned", not museum jargon.

## Principles

1. **The colour comes from the wallpaper, and it is the only bold move.** No fixed brand colour:
   the ground, the ink and the accent are derived from the picture on the main screen, and they
   move smoothly to the next picture's colours on every change. Everything else stays quiet.
2. **The screens are drawn to scale.** The home page shows the user's real screens, arranged as
   they are on the desk, each with its current wallpaper and its label. This is the one picture
   no other app could show.
3. **Labels, not cards.** Information about a wallpaper is set like a museum label: the work's
   name in an italic serif, then a few plain lines. No boxes with shadows around content.
4. **Native where it should be.** Segoe UI Variable for everything except the works' names, real
   keyboard shortcuts shown as keycaps, the window's own title bar.
5. **Refusals are shown, with their reason.** Adding a work previews what would come *and* what
   would be refused, and why. The banned list keeps the reasons.

## Colour

Computed in `ui/src/lib/chameleon.ts` from the wallpaper's swatch (the dominant colour, the most
vivid one, light or dark), then checked: every pair of ink and ground meets WCAG AA (4.5:1), and
the lightness is pushed until it does. Tested on extreme pictures (all white, all black, pure
saturated hues).

The window follows Windows' light or dark mode; the wallpaper gives the hue and a measured
amount of chroma.

| Token | Dark mode | Light mode | Use |
|---|---|---|---|
| `--ground` | L 0.19, the dominant hue, chroma ≤ 0.035 | L 0.975, chroma ≤ 0.015 | Window background |
| `--raised` | L 0.23 | L 0.94 | Selected item, inputs |
| `--line` | L 0.31 | L 0.86 | Hairlines between groups |
| `--ink` | L 0.95, chroma ≤ 0.012 | L 0.2 | Text |
| `--ink-soft` | L 0.76 | L 0.42 | Secondary text, contrast ≥ 4.5:1 |
| `--accent` | the vivid hue, L 0.8, chroma 0.06 to 0.16 | L 0.5 | Links, current item, focus |
| `--on-accent` | L 0.2 | L 0.98 | Text on the accent |

With no wallpaper yet: hue 250, chroma 0.02 (a cool, neutral grey), accent hue 250.

## Type

- **Newsreader** (variable, optical size, italic only; bundled through `@fontsource-variable`):
  the works' names. It is the voice of the label, never used for anything else.
- **Segoe UI Variable** (system): everything else. Numbers are tabular.

Scale (px): 12, 13 (body), 15, 20, 28, 44. Line height 1.45 for text, 1.1 for the italic titles.
Line length under 70 characters.

## Layout

The window is 1200 × 800 by default, 720 × 480 at least. One bar at the top with the three
places, as words; the current one is in ink, the others in soft ink, underlined with the accent.
No sidebar of icons.

### Now (home)

```
 Now   Collection   Settings                                        ⏸ Pause
 ─────────────────────────────────────────────────────────────────────────────
                                                                  ┌─┐
   ┌─────────────────────────────┐ ┌─────────────────────────────┐ │░│  screens to
   │                             │ │                             │ └─┘  scale, as
   │      current wallpaper      │ │      current wallpaper      │      on the desk
   │                             │ │                             │
   └─────────────────────────────┘ └─────────────────────────────┘
   Frieren                          Studio Ghibli
   Wallhaven 9mrm1k, 3840 × 2160   Wallhaven rryv1w, 1920 × 1080
   In your favourites               Added on 3 December
   [←] [→] [F] [B] [I]              [←] [→] [F] [B] [I]

   Next change in 42 s ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━──────────
   Next download on 4 December.  [Download now]
```

When a download runs, the bottom line becomes its progress: the work being searched, what came,
what was refused.

### Collection

```
 Now   Collection   Settings
 ─────────────────────────────────────────────────────────────────────────────
  Favourites      12   │  Frieren                                   [Edit]
  History              │  27 wallpapers kept of 30, 5 new per download.
  Banned           4   │  Tag: Frieren (148110)
  ──────────────────   │
  Frieren         27   │  ▢ ▢ ▢ ▢ ▢
  Studio Ghibli   30   │  ▢ ▢ ▢ ▢ ▢        16:9 thumbnails; hover shows
  Elden Ring      18   │  ▢ ▢ ▢ ▢ ▢        Favourite, Ban, Show now
  …                    │
  + Add a work         │
```

- **A work**: its name in italic, what Kabegami does with it, the grid. Edit opens the same form
  as Add.
- **Favourites**: every favourite, across works.
- **History**: a log by time, one line per change: the time, then each screen's picture.
- **Banned**: the Wallhaven thumbnail, the reason given, the date, and "Allow again".
- **Add a work**: type a name; Kabegami lists the matching Wallhaven tags (name, category, number of
  wallpapers); tick the right ones and choose a kind; the preview fills in as Wallhaven answers,
  each picture either plain (would come) or dimmed with its reason (would be refused).

### Settings

One column of groups, each a heading and its fields: Rotation, Screens, Downloads, Filters,
Shortcut, Language, Startup. Errors sit under their field, in the user's language. Changes apply
at once; there is no Save button, except for the list of blocked tags, whose "Check my
collection again" previews what would be removed before anything is deleted.

### First run

A new user (no settings, nothing to import) picks starter packs: six labels with a strip of
example pictures each, then the folder (default `Pictures\Kabegami`), then "Start", which runs
the first download with its progress.

## Motion

Two moves, both answers to something that happened:
- the colours slide to the new wallpaper's in 600 ms when it changes;
- a new picture on the home page comes up like the desktop transition: from dark to its own
  tones, 500 ms.

Nothing else animates. `prefers-reduced-motion` turns both into instant changes.

## Review against the usual defaults

- **Cream ground with a terracotta accent, or near-black with an acid accent**: avoided by design,
  since the colours come from the wallpaper; the neutral fallback is a cool grey.
- **Identical rounded cards with soft shadows**: no cards; labels are plain text under pictures,
  groups are separated by space and hairlines. Thumbnails have a 4 px radius, the palette window
  (a floating object) 14 px; nothing else is rounded.
- **ALL-CAPS eyebrows, middle-dot meta strings, monospace data, "→" after links**: none. Meta
  lines are sentences ("Wallhaven 9mrm1k, 3840 × 2160"). Tag ids are plain numbers in brackets.
- **Sidebar of icons**: replaced by three words at the top.
- **Numbered markers**: only where there is a sequence (the first-run steps).
- **A hero with a big number**: the home page's hero is the user's own screens.
