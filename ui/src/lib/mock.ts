// A pretend app, so the window runs in a plain browser (`npm run dev`, then
// http://localhost:1420/?mock) for screenshots and design reviews. Only loaded by the dev server.
//
//   ?mock            two screens and a full collection
//   ?mock=first      the first run
//   ?mock=empty      no wallpaper yet
//   &swatch=white    force the colours of the main screen's picture (white, black, red, yellow…)
//   &update          a newer version is out
//   &page=collection|settings  &work=<name>  &add=<name>  &scheme=light|dark  &lang=en
//
// With scripts/mock_pictures.py run once, it shows pictures of your own collection
// (ui/dev-public/, never committed); otherwise plain gradients.

import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import packFiles from "../../../crates/kabegami-core/packs/anime.json";
import gamesPack from "../../../crates/kabegami-core/packs/games.json";
import naturePack from "../../../crates/kabegami-core/packs/nature.json";
import spacePack from "../../../crates/kabegami-core/packs/space.json";
import citiesPack from "../../../crates/kabegami-core/packs/cities.json";
import minimalPack from "../../../crates/kabegami-core/packs/minimal.json";
import { usePictures } from "./ipc";
import type {
  BanRecord,
  PictureItem,
  PreviewEvent,
  RoundView,
  Settings,
  Swatch,
  TagHit,
  View,
  Work,
} from "./types";

interface MockPicture extends PictureItem {
  swatch: Swatch;
}

const params = new URLSearchParams(location.search);
const scene = params.get("mock") || "full";
const lang = (params.get("lang") ?? navigator.language).startsWith("fr") ? "fr" : "en";

const EXTREMES: Record<string, Swatch> = {
  white: { dominant: "#ffffff", vivid: "#f4f4f4", light: true },
  black: { dominant: "#000000", vivid: "#050505", light: false },
  red: { dominant: "#e00000", vivid: "#ff0000", light: false },
  yellow: { dominant: "#ffe600", vivid: "#ffff00", light: true },
  blue: { dominant: "#0010c0", vivid: "#0000ff", light: false },
  green: { dominant: "#00c000", vivid: "#00ff00", light: true },
};

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

// -- pictures -------------------------------------------------------------------------------------

const WORKS: Work[] = [
  { name: "Frieren", kind: "anime", tags: [148110], per_run: 5, cap: 30 },
  { name: "Studio Ghibli", kind: "anime", tags: [1748], per_run: 5, cap: 30 },
  { name: "Makoto Shinkai", kind: "anime", tags: [7435, 54397, 81363, 140989], per_run: 5, cap: 30 },
  { name: "Elden Ring", kind: "game", tags: [108698], per_run: 5, cap: 30 },
  { name: "Ghost of Tsushima", kind: "game", tags: [69260], per_run: 5, cap: 30 },
  { name: "Mountains", kind: "theme", tags: [328], per_run: 5, cap: 30 },
  { name: "Discovery", kind: "discovery", tags: [], per_run: 5, cap: 30 },
];

