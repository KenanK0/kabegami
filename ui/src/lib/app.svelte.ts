// The window's shared state: where the user is, and what the engine last published.

import type { AppInfo, Update, View } from "./types";

export type Page = "now" | "collection" | "settings";

/** What the Collection shows on its right. */
export type Shelf =
  | { kind: "work"; name: string }
  | { kind: "favourites" }
  | { kind: "history" }
  | { kind: "banned" }
  | { kind: "add"; query?: string }
  | { kind: "edit"; name: string };

const params = new URLSearchParams(location.search);

function firstShelf(): Shelf {
  const add = params.get("add");
  if (add !== null) return { kind: "add", query: add };
  const work = params.get("work");
  if (work) return { kind: "work", name: work };
  const shelf = params.get("shelf");
  if (shelf === "history" || shelf === "banned" || shelf === "favourites") return { kind: shelf };
  return { kind: "favourites" };
}

function firstPage(): Page {
  const page = params.get("page");
  if (page === "collection" || page === "settings") return page;
  return params.has("add") || params.has("work") || params.has("shelf") ? "collection" : "now";
}

export const app = $state({
  page: firstPage(),
  shelf: firstShelf(),
  view: null as View | null,
  info: null as AppInfo | null,
  update: null as Update | null,
});

export function go(page: Page, shelf?: Shelf) {
  app.page = page;
  if (shelf) app.shelf = shelf;
}
