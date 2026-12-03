import { describe, expect, it } from "vitest";
import { en } from "./en";
import { fr } from "./fr";
import { countdown, reason, when } from "./format";

/** Every key path, with the kind of value and, for functions, how many arguments they take. */
function shape(value: unknown, path = ""): string[] {
  if (typeof value === "function") return [`${path}: function/${value.length}`];
  if (value && typeof value === "object") {
    return Object.entries(value).flatMap(([k, v]) => shape(v, path ? `${path}.${k}` : k));
  }
  return [`${path}: ${typeof value}`];
}

describe("translations", () => {
  it("English has exactly the keys of French, the source", () => {
    expect(shape(en).sort()).toEqual(shape(fr).sort());
  });

  it("no text is left empty", () => {
    for (const messages of [fr, en]) {
      const strings = JSON.stringify(messages, (_k, v) => (typeof v === "function" ? undefined : v));
      expect(strings).not.toContain('""');
    }
  });

  it("counts follow each language's plural rules", () => {
    expect(fr.wallpapers(0)).toBe("0 fond");
    expect(fr.wallpapers(1)).toBe("1 fond");
    expect(fr.wallpapers(2)).toBe("2 fonds");
    expect(en.wallpapers(0)).toBe("0 wallpapers");
    expect(en.wallpapers(1)).toBe("1 wallpaper");
    expect(en.wallpapers(1377)).toBe("1,377 wallpapers");
  });

  it("the engine's reasons are translated, unknown ones kept as they are", () => {
    expect(reason(fr, "blocked tag 'bikini'")).toBe("Tag bloqué : bikini");
    expect(reason(en, "fewer than 5 favorites")).toBe("Fewer than 5 favourites on Wallhaven");
    expect(reason(fr, "screen shot")).toBe("Capture d'écran");
    expect(reason(en, "something new")).toBe("something new");
  });

  it("durations and dates read naturally", () => {
    expect(countdown(42_000)).toBe("42 s");
    expect(countdown(185_000)).toBe("3 min 05 s");
    const now = new Date(2026, 11, 3, 10, 0);
    expect(when("en", new Date(2026, 11, 4, 9, 30).toISOString(), now)).toMatch(/^tomorrow at /);
    expect(when("fr", new Date(2026, 11, 9, 9, 30).toISOString(), now)).toBe("le 9 décembre");
  });
});
