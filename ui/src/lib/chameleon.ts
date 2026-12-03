// "Chameleon": the window's colours come from the wallpaper on the main screen. The wallpaper
// gives a hue and a measured amount of chroma; the lightness of each token is fixed by the design
// (docs/DESIGN.md), then pushed until every text meets WCAG AA (4.5:1) on what it sits on.
//
// Colours are worked out in OKLCH (perceptual) and checked with WCAG's sRGB luminance.

export interface Swatch {
  dominant: string;
  vivid: string;
  light: boolean;
}

export type Mode = "dark" | "light";

export interface Tokens {
  ground: string;
  raised: string;
  line: string;
  ink: string;
  inkSoft: string;
  accent: string;
  onAccent: string;
}

/** WCAG AA for normal text. */
export const AA = 4.5;

/** With no wallpaper yet: a cool, neutral grey. */
const FALLBACK_HUE = 250;
const FALLBACK: Swatch = { dominant: "#3b3f47", vivid: "#8a9bb8", light: false };

interface Lch {
  l: number;
  c: number;
  h: number;
}

// -- colour maths (Björn Ottosson's OKLab) ------------------------------------------------------

function parseHex(hex: string): [number, number, number] | null {
  const m = /^#?([0-9a-f]{6}|[0-9a-f]{3})$/i.exec(hex.trim());
  if (!m) return null;
  let h = m[1];
  if (h.length === 3) h = [...h].map((c) => c + c).join("");
  return [0, 2, 4].map((i) => parseInt(h.slice(i, i + 2), 16) / 255) as [number, number, number];
}

const toLinear = (v: number) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
const fromLinear = (v: number) => (v <= 0.0031308 ? 12.92 * v : 1.055 * v ** (1 / 2.4) - 0.055);

function linearToOklab([r, g, b]: number[]): [number, number, number] {
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  return [
    0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s,
    1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
    0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s,
  ];
}

function oklabToLinear([L, a, b]: number[]): [number, number, number] {
  const l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3;
  const m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3;
  const s = (L - 0.0894841775 * a - 1.291485548 * b) ** 3;
  return [
    4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
    -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
    -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s,
  ];
}

function hexToLab(hex: string): [number, number, number] | null {
  const rgb = parseHex(hex);
  return rgb ? linearToOklab(rgb.map(toLinear)) : null;
}

function labToLch([l, a, b]: number[]): Lch {
  const c = Math.hypot(a, b);
  const h = (Math.atan2(b, a) * 180) / Math.PI;
  return { l, c, h: h < 0 ? h + 360 : h };
}

const inGamut = (rgb: number[]) => rgb.every((v) => v >= -1e-4 && v <= 1 + 1e-4);

/** The colour in linear sRGB, its chroma lowered until it fits the screen's gamut. */
function lchToLinear({ l, c, h }: Lch): [number, number, number] {
  const rad = (h * Math.PI) / 180;
  let chroma = c;
  for (;;) {
    const rgb = oklabToLinear([l, chroma * Math.cos(rad), chroma * Math.sin(rad)]);
    if (inGamut(rgb) || chroma <= 0) return rgb.map((v) => Math.min(1, Math.max(0, v))) as [number, number, number];
    chroma = Math.max(0, chroma - 0.005);
  }
}

function toHex(lch: Lch): string {
  return (
    "#" +
    lchToLinear(lch)
      .map((v) => Math.round(fromLinear(v) * 255).toString(16).padStart(2, "0"))
      .join("")
  );
}

/** WCAG relative luminance of a `#rrggbb` colour. */
export function luminance(hex: string): number {
  const rgb = parseHex(hex);
  if (!rgb) return 0;
  const [r, g, b] = rgb.map(toLinear);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** WCAG contrast ratio, from 1 to 21. */
export function contrast(a: string, b: string): number {
  const [x, y] = [luminance(a), luminance(b)].sort((p, q) => q - p);
  return (x + 0.05) / (y + 0.05);
}

// -- tokens ---------------------------------------------------------------------------------------

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

/**
 * `fg` with its lightness moved (up on dark grounds, down on light ones) until it reaches `min`
 * contrast against `bg`.
 */
function readable(fg: Lch, bg: string, min: number, up: boolean): string {
  let colour = { ...fg };
  for (let i = 0; i < 100; i++) {
    const hex = toHex(colour);
    if (contrast(hex, bg) >= min) return hex;
    colour = { ...colour, l: clamp(colour.l + (up ? 0.01 : -0.01), 0, 1) };
  }
  return up ? "#ffffff" : "#000000";
}

/** The window's colours for a wallpaper (or none), in the system's light or dark mode. */
export function tokens(swatch: Swatch | null, mode: Mode): Tokens {
  const s = swatch ?? FALLBACK;
  const dominant = hexToLab(s.dominant) ?? hexToLab(FALLBACK.dominant)!;
  const vivid = hexToLab(s.vivid) ?? hexToLab(FALLBACK.vivid)!;
  // Mostly the dominant colour, warmed by a little of the vivid one, like the palette.
  const base = labToLch(dominant.map((v, i) => v * 0.78 + vivid[i] * 0.22));
  const accentFrom = labToLch(vivid);
  // A grey picture has no real hue: keep it neutral, and give the accent the fallback hue.
  const hue = base.c < 0.012 ? FALLBACK_HUE : base.h;
  const accentHue = accentFrom.c < 0.02 ? hue : accentFrom.h;
  const neutral = (l: number, cMax: number): Lch => ({ l, c: Math.min(base.c, cMax), h: hue });

  if (mode === "dark") {
    const ground = toHex(neutral(0.19, 0.035));
    const raised = toHex(neutral(0.23, 0.035));
    const line = toHex(neutral(0.31, 0.03));
    const ink = readable(neutral(0.95, 0.012), raised, AA, true);
    const inkSoft = readable(neutral(0.76, 0.03), raised, AA, true);
    const accent = readable({ l: 0.8, c: clamp(accentFrom.c, 0.06, 0.16), h: accentHue }, raised, AA, true);
    const onAccent = readable({ l: 0.2, c: 0.03, h: accentHue }, accent, AA, false);
    return { ground, raised, line, ink, inkSoft, accent, onAccent };
  }
  const ground = toHex(neutral(0.975, 0.015));
  const raised = toHex(neutral(0.94, 0.02));
  const line = toHex(neutral(0.86, 0.025));
  const ink = readable(neutral(0.2, 0.03), raised, AA, false);
  const inkSoft = readable(neutral(0.42, 0.04), raised, AA, false);
  const accent = readable({ l: 0.5, c: clamp(accentFrom.c, 0.08, 0.17), h: accentHue }, raised, AA, false);
  const onAccent = readable({ l: 0.98, c: 0.01, h: accentHue }, accent, AA, true);
  return { ground, raised, line, ink, inkSoft, accent, onAccent };
}

/** The tokens as CSS custom properties: `--ground`, `--ink-soft`… */
export function cssVariables(t: Tokens): Record<string, string> {
  return Object.fromEntries(
    Object.entries(t).map(([k, v]) => ["--" + k.replace(/[A-Z]/g, (c) => "-" + c.toLowerCase()), v]),
  );
}
