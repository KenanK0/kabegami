// The window's calls to the app, typed. In a browser with `?mock`, mock.ts answers instead.

import { Channel, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AppInfo,
  BanRecord,
  CollectionAction,
  CollectionSummary,
  DeepPartial,
  PackView,
  PictureItem,
  PreviewEvent,
  Problem,
  RoundView,
  Settings,
  TagHit,
  Update,
  View,
  Work,
} from "./types";

/** `http://kabegami.localhost/thumb/<id>` on Windows, `kabegami://localhost/...` elsewhere. */
const base = navigator.userAgent.includes("Windows")
  ? "http://kabegami.localhost"
  : "kabegami://localhost";

export let thumbUrl = (id: string) => `${base}/thumb/${id}`;
export let imageUrl = (id: string) => `${base}/image/${id}`;

/** For the mocks: where the pictures come from in a browser. */
export function usePictures(thumb: (id: string) => string, image: (id: string) => string) {
  thumbUrl = thumb;
  imageUrl = image;
}

export const ipc = {
  appInfo: () => invoke<AppInfo>("app_info"),
  view: () => invoke<View>("palette_view"),
  onView: (f: (view: View) => void): Promise<UnlistenFn> =>
    listen<View>("kabegami:view", (e) => f(e.payload)),

  summary: () => invoke<CollectionSummary>("collection_summary"),
  pictures: (work: string | null, favourites = false) =>
    invoke<PictureItem[]>("collection_pictures", { work, favourites }),
  history: (before: number | null) => invoke<RoundView[]>("collection_history", { before }),
  bans: () => invoke<BanRecord[]>("collection_bans"),
  act: (action: CollectionAction) => invoke<void>("collection_act", { action }),
  blockTag: (tagId: number, name: string) =>
    invoke<void>("palette_act", { action: { action: "block_tag", tag_id: tagId, name } }),
  dismissSuggestion: (tagId: number) =>
    invoke<void>("palette_act", { action: { action: "dismiss_suggestion", tag_id: tagId } }),

  tagSearch: (query: string) => invoke<TagHit[]>("tag_search", { query }),
  preview: (work: Work, onEvent: (e: PreviewEvent) => void) => {
    const channel = new Channel<PreviewEvent>();
    channel.onmessage = onEvent;
    return invoke<void>("work_preview", { work, onEvent: channel });
  },
  stopPreview: () => invoke<void>("work_preview_stop"),

  settings: () => invoke<Settings>("settings_get"),
  /** Resolves with the saved settings; rejects with the problems found. */
  updateSettings: (patch: DeepPartial<Settings>) =>
    invoke<Settings>("settings_update", { patch }) as Promise<Settings>,
  pickFolder: () => invoke<string | null>("pick_folder"),

  update: () => invoke<Update | null>("update_status"),
  onUpdate: (f: (update: Update) => void): Promise<UnlistenFn> =>
    listen<Update>("kabegami:update", (e) => f(e.payload)),
  checkUpdate: () => invoke<Update | null>("update_check"),
  installUpdate: () => invoke<void>("update_install"),

  packs: () => invoke<PackView[]>("setup_packs"),
  finishSetup: (packs: string[], folder: string | null, startWithSystem: boolean) =>
    invoke<Settings>("setup_finish", { packs, folder, startWithSystem }),
};

/** The problems of a refused settings change (or one made of the error). */
export function problemsOf(error: unknown): Problem[] {
  if (Array.isArray(error)) return error as Problem[];
  return [{ code: "other", work: null, field: null, message: String(error) }];
}
