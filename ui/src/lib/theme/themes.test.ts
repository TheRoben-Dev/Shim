import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { contrastRatio } from "./contrast";
import { THEMES, THEME_IDS, TOKEN_KEYS, resolveTheme } from "./themes";

describe("themes", () => {
  it("tokens.css carries both themes for the first paint", () => {
    const [light, dark] = readFileSync("ui/src/styles/tokens.css", "utf8").split("@media (prefers-color-scheme: dark)");
    for (const [css, id] of [[light, "light"], [dark, "dark"]] as const) {
      for (const k of TOKEN_KEYS) {
        const m = new RegExp(`--${k}:\\s*(#[0-9A-Fa-f]{6});`).exec(css);
        expect(m?.[1]?.toUpperCase(), `${id} ${k}`).toBe(THEMES[id].tokens[k].toUpperCase());
      }
    }
  });

  it("follows the system unless a theme is chosen", () => {
    expect(resolveTheme("auto", true)).toBe("dark");
    expect(resolveTheme("auto", false)).toBe("light");
    expect(resolveTheme("light", true)).toBe("light");
    // Themes older builds saved.
    expect(resolveTheme("nightgrid", true)).toBe("dark");
    expect(resolveTheme("shim", false)).toBe("light");
  });

  for (const id of THEME_IDS) {
    const t = THEMES[id].tokens;
    it(`${id}: text is readable`, () => {
      for (const k of TOKEN_KEYS) expect(t[k], k).toMatch(/^#[0-9A-F]{6}$/i);
      const surfaces = ["ground", "card", "sunk", "raised", "accent-soft"] as const;
      for (const bg of surfaces) {
        expect(contrastRatio(t.ink, t[bg]), `ink on ${bg}`).toBeGreaterThanOrEqual(7);
        expect(contrastRatio(t["ink-2"], t[bg]), `ink-2 on ${bg}`).toBeGreaterThanOrEqual(4.2);
      }
      for (const bg of ["card", "sunk"] as const) {
        expect(contrastRatio(t["ink-2"], t[bg]), `ink-2 on ${bg}`).toBeGreaterThanOrEqual(4.5);
        for (const k of ["accent", "cut", "danger", "ok", "warn"] as const) {
          expect(contrastRatio(t[k], t[bg]), `${k} on ${bg}`).toBeGreaterThanOrEqual(4.5);
        }
      }
      expect(contrastRatio(t["on-accent"], t.accent)).toBeGreaterThanOrEqual(4.5);
      // The part's outline carries its shape where the fill is close to what's behind it.
      expect(contrastRatio(t["part-edge"], t.part)).toBeGreaterThanOrEqual(3);
      expect(Math.max(contrastRatio(t.part, t.ground), contrastRatio(t["part-edge"], t.ground))).toBeGreaterThanOrEqual(3);
    });
  }
});
