import { describe, expect, it } from "vitest";
import type { Topology, Vec3 } from "../api";
import { centreOf, contains, cornersOf, crossSection, faceAt, snapAlong, toggle, triangleDistanceSq, whole } from "./pick";

/** A 10 mm cube; faces 0/1 bottom/top, 2/3 front/back, 4/5 left/right. */
function cube(): Topology {
  const verts: Vec3[] = [0, 1, 2, 3, 4, 5, 6, 7].map((i) => [(i & 1) * 10, ((i >> 1) & 1) * 10, (i >> 2) * 10]);
  const quads = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
  const normals: Vec3[] = [[0, 0, -1], [0, 0, 1], [0, -1, 0], [0, 1, 0], [-1, 0, 0], [1, 0, 0]];
  const edges: Topology["edges"] = [];
  quads.forEach((q, f) =>
    q.forEach((a, i) => {
      const b = q[(i + 1) % 4];
      const g = quads.findIndex((r, j) => j !== f && r.includes(a) && r.includes(b));
      if (a < b) edges.push({ a, b, chain: edges.length, faces: [f, g], soft: false });
    }),
  );
  return {
    id: 1,
    verts,
    soft: verts.map(() => false),
    edges,
    faces: quads.map((q, i) => ({ triangles: [[q[0], q[1], q[2]], [q[0], q[2], q[3]]], verts: q, normal: normals[i], center: [0, 0, 0], patch: i })),
    locked: false,
  };
}

describe("picking", () => {
  it("measures distance to a triangle's inside, edges and corners", () => {
    const a: Vec3 = [0, 0, 0], b: Vec3 = [10, 0, 0], c: Vec3 = [0, 10, 0];
    expect(triangleDistanceSq([2, 2, 3], a, b, c)).toBeCloseTo(9);
    expect(triangleDistanceSq([5, -2, 0], a, b, c)).toBeCloseTo(4);
    expect(triangleDistanceSq([-3, -4, 0], a, b, c)).toBeCloseTo(25);
    expect(triangleDistanceSq([10, 10, 0], a, b, c)).toBeCloseTo(50);
  });

  it("names the face under a point, and nothing off the feature", () => {
    const t = cube();
    expect(faceAt(t, [5, 5, 10])).toBe(1);
    expect(faceAt(t, [10, 3, 3])).toBe(5);
    expect(faceAt(t, [5, 5, 14])).toBeNull();
  });

  it("knows which corners a selection moves", () => {
    const t = cube();
    expect(cornersOf(t, { id: 1, type: "face", items: [1] }).sort()).toEqual([4, 5, 6, 7]);
    expect(centreOf(t, { id: 1, type: "face", items: [1] })).toEqual([5, 5, 10]);
    const e = t.edges.findIndex((x) => x.a === 4 && x.b === 5);
    expect(cornersOf(t, { id: 1, type: "edge", items: [e] })).toEqual([4, 5]);
  });

  it("picks round things whole", () => {
    const t = cube();
    t.faces[2].patch = t.faces[4].patch = 2;
    expect(whole(t, "face", 4)).toEqual([2, 4]);
    expect(whole(t, "face", 0)).toEqual([0]);
  });

  it("shift-click toggles within one feature and type", () => {
    const a = { id: 1, type: "face" as const, items: [1] };
    const two = toggle(a, { ...a, items: [2] })!;
    expect(two.items).toEqual([1, 2]);
    expect(contains(two, a)).toBe(true);
    expect(toggle(two, a)!.items).toEqual([2]);
    expect(toggle(a, a)).toBeNull();
    expect(toggle(two, { id: 1, type: "edge", items: [0] })!.type).toBe("edge");
  });

  it("previews a loop cut and snaps it from the nearer end", () => {
    const s = crossSection(cube(), [3, 0, 0], [1, 0, 0]);
    expect(s.length).toBe(8 * 6);
    for (let i = 0; i < s.length; i += 3) expect(s[i]).toBeCloseTo(3);
    expect(snapAlong(25.5, 0.11, 1) * 25.5).toBeCloseTo(3);
    expect(snapAlong(25.5, 0.9, 1) * 25.5).toBeCloseTo(22.5);
    expect(snapAlong(10, 0.0, 1)).toBeGreaterThan(0);
  });
});
