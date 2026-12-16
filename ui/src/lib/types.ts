// What the app sends to the main window (src-tauri/src/window.rs). Views are camelCase; the
// settings keep the snake_case of settings.json.

export type {
  FetchView,
  PaletteView as View,
  PendingBan,
  Picture,
  ScreenView,
  Suggestion,
} from "../palette/types";
export type { Swatch } from "./chameleon";

export type Lang = "fr" | "en";

export interface AppInfo {
  version: string;
  lang: Lang;
  setupPending: boolean;
  imagesDir: string;
  defaultImagesDir: string;
}

/** An update found, ready to install. */
export interface Update {
  version: string;
}

// -- collection ---------------------------------------------------------------------------------

export type Kind = "anime" | "game" | "theme" | "discovery";

export interface WorkEntry {
  name: string;
  /** null: one of the user's own folders, or no longer followed with wallpapers still there. */
  kind: Kind | null;
  /** One of the user's own folders. */
  local: boolean;
  tags: number[];
  perRun: number;
  cap: number;
  wallpapers: number;
  favourites: number;
}

export interface CollectionSummary {
  works: WorkEntry[];
  wallpapers: number;
  favourites: number;
  banned: number;
}

export interface PictureItem {
  id: string;
  work: string;
  width: number | null;
  height: number | null;
  favourite: boolean;
  addedAt: string;
  /** The file's name, for a picture of the user's own folders. */
  file: string | null;
}

export interface RoundView {
  round: number;
  shownAt: string;
  picks: { screen: string; id: string; work: string | null }[];
}

export interface BanRecord {
  id: string;
  why: string | null;
  work: string | null;
  at: string;
  tags: string[];
}

export type CollectionAction =
  | { action: "favourite"; id: string; on: boolean }
  | { action: "ban"; id: string; reason: string | null }
  | { action: "unban"; id: string }
  | { action: "show"; id: string }
  | { action: "open_page"; id: string }
  | { action: "open_folder" }
  | { action: "remove_work"; name: string; keep_files: boolean }
  | { action: "pause" }
  | { action: "next" }
  | { action: "previous" }
  | { action: "undo_ban" }
  | { action: "download_now" }
  | { action: "cancel_download" };

// -- adding a work --------------------------------------------------------------------------------

export interface TagHit {
  id: number;
  name: string;
  category: string[];
  wallpapers: number | null;
  sampled: number | null;
}

export type Verdict =
  | { verdict: "accepted" }
  | { verdict: "inCollection" }
  | { verdict: "banned" }
  | { verdict: "refused"; reason: string };

export type PreviewItem = {
  id: string;
  thumb: string | null;
  width: number;
  height: number;
  favorites: number;
} & Verdict;

export type PreviewEvent =
  | ({ event: "item" } & PreviewItem)
  | { event: "done"; count: number }
  | { event: "failed"; message: string };

// -- settings -------------------------------------------------------------------------------------

export interface Work {
  name: string;
  kind: Kind;
  tags: number[];
  per_run: number;
  cap: number;
}

export interface Ratio {
  width: number;
  height: number;
}

export type RotationMode = "coordinated" | "independent" | "panorama";
export type DownloadMode = "automatic" | "manual" | "automatic_with_summary";

export interface Settings {
  engine: {
    defaults: {
      per_run: number;
      cap: number;
      min_favorites: number;
      min_width: number;
      min_height: number;
      ratios: Ratio[];
    };
    blocklist: string[];
    works: Work[];
  };
  images_dir: string | null;
  local_folders: string[];
  rotation: {
    interval_minutes: number;
    on_unlock: boolean;
    mode: RotationMode;
    paused: boolean;
    transition: boolean;
  };
  downloads: { mode: DownloadMode };
  shortcuts: { palette: string };
  start_with_system: boolean;
  check_updates: boolean;
  language: Lang | null;
  setup_pending: boolean;
}

/** Anything from a field to a whole section of the settings. */
export type DeepPartial<T> = { [K in keyof T]?: T[K] extends (infer U)[] ? U[] : T[K] extends object | null ? DeepPartial<T[K]> | null : T[K] };

export interface Problem {
  code: string;
  work: string | null;
  field: string | null;
  message: string;
}

// -- first run ------------------------------------------------------------------------------------

export interface PackView {
  id: string;
  name: string;
  about: string;
  works: string[];
  samples: string[];
}
