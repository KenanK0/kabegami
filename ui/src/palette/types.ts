// What the engine publishes for the palette (src-tauri/src/palette.rs, camelCase).

export interface Swatch {
  dominant: string;
  vivid: string;
  light: boolean;
}

export interface Picture {
  id: string;
  work: string;
  width: number | null;
  height: number | null;
  favourite: boolean;
  thumb: string | null;
  swatch: Swatch | null;
  addedAt: string;
  /** The file's name, for a picture of the user's own folders. */
  file: string | null;
  /** Who put it on Wallhaven, if known. */
  uploader: string | null;
}

export interface ScreenView {
  id: string;
  x: number;
  y: number;
  width: number;
  height: number;
  picture: Picture | null;
}

export interface PendingBan {
  id: string;
  work: string;
  screen: string;
  thumb: string | null;
  endsAt: number;
  seconds: number;
}

export interface Suggestion {
  tagId: number;
  name: string;
  bans: number;
}

export interface PaletteView {
  screens: ScreenView[];
  busy: boolean;
  paused: boolean;
  pendingBan: PendingBan | null;
  suggestion: Suggestion | null;
  empty: boolean;
  shortcut: string;
  /** Unix ms of the next automatic change; null while paused or locked. */
  nextChangeAt: number | null;
  intervalMinutes: number;
  fetch: FetchView;
  /** Goes up whenever the collection changes. */
  revision: number;
}

export interface FetchView {
  running: boolean;
  work: string | null;
  worksDone: number;
  worksTotal: number;
  downloaded: number;
  refused: number;
  stopped: boolean;
  lastAt: string | null;
  nextAt: string | null;
}

export interface Info {
  id: string;
  work: string;
  width: number | null;
  height: number | null;
  format: string;
  addedAt: string;
  favourite: boolean;
  tags: string[] | null;
  uploader: string | null;
  /** Where its uploader says it comes from: an address, or a few words. */
  source: string | null;
}

export type Action =
  | { action: "next" }
  | { action: "previous" }
  | { action: "favourite"; screen: string }
  | { action: "ban"; screen: string; reason: string }
  | { action: "undo" }
  | { action: "open_page"; id: string }
  | { action: "open_source"; id: string }
  | { action: "block_tag"; tag_id: number; name: string }
  | { action: "dismiss_suggestion"; tag_id: number }
  | { action: "download_now" };
