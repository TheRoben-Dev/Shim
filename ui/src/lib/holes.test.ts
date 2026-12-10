import { describe, expect, it } from "vitest";
import { SCREWS, holeFor, screwOf } from "./holes";

describe("hole presets", () => {
  const m3 = SCREWS.find((s) => s.name === "M3")!;
  it("adds the fit allowance on both sides", () => {
    const k = holeFor(m3, "counterbore", "normal");
    expect(k).toMatchObject({ type: "hole", diameter: 3.6, through: true, head: { type: "counterbore", diameter: 6.1, depth: 3.2 } });
  });
  it("recognises the screw a hole was sized for", () => {
    const k = holeFor(m3, "plain", "loose");
    if (k.type !== "hole") throw new Error();
    expect(screwOf(k, "loose")?.name).toBe("M3");
    expect(screwOf(k, "tight")).toBeNull();
  });
  it("keeps depth and through when resizing", () => {
    const base = holeFor(m3, "plain", "normal");
    if (base.type !== "hole") throw new Error();
    const k = holeFor(SCREWS[4], "nutTrap", "tight", { ...base, through: false, depth: 7 });
    expect(k).toMatchObject({ depth: 7, through: false, head: { type: "nutTrap", acrossFlats: 8.15 } });
  });
});