/** A gradient standing in for a wallpaper. */
function gradient(swatch: Swatch): string {
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="480" height="270"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="${swatch.dominant}"/><stop offset="1" stop-color="${swatch.vivid}"/></linearGradient></defs><rect width="480" height="270" fill="url(#g)"/></svg>`;
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

function generated(): MockPicture[] {
  const hues = [210, 30, 280, 120, 350, 190];
  const pictures: MockPicture[] = [];
  WORKS.slice(0, 6).forEach((work, w) => {
    for (let i = 0; i < 9; i++) {
      const h = (hues[w] + i * 9) % 360;
      pictures.push({
        id: `${work.name.slice(0, 2).toLowerCase()}${w}${i}xq`,
        work: work.name,
        width: 3840,
        height: 2160,
        favourite: i % 4 === 0,
        addedAt: new Date(Date.now() - (w * 9 + i) * 36e5 * 7).toISOString(),
        file: null,
        swatch: {
          dominant: `hsl(${h} 35% ${18 + i * 2}%)`,
          vivid: `hsl(${(h + 30) % 360} 70% 60%)`,
          light: false,
        },
      });
    }
  });
  return pictures;
}

/** One of the user's own folders. */
const OWN_FOLDER = "Photos";

function ownPictures(): MockPicture[] {
  return [0, 1, 2].map((i) => ({
    id: `local${String(i).repeat(32)}`,
    work: OWN_FOLDER,
    width: 4032,
    height: 3024,
    favourite: i === 0,
    addedAt: new Date(Date.now() - i * 864e5).toISOString(),
    file: `IMG_20260${i + 1}12.jpg`,
    swatch: { dominant: `hsl(${200 + i * 20} 40% 35%)`, vivid: "#e0b070", light: false },
  }));
}

let pictures: MockPicture[] = [];
let real = false;

async function loadPictures() {
  try {
    const response = await fetch("/mock/pictures.json");
    if (response.ok) {
      pictures = await response.json();
      real = pictures.length > 0;
    }
  } catch {
    // No real pictures: gradients.
  }
  if (!real) pictures = generated();
  pictures.push(...ownPictures());
  const byId = new Map(pictures.map((p) => [p.id, p]));
  const url = (id: string) => (real && byId.get(id)?.file === undefined && byId.has(id) ? `/mock/${id}.jpg` : gradient(byId.get(id)?.swatch ?? EXTREMES.black));
  usePictures(url, url);
}

// -- state ----------------------------------------------------------------------------------------

function works(): Work[] {
  if (!real) return WORKS;
  const mine = pictures.filter((p) => p.work !== OWN_FOLDER);
  const known = [packFiles, gamesPack].flatMap((p) => p.works);
  const names = [...new Set(mine.map((p) => p.work))];
  return names.map((name) => {
    const pack = known.find((w) => (typeof w.name === "string" ? w.name : w.name.fr) === name);
    return {
      name,
      kind: (pack?.kind ?? "anime") as Work["kind"],
      tags: pack?.tags ?? [],
      per_run: 5,
      cap: 30,
    };
  });
}

let settings: Settings;
let setupPending = scene === "first";
let screenPicks: string[] = [];
let favourites = new Set<string>();
let bans: BanRecord[] = [
  { id: "28j5dm", why: "off topic", work: "Discovery", at: "2026-12-02T20:14:00Z", tags: ["anime", "crossover", "collage"] },
  { id: "qr5rmd", why: "poor quality", work: "Red Dead Redemption", at: "2026-12-01T09:02:00Z", tags: ["red dead redemption 2", "logo"] },
  { id: "d68yjj", why: null, work: "Violet Evergarden", at: "2026-11-29T18:40:00Z", tags: ["violet evergarden", "dark"] },
];
let paused = false;
let revision = 0;
let nextChangeAt = Date.now() + 47_000;
let downloading = {
  running: false,
  work: null as string | null,
  worksDone: 0,
  worksTotal: 0,
  downloaded: 0,
  refused: 0,
  stopped: false,
  lastAt: "2026-12-02T08:30:00Z" as string | null,
  nextAt: new Date(Date.now() + 2 * 864e5).toISOString() as string | null,
};
let pendingBan: View["pendingBan"] = null;

function picture(id: string) {
  const p = pictures.find((x) => x.id === id);
  if (!p) return null;
  const forced = params.get("swatch");
  const swatch = forced && EXTREMES[forced] && id === screenPicks[0] ? EXTREMES[forced] : p.swatch;
  return {
    id: p.id,
    work: p.work,
    width: p.width,
    height: p.height,
    favourite: favourites.has(p.id),
    thumb: null,
    swatch,
    addedAt: p.addedAt,
    file: p.file ?? null,
    uploader: p.file ? null : "someone",
  };
}

function view(): View {
  const empty = scene === "empty" || setupPending;
  const screens = [
    { id: "\\\\.\\DISPLAY1", x: 0, y: 0, width: 1920, height: 1080 },
    { id: "\\\\.\\DISPLAY2", x: 1920, y: 0, width: 1920, height: 1080 },
  ];
  return {
    screens: screens.map((s, i) => ({ ...s, picture: empty ? null : picture(screenPicks[i]) })),
    busy: false,
    paused,
    pendingBan,
    suggestion: scene === "full" ? { tagId: 2591, name: "maid", bans: 3 } : null,
    empty,
    shortcut: settings.shortcuts.palette,
    nextChangeAt: paused ? null : nextChangeAt,
    intervalMinutes: settings.rotation.interval_minutes,
    fetch: { ...downloading, nextAt: settings.downloads.mode === "manual" ? null : downloading.nextAt },
    revision,
  };
}

function publish() {
  void emit("kabegami:view", view());
}

function changed() {
  revision += 1;
  publish();
}

function rotate() {
  const pool = pictures.filter((p) => !screenPicks.includes(p.id));
  const work = pool[Math.floor(Math.random() * pool.length)]?.work;
  const same = pool.filter((p) => p.work === work);
  screenPicks = [same[0]?.id ?? pool[0]?.id, same[1]?.id ?? pool[1]?.id];
  nextChangeAt = Date.now() + settings.rotation.interval_minutes * 60_000;
  publish();
}

function history(): RoundView[] {
  const rounds: RoundView[] = [];
  for (let i = 0; i < 24; i++) {
    const a = pictures[(i * 2) % pictures.length];
    const b = pictures[(i * 2 + 1) % pictures.length];
    rounds.push({
      round: 400 - i,
      shownAt: new Date(Date.now() - i * 61_000 - 5_000).toISOString(),
      picks: [
        { screen: "\\\\.\\DISPLAY1", id: a.id, work: i === 5 ? null : a.work },
        { screen: "\\\\.\\DISPLAY2", id: b.id, work: b.work },
      ],
    });
  }
  return rounds;
}

// -- adding a work --------------------------------------------------------------------------------

const FRIEREN_TAGS: TagHit[] = [
  { id: 148110, name: "Frieren", category: ["Anime & Manga", "Characters"], wallpapers: 834, sampled: null },
  { id: 117482, name: "Sousou No Frieren", category: ["Anime & Manga", "Series"], wallpapers: 1377, sampled: null },
  { id: 148650, name: "Fern (Sousou No Frieren)", category: ["Anime & Manga", "Characters"], wallpapers: 637, sampled: null },
  { id: 151570, name: "Ubel (Sousou No Frieren)", category: ["Anime & Manga", "Characters"], wallpapers: 91, sampled: null },
  { id: 148806, name: "Stark (Sousou no Frieren)", category: ["Anime & Manga", "Characters"], wallpapers: 73, sampled: null },
  { id: 148854, name: "Himmel (Sousou no Frieren)", category: ["Anime & Manga", "Characters"], wallpapers: 58, sampled: null },
];

/** The real preview of Frieren (148110), as Wallhaven answered it on 3 December 2026. */
const FRIEREN_PREVIEW: [string, number, number, number, string | null][] = [
  ["8gpwmy", 3840, 2160, 32, null],
  ["lyjvl2", 3840, 2160, 468, null],
  ["rrz76w", 3840, 2160, 457, "in"],
  ["p9m13e", 3840, 2160, 315, null],
  ["9depzk", 3840, 2160, 264, null],
  ["vq27r8", 1920, 1080, 234, null],
  ["mlzzx8", 2560, 1440, 220, null],
  ["6dxq67", 6400, 3600, 207, null],
  ["yqkqeg", 1920, 1080, 177, "in"],
  ["jxlp8q", 1920, 1080, 164, null],
  ["6l5wpl", 3840, 2160, 160, "upscaled"],
  ["85prg1", 2000, 1125, 147, null],
  ["gw5ypd", 4096, 2304, 146, null],
  ["gpl3kq", 1920, 1080, 130, "screen shot"],
  ["851jyo", 7680, 4320, 129, "upscaled"],
  ["9ozlpk", 3840, 2160, 119, "upscaled"],
  ["expj3o", 3500, 1969, 115, null],
  ["ly3lyy", 3840, 2160, 112, null],
];

let previewRun = 0;

async function preview(work: Work, channel: { onmessage: (e: PreviewEvent) => void }) {
  const run = ++previewRun;
  await sleep(700);
  let count = 0;
  for (const [id, width, height, favorites, verdict] of FRIEREN_PREVIEW) {
    if (run !== previewRun) return;
    const thumb = `https://th.wallhaven.cc/small/${id.slice(0, 2)}/${id}.jpg`;
    const base = { event: "item" as const, id, thumb, width, height, favorites };
    channel.onmessage(
      verdict === null
        ? { ...base, verdict: "accepted" }
        : verdict === "in"
          ? { ...base, verdict: "inCollection" }
          : { ...base, verdict: "refused", reason: work.kind === "game" && verdict === "screen shot" ? "upscaled" : verdict },
    );
    count += 1;
    await sleep(160);
  }
  if (run === previewRun) channel.onmessage({ event: "done", count });
}

