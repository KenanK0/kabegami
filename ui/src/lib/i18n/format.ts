// Dates, sizes, durations and the engine's refusal reasons, in the window's language.

import type { Lang } from "../types";
import type { Messages } from "./fr";

/** 3 840 × 2 160 */
export function size(lang: Lang, width: number | null, height: number | null): string {
  if (width == null || height == null) return "";
  const n = new Intl.NumberFormat(lang);
  return `${n.format(width)} × ${n.format(height)}`;
}

/** 3 December 2026 */
export function longDate(lang: Lang, iso: string): string {
  const d = new Date(iso);
  return Number.isNaN(d.getTime()) ? iso : new Intl.DateTimeFormat(lang, { dateStyle: "long" }).format(d);
}

/** 14:05, or "3 Dec, 14:05" on another day. */
export function shortTime(lang: Lang, iso: string, today = new Date()): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  const sameDay = d.toDateString() === today.toDateString();
  const options: Intl.DateTimeFormatOptions = sameDay
    ? { timeStyle: "short" }
    : { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" };
  return new Intl.DateTimeFormat(lang, options).format(d);
}

/** "42 s", "3 min 05 s", "1 h 20 min". */
export function countdown(ms: number): string {
  const s = Math.max(0, Math.ceil(ms / 1000));
  if (s < 60) return `${s} s`;
  const m = Math.floor(s / 60);
  if (m < 60) return `${m} min ${String(s % 60).padStart(2, "0")} s`;
  return `${Math.floor(m / 60)} h ${String(m % 60).padStart(2, "0")} min`;
}

/** "today at 14:05", "tomorrow", "on 6 December": when the next download is due. */
export function when(lang: Lang, iso: string, now = new Date()): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  if (d.getTime() <= now.getTime()) return lang === "fr" ? "dès que possible" : "as soon as possible";
  const days = Math.round(
    (new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime() -
      new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime()) /
      86_400_000,
  );
  const time = new Intl.DateTimeFormat(lang, { timeStyle: "short" }).format(d);
  if (days === 0) return lang === "fr" ? `aujourd'hui à ${time}` : `today at ${time}`;
  if (days === 1) return lang === "fr" ? `demain à ${time}` : `tomorrow at ${time}`;
  const date = new Intl.DateTimeFormat(lang, { day: "numeric", month: "long" }).format(d);
  return lang === "fr" ? `le ${date}` : `on ${date}`;
}

/** An engine reason (English, e.g. `blocked tag 'bikini'`) in the window's words. */
export function reason(t: Messages, text: string): string {
  const r = t.reason;
  let m: RegExpExecArray | null;
  if ((m = /^fewer than (\d+) favorites$/.exec(text))) return r.fewerFavourites(m[1]);
  if ((m = /^blocked tag '(.+)'$/.exec(text))) return r.blockedTag(m[1]);
  if (text === "upscaled") return r.upscaled;
  if (text === "screen shot") return r.screenshot;
  if (text === "missing the work's tag") return r.missingTag;
  if (text === "no longer on Wallhaven") return r.gone;
  if (text.startsWith("too small")) return r.tooSmall;
  if (text.startsWith("wrong aspect ratio")) return r.wrongRatio;
  if (text.startsWith("not a valid image")) return r.unreadable;
  if (text === "download kept failing") return r.failing;
  return text;
}

/** The reason the user gave for a ban, in the window's words when it is one of the offered ones. */
export function banReason(t: Messages, why: string | null): string {
  if (!why) return t.noReason;
  return t.banReasons[why] ?? why;
}

/** Whether the id is that of a picture of the user's own folders. */
export function isLocal(id: string): boolean {
  return /^local[0-9a-f]{32}$/.test(id);
}

/** Wallhaven's own small picture of a wallpaper, for ones not in the collection. */
export function wallhavenThumb(id: string): string {
  return `https://th.wallhaven.cc/small/${id.slice(0, 2)}/${id}.jpg`;
}
