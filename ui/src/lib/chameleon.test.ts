import { describe, expect, it } from "vitest";
import { AA, contrast, cssVariables, tokens, type Mode, type Swatch } from "./chameleon";

// Pictures at the edges of what a wallpaper can be.
const extremes: Record<string, Swatch | null> = {
  none: null,
  white: { dominant: "#ffffff", vivid: "#ffffff", light: true },
  black: { dominant: "#000000", vivid: "#000000", light: false },
  grey: { dominant: "#808080", vivid: "#909090", light: false },
  red: { dominant: "#ff0000", vivid: "#ff0000", light: false },
  yellow: { dominant: "#ffff00", vivid: "#ffff00", light: true },
  blue: { dominant: "#0000ff", vivid: "#0000ff", light: false },
  green: { dominant: "#00ff00", vivid: "#00ff00", light: true },
  cyan: { dominant: "#00ffff", vivid: "#ff00ff", light: true },
  night: { dominant: "#0b1020", vivid: "#3050ff", light: false },
  sakura: { dominant: "#f4d6e0", vivid: "#e0457b", light: true },
  forest: { dominant: "#1f3a24", vivid: "#9ccc3a", light: false },
};

const modes: Mode[] = ["dark", "light"];

describe("chameleon", () => {
  for (const [name, swatch] of Object.entries(extremes)) {
    for (const mode of modes) {
      it(`keeps every text readable on a ${name} wallpaper in ${mode} mode`, () => {
        const t = tokens(swatch, mode);
        for (const bg of [t.ground, t.raised]) {
          expect(contrast(t.ink, bg)).toBeGreaterThanOrEqual(AA);
          expect(contrast(t.inkSoft, bg)).toBeGreaterThanOrEqual(AA);
          expect(contrast(t.accent, bg)).toBeGreaterThanOrEqual(AA);
        }
        expect(contrast(t.onAccent, t.accent)).toBeGreaterThanOrEqual(AA);
      });
    }
  }

  it("stays quiet: the ground is barely tinted, even by a saturated picture", () => {
    const t = tokens(extremes.red, "dark");
    const [r, g, b] = [1, 3, 5].map((i) => parseInt(t.ground.slice(i, i + 2), 16));
    expect(Math.max(r, g, b) - Math.min(r, g, b)).toBeLessThan(24);
  });

  it("takes the hue of the picture", () => {
    const warm = tokens(extremes.sakura, "light");
    const cold = tokens(extremes.night, "light");
    expect(warm.accent).not.toBe(cold.accent);
  });

  it("gives CSS variables in kebab case", () => {
    const vars = cssVariables(tokens(null, "dark"));
    expect(Object.keys(vars)).toEqual([
      "--ground",
      "--raised",
      "--line",
      "--ink",
      "--ink-soft",
      "--accent",
      "--on-accent",
    ]);
    expect(Object.values(vars).every((v) => /^#[0-9a-f]{6}$/.test(v))).toBe(true);
  });
});