// -- downloads ------------------------------------------------------------------------------------

async function download() {
  if (downloading.running) return;
  const names = settings.engine.works.map((w) => w.name);
  downloading = { ...downloading, running: true, work: null, worksDone: 0, worksTotal: names.length, downloaded: 0, refused: 0, stopped: false };
  publish();
  for (const name of names) {
    if (!downloading.running) return;
    downloading.work = name;
    publish();
    await sleep(900);
    downloading.downloaded += 2 + (name.length % 3);
    downloading.refused += name.length % 2;
    downloading.worksDone += 1;
    revision += 1;
    publish();
  }
  downloading = { ...downloading, running: false, work: null, lastAt: new Date().toISOString() };
  if (screenPicks.length === 0) rotate();
  changed();
}

// -- settings -------------------------------------------------------------------------------------

function merge(target: Record<string, unknown>, patch: Record<string, unknown>) {
  for (const [k, v] of Object.entries(patch)) {
    const slot = target[k];
    if (v && typeof v === "object" && !Array.isArray(v) && slot && typeof slot === "object" && !Array.isArray(slot)) {
      merge(slot as Record<string, unknown>, v as Record<string, unknown>);
    } else {
      target[k] = v;
    }
  }
}

function updateSettings(patch: Record<string, unknown>) {
  const next = structuredClone(settings) as unknown as Record<string, unknown>;
  merge(next, patch);
  const s = next as unknown as Settings;
  const problems = [];
  if (s.rotation.interval_minutes < 1) problems.push({ code: "zeroInterval", work: null, field: null, message: "" });
  if (/alt\+f4/i.test(s.shortcuts.palette))
    problems.push({ code: "shortcutTaken", work: null, field: "shortcuts.palette", message: "" });
  for (const w of s.engine.works) {
    if (!w.name.trim()) problems.push({ code: "emptyName", work: null, field: null, message: "" });
    if (w.kind !== "discovery" && w.tags.length === 0)
      problems.push({ code: "noTags", work: w.name, field: null, message: "" });
    if (w.cap < w.per_run) problems.push({ code: "capBelowPerRun", work: w.name, field: null, message: "" });
  }
  const names = s.engine.works.map((w) => w.name.toLowerCase());
  const twice = names.find((n, i) => names.indexOf(n) !== i);
  if (twice) problems.push({ code: "duplicateName", work: twice, field: null, message: "" });
  if (problems.length) throw problems;
  settings = s;
  changed();
  return structuredClone(settings);
}

