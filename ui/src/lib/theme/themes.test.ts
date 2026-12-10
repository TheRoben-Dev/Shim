import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { contrastRatio } from "./contrast";
import { THEMES, THEME_IDS, TOKEN_KEYS } from "./themes";

describe("themes", () => {
  it("tokens.css carries the SHIM values for the first paint", () => {
    const css = readFileSync("ui/src/styles/tokens.css", "utf8");
    for (const k of TOKEN_KEYS) {
      const m = new RegExp(`--${k}:\\s*(#[0-9A-Fa-f]{6});`).exec(css);
      expect(m?.[1]?.toUpperCase(), k).toBe(THEMES.shim.tokens[k].toUpperCase());
    }
  });

  for (const id of THEME_IDS) {
    const t = THEMES[id].tokens;
    it(`${id}: every slot is set and text is readable`, () => {
      for (const k of TOKEN_KEYS) expect(t[k], k).toMatch(/^#[0-9A-F]{6}$/i);
      for (const bg of [t["bg-0"], t["bg-1"], t["bg-2"]]) {
        expect(contrastRatio(t["text-0"], bg)).toBeGreaterThanOrEqual(7);
        expect(contrastRatio(t["text-1"], bg)).toBeGreaterThanOrEqual(4.5);
      }
      // Signal colours are read as text on the two main surfaces (Nightgrid's rule).
      for (const bg of [t["bg-0"], t["bg-1"]]) {
        for (const c of [t.magenta, t.danger, t.ok, t.warn, t.cyan]) {
          expect(contrastRatio(c, bg)).toBeGreaterThanOrEqual(4.5);
        }
      }
      expect(contrastRatio(t["on-accent"], t.accent)).toBeGreaterThanOrEqual(4.5);
      // The part has to stand off the viewport background.
      expect(contrastRatio(t.part, t["bg-0"])).toBeGreaterThanOrEqual(7);
    });
  }
});
