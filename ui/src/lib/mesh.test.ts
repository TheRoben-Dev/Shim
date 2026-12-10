import { describe, expect, it } from "vitest";
import { decodeMesh, encodeMesh, perfMeshJs } from "./mesh";

describe("SHM1 mesh format", () => {
  it("round-trips parts as views into one buffer", () => {
    const a = { id: 7, flags: 1, triangles: 1, positions: new Float32Array([0, 0, 0, 1, 0, 0, 0, 1, 0]), normals: new Float32Array([0, 0, 1, 0, 0, 1, 0, 0, 1]), features: new Uint32Array([4]) };
    const b = perfMeshJs(100);
    const parts = decodeMesh(encodeMesh([a, b]));
    expect(parts.map((p) => [p.id, p.flags, p.triangles])).toEqual([[7, 1, 1], [0, 0, b.triangles]]);
    expect(parts[0].features[0]).toBe(4);
    expect(Array.from(parts[0].positions)).toEqual(Array.from(a.positions));
    expect(parts[1].normals[2]).toBeCloseTo(b.normals[2]);
    expect(parts[0].positions.buffer).toBe(parts[1].normals.buffer);
  });

  it("refuses truncated or foreign data", () => {
    const buf = encodeMesh([perfMeshJs(10)]);
    expect(() => decodeMesh(buf.slice(0, buf.byteLength - 4))).toThrow(/truncated/);
    expect(() => decodeMesh(new ArrayBuffer(8))).toThrow(/not a Shim mesh/);
  });

  it("matches the Rust test part's triangle count", () => {
    // core::mesh::perf_mesh(200_000) gives 2 * rings * sides with the same rounding.
    const t = perfMeshJs(200_000).triangles;
    expect(t).toBeGreaterThanOrEqual(200_000);
    expect(t).toBeLessThan(201_000);
  });
});