// -- the fake IPC ---------------------------------------------------------------------------------

export async function install() {
  await loadPictures();
  settings = {
    engine: {
      defaults: { per_run: 5, cap: 30, min_favorites: 5, min_width: 1920, min_height: 1080, ratios: [{ width: 16, height: 9 }] },
      blocklist: ["bikini", "swimwear", "swimsuit", "cleavage", "lingerie", "underwear", "ecchi", "nude", "thigh", "stockings", "bunny girl"],
      works: setupPending ? [] : works(),
    },
    images_dir: null,
    local_folders: ["C:\\Users\\you\\Pictures\\Photos"],
    rotation: { interval_minutes: 1, on_unlock: true, mode: "coordinated", paused: false, transition: true },
    downloads: { mode: "automatic_with_summary" },
    shortcuts: { palette: "Super+Ctrl+W" },
    start_with_system: true,
    check_updates: true,
    language: null,
    setup_pending: setupPending,
  };
  favourites = new Set(pictures.filter((p, i) => p.favourite || i % 6 === 3).map((p) => p.id));
  // ?pick=<n>: tick the n-th tag found, as a user would, so a screenshot shows the preview.
  const pick = params.get("pick");
  if (pick) {
    const tick = setInterval(() => {
      const box = document.querySelectorAll<HTMLInputElement>(".hits input[type=checkbox]")[Number(pick)];
      if (box) {
        clearInterval(tick);
        box.click();
      }
    }, 100);
  }
  if (scene === "full") {
    const first = pictures[0];
    const second = pictures.find((p) => p.work === first.work && p.id !== first.id) ?? pictures[1];
    screenPicks = [first.id, second.id];
  }
  setInterval(() => {
    if (!paused && Date.now() >= nextChangeAt && scene === "full") rotate();
  }, 1000);

  mockWindows("main");
  mockIPC(
    async (cmd, args) => {
      const a = (args ?? {}) as Record<string, any>;
      switch (cmd) {
        case "app_info":
          return {
            version: "0.1.0",
            lang,
            setupPending,
            imagesDir: "C:\\Users\\you\\Pictures\\Kabegami",
            defaultImagesDir: "C:\\Users\\you\\Pictures\\Kabegami",
          };
        case "palette_view":
          return view();
        case "collection_summary": {
          const followed = settings.engine.works.map((w) => {
            const mine = pictures.filter((p) => p.work === w.name);
            return {
              name: w.name,
              kind: w.kind,
              local: false,
              tags: w.tags,
              perRun: w.per_run,
              cap: w.cap,
              wallpapers: mine.length,
              favourites: mine.filter((p) => favourites.has(p.id)).length,
            };
          });
          const orphans = [...new Set(pictures.map((p) => p.work))]
            .filter((name) => !settings.engine.works.some((w) => w.name === name))
            .map((name) => ({
              name,
              kind: null,
              local: name === OWN_FOLDER,
              tags: [],
              perRun: 0,
              cap: 0,
              wallpapers: pictures.filter((p) => p.work === name).length,
              favourites: pictures.filter((p) => p.work === name && favourites.has(p.id)).length,
            }));
          return {
            works: [...followed, ...orphans],
            wallpapers: pictures.length,
            favourites: favourites.size,
            banned: bans.length,
          };
        }
        case "collection_pictures":
          await sleep(80);
          return pictures
            .filter((p) => (a.work == null || p.work === a.work) && (!a.favourites || favourites.has(p.id)))
            .map(({ swatch: _s, ...p }) => ({ ...p, favourite: favourites.has(p.id) }));
        case "collection_history":
          return a.before ? [] : history();
        case "collection_bans":
          return bans;
        case "collection_act":
          return act(a.action);
        case "palette_act":
          return;
        case "tag_search":
          await sleep(500);
          return /frieren/i.test(a.query) ? FRIEREN_TAGS : [];
        case "work_preview":
          void preview(a.work, a.onEvent);
          return;
        case "work_preview_stop":
          previewRun += 1;
          return;
        case "settings_get":
          return structuredClone(settings);
        case "settings_update":
          return updateSettings(a.patch);
        case "update_status":
          return params.has("update") ? { version: "0.2.0" } : null;
        case "update_check":
          await sleep(600);
          return null;
        case "pick_folder":
          return "D:\\Wallpapers";
        case "setup_packs":
          return [packFiles, gamesPack, naturePack, spacePack, citiesPack, minimalPack].map((p) => ({
            id: p.id,
            name: p.name[lang],
            about: p.about[lang],
            works: p.works.map((w) => (typeof w.name === "string" ? w.name : w.name[lang])),
            samples: p.samples,
          }));
        case "setup_finish": {
          setupPending = false;
          const chosen = [packFiles, gamesPack, naturePack, spacePack, citiesPack, minimalPack].filter((p) =>
            (a.packs as string[]).includes(p.id),
          );
          settings.engine.works = chosen.flatMap((p) =>
            p.works.map((w) => ({
              name: typeof w.name === "string" ? w.name : w.name[lang],
              kind: w.kind as Work["kind"],
              tags: w.tags,
              per_run: 5,
              cap: 30,
            })),
          );
          settings.start_with_system = a.startWithSystem as boolean;
          settings.setup_pending = false;
          void download();
          return structuredClone(settings);
        }
        default:
          console.warn("mock: no answer for", cmd, args);
          return null;
      }
    },
    { shouldMockEvents: true },
  );
}

