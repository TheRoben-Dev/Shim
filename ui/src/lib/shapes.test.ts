import { describe, expect, it } from "vitest";
import { hasPicture, pictureOf } from "./shapes";
import { TEMPLATES } from "./templates";

describe("shape pictures", () => {
  it("has one for every template", () => {
    for (const t of TEMPLATES) expect(hasPicture(t.name), t.name).toBe(true);
  });
  it("draws finite outlines", () => {
    for (const k of ["box", "sphere", "hole", "text", "mesh", "shape"]) {
      const p = pictureOf(k);
      expect(p.viewBox + p.faces.map((f) => f.d).join()).not.toMatch(/NaN|undefined|Infinity/);
    }
  });
});
