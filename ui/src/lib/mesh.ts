/**
 * The `SHM2` mesh wire format (see core/src/mesh.rs `encode`):
 * "SHM2", u32 part count, per part u32 id + u32 triangle count + u32 flags,
 * then all positions, then all normals (f32, 9 per triangle), then one u32
 * feature id per triangle. Parts become views into the one buffer; nothing
 * is copied.
 */

export const BODY = 0;
export const TOOL = 1;

export interface Part {
  /** Body index, or the feature id for a tool. */
  id: number;
  /** BODY or TOOL (a cut/intersect shape, shown as a ghost). */
  flags: number;
  triangles: number;
  positions: Float32Array;
  normals: Float32Array;
  /** Per triangle: the feature that made it. */
  features: Uint32Array;
}

export function decodeMesh(buf: ArrayBuffer): Part[] {
  const head = new DataView(buf);
  const magic = String.fromCharCode(head.getUint8(0), head.getUint8(1), head.getUint8(2), head.getUint8(3));
  if (magic !== "SHM2") throw new Error(`not a Shim mesh (${magic})`);
  const count = head.getUint32(4, true);
  const table: { id: number; triangles: number; flags: number }[] = [];
  for (let i = 0; i < count; i++) {
    const o = 8 + i * 12;
    table.push({ id: head.getUint32(o, true), triangles: head.getUint32(o + 4, true), flags: head.getUint32(o + 8, true) });
  }
  const tris = table.reduce((n, p) => n + p.triangles, 0);
  const posStart = 8 + count * 12;
  const normStart = posStart + tris * 36;
  const idStart = normStart + tris * 36;
  if (idStart + tris * 4 !== buf.byteLength) throw new Error("mesh data is truncated");
  let t = 0;
  return table.map(({ id, triangles, flags }) => {
    const part = {
      id,
      flags,
      triangles,
      positions: new Float32Array(buf, posStart + t * 36, triangles * 9),
      normals: new Float32Array(buf, normStart + t * 36, triangles * 9),
      features: new Uint32Array(buf, idStart + t * 4, triangles),
    };
    t += triangles;
    return part;
  });
}

/** Same layout, built in JS: the browser preview's backend and the tests use it. */
export function encodeMesh(parts: Part[]): ArrayBuffer {
  const tris = parts.reduce((n, p) => n + p.triangles, 0);
  const buf = new ArrayBuffer(8 + parts.length * 12 + tris * 76);
  const v = new DataView(buf);
  "SHM2".split("").forEach((c, i) => v.setUint8(i, c.charCodeAt(0)));
  v.setUint32(4, parts.length, true);
  parts.forEach((p, i) => {
    v.setUint32(8 + i * 12, p.id, true);
    v.setUint32(12 + i * 12, p.triangles, true);
    v.setUint32(16 + i * 12, p.flags, true);
  });
  const posStart = 8 + parts.length * 12;
  const pos = new Float32Array(buf, posStart, tris * 9);
  const nor = new Float32Array(buf, posStart + tris * 36, tris * 9);
  const ids = new Uint32Array(buf, posStart + tris * 72, tris);
  let t = 0;
  for (const p of parts) {
    pos.set(p.positions, t * 9);
    nor.set(p.normals, t * 9);
    ids.set(p.features.length === p.triangles ? p.features : new Uint32Array(p.triangles).fill(p.id), t);
    t += p.triangles;
  }
  return buf;
}

/**
 * The performance-test torus, same shape as core's `perf_mesh`, for running
 * the test in a plain browser (a baseline to compare the webview against).
 */
export function perfMeshJs(target: number): Part {
  const quads = Math.ceil(Math.max(target, 8) / 2);
  const sides = Math.max(2, Math.round(Math.sqrt((quads * 5) / 8)));
  const rings = Math.ceil(quads / sides);
  const big = 55;
  const small = 22;
  const point = (i: number, j: number): [number, number, number] => {
    const u = (2 * Math.PI * (i % rings)) / rings;
    const v = (2 * Math.PI * (j % sides)) / sides;
    const bump = 1 + 0.06 * Math.sin(7 * u) * Math.cos(5 * v) + 0.02 * Math.sin(31 * u + 17 * v);
    const rr = small * bump;
    return [(big + rr * Math.cos(v)) * Math.cos(u) + 90, (big + rr * Math.cos(v)) * Math.sin(u) + 90, rr * Math.sin(v) + small * 1.1];
  };
  const triangles = rings * sides * 2;
  const positions = new Float32Array(triangles * 9);
  const normals = new Float32Array(triangles * 9);
  let o = 0;
  const tri = (a: number[], b: number[], c: number[]) => {
    const ux = b[0] - a[0], uy = b[1] - a[1], uz = b[2] - a[2];
    const vx = c[0] - a[0], vy = c[1] - a[1], vz = c[2] - a[2];
    let nx = uy * vz - uz * vy, ny = uz * vx - ux * vz, nz = ux * vy - uy * vx;
    const l = Math.hypot(nx, ny, nz) || 1;
    nx /= l; ny /= l; nz /= l;
    for (const p of [a, b, c]) {
      positions.set(p, o);
      normals[o] = nx; normals[o + 1] = ny; normals[o + 2] = nz;
      o += 3;
    }
  };
  for (let i = 0; i < rings; i++) {
    for (let j = 0; j < sides; j++) {
      const a = point(i, j), b = point(i + 1, j), c = point(i + 1, j + 1), d = point(i, j + 1);
      tri(a, b, c);
      tri(a, c, d);
    }
  }
  return { id: 0, flags: BODY, triangles, positions, normals, features: new Uint32Array(triangles) };
}