function act(action: Record<string, any>) {
  switch (action.action) {
    case "favourite":
      if (action.on) favourites.add(action.id);
      else favourites.delete(action.id);
      return changed();
    case "ban": {
      const p = pictures.find((x) => x.id === action.id);
      const onScreen = screenPicks.indexOf(action.id);
      if (onScreen >= 0) {
        pendingBan = {
          id: action.id,
          work: p?.work ?? "",
          screen: onScreen === 0 ? "\\\\.\\DISPLAY1" : "\\\\.\\DISPLAY2",
          thumb: null,
          endsAt: Date.now() + 10_000,
          seconds: 10,
        };
        setTimeout(() => {
          if (pendingBan?.id === action.id) {
            pendingBan = null;
            changed();
          }
        }, 10_000);
        screenPicks[onScreen] = pictures.find((x) => !screenPicks.includes(x.id))?.id ?? action.id;
      }
      bans = [{ id: action.id, why: action.reason, work: p?.work ?? null, at: new Date().toISOString(), tags: [] }, ...bans];
      pictures = pictures.filter((x) => x.id !== action.id);
      return changed();
    }
    case "undo_ban":
      pendingBan = null;
      return changed();
    case "unban":
      bans = bans.filter((b) => b.id !== action.id);
      return changed();
    case "show":
      screenPicks[0] = action.id;
      return publish();
    case "remove_work":
      settings.engine.works = settings.engine.works.filter((w) => w.name !== action.name);
      if (!action.keep_files) pictures = pictures.filter((p) => p.work !== action.name || favourites.has(p.id));
      return changed();
    case "pause":
      paused = !paused;
      nextChangeAt = Date.now() + settings.rotation.interval_minutes * 60_000;
      return publish();
    case "next":
    case "previous":
      return rotate();
    case "download_now":
      return void download();
    case "cancel_download":
      downloading = { ...downloading, running: false, work: null, stopped: true };
      return publish();
    default:
      return;
  }
}
