import { describe, expect, it } from "vitest";
import { TEMPLATES, fieldValue, withField } from "./templates";

describe("templates", () => {
  it("every field reads a value from its default part", () => {
    for (const t of TEMPLATES) {
      const p = t.make("normal");
      for (const f of t.fields) expect(fieldValue(p, f), `${t.name}.${f.key}`).not.toBeUndefined();
    }
  });
  it("edits one size axis without touching the others", () => {
    const t = TEMPLATES.find((x) => x.name === "boxLid")!;
    const p = withField(t.make("normal"), t.fields[1], 55);
    expect(p).toMatchObject({ size: [60, 55, 30] });
  });
});
