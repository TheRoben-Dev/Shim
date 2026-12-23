/**
 * Finding and naming parts of a feature (faces, edges, corners) for edit
 * mode: plain geometry on the topology the core sends, no three.js scene.
 */
import type { TopoEdge, Topology, Vec3 } from "../api";

/** `hole` is the wall of a screw hole, which only has a diameter. */
export type ElementType = "face" | "edge" | "corner" | "hole";

/** Something picked on a feature. `items` index its faces, edges or corners. */
export interface Selection {
  id: number;
  type: ElementType;
  items: number[];
}

export const sub = (a: Vec3, b: Vec3): Vec3 => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
export const add = (a: Vec3, b: Vec3): Vec3 => [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
export const mul = (a: Vec3, s: number): Vec3 => [a[0] * s, a[1] * s, a[2] * s];
export const dot = (a: Vec3, b: Vec3) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
export const len = (a: Vec3) => Math.hypot(a[0], a[1], a[2]);
export const unit = (a: Vec3): Vec3 => {
  const l = len(a);
  return l > 1e-12 ? mul(a, 1 / l) : [0, 0, 0];
};

/** Squared distance from a point to a triangle (Ericson, Real-Time Collision Detection 5.1.5). */
export function triangleDistanceSq(p: Vec3, a: Vec3, b: Vec3, c: Vec3): number {
  const ab = sub(b, a), ac = sub(c, a), ap = sub(p, a);
  const d1 = dot(ab, ap), d2 = dot(ac, ap);
  const to = (q: Vec3) => {
    const d = sub(p, q);
    return dot(d, d);
  };
  if (d1 <= 0 && d2 <= 0) return to(a);
  const bp = sub(p, b);
  const d3 = dot(ab, bp), d4 = dot(ac, bp);
  if (d3 >= 0 && d4 <= d3) return to(b);
  const vc = d1 * d4 - d3 * d2;
  if (vc <= 0 && d1 >= 0 && d3 <= 0) return to(add(a, mul(ab, d1 / (d1 - d3))));
  const cp = sub(p, c);
  const d5 = dot(ab, cp), d6 = dot(ac, cp);
  if (d6 >= 0 && d5 <= d6) return to(c);
  const vb = d5 * d2 - d1 * d6;
  if (vb <= 0 && d2 >= 0 && d6 <= 0) return to(add(a, mul(ac, d2 / (d2 - d6))));
  const va = d3 * d6 - d5 * d4;
  if (va <= 0 && d4 - d3 >= 0 && d5 - d6 >= 0) return to(add(b, mul(sub(c, b), (d4 - d3) / (d4 - d3 + d5 - d6))));
  const k = 1 / (va + vb + vc);
  return to(add(a, add(mul(ab, vb * k), mul(ac, vc * k))));
}

/** The feature's face at a point on its surface, or null when none is within `tol` mm. */
export function faceAt(t: Topology, p: Vec3, tol = 0.05): number | null {
  let best: number | null = null;
  let d = tol * tol;
  t.faces.forEach((f, i) => {
    for (const [a, b, c] of f.triangles) {
      const q = triangleDistanceSq(p, t.verts[a], t.verts[b], t.verts[c]);
      if (q < d) {
        d = q;
        best = i;
      }
    }
  });
  return best;
}

/** Everything that is picked together with an item: a cylinder's wall, a whole rim. */
export function whole(t: Topology, type: ElementType, item: number): number[] {
  if (type === "face") {
    const p = t.faces[item].patch;
    return t.faces.flatMap((f, i) => (f.patch === p ? [i] : []));
  }
  if (type === "edge") {
    const c = t.edges[item].chain;
    return t.edges.flatMap((e, i) => (e.chain === c ? [i] : []));
  }
  return [item];
}

/** Corners a selection moves. */
export function cornersOf(t: Topology, s: Selection): number[] {
  const out = new Set<number>();
  for (const i of s.items) {
    if (s.type === "corner") out.add(i);
    else if (s.type === "edge") {
      const e = t.edges[i];
      if (e) out.add(e.a).add(e.b);
    } else t.faces[i]?.verts.forEach((v) => out.add(v));
  }
  return [...out].filter((v) => v < t.verts.length);
}

export function centreOf(t: Topology, s: Selection): Vec3 {
  const vs = cornersOf(t, s);
  return mul(vs.reduce<Vec3>((a, v) => add(a, t.verts[v]), [0, 0, 0]), 1 / Math.max(1, vs.length));
}

export const edgePair = (e: TopoEdge): [number, number] => [e.a, e.b];

/** Shift-click: adds what isn't there, removes what is. Another feature or type starts over. */
export function toggle(current: Selection | null, picked: Selection): Selection | null {
  if (!current || current.id !== picked.id || current.type !== picked.type) return picked;
  const has = new Set(current.items);
  const all = picked.items.every((i) => has.has(i));
  for (const i of picked.items) all ? has.delete(i) : has.add(i);
  return has.size ? { ...current, items: [...has] } : null;
}

export function contains(s: Selection | null, picked: Selection): boolean {
  return !!s && s.id === picked.id && s.type === picked.type && picked.items.every((i) => s.items.includes(i));
}

/** Where a plane through `p` square to `n` crosses the feature: line segments, end to end. */
export function crossSection(t: Topology, p: Vec3, n: Vec3): number[] {
  const side = t.verts.map((v) => dot(sub(v, p), n));
  const out: number[] = [];
  for (const f of t.faces) {
    for (const tri of f.triangles) {
      const hits: Vec3[] = [];
      for (let k = 0; k < 3; k++) {
        const a = tri[k], b = tri[(k + 1) % 3];
        if (side[a] < 0 !== side[b] < 0) hits.push(add(t.verts[a], mul(sub(t.verts[b], t.verts[a]), side[a] / (side[a] - side[b]))));
      }
      if (hits.length === 2) out.push(...hits[0], ...hits[1]);
    }
  }
  return out;
}

/** Position 0–1 along an edge, moved so that it is a whole number of steps from the nearer end. */
export function snapAlong(length: number, at: number, step: number): number {
  const margin = Math.min(0.05, length / 4);
  let d = at * length;
  if (step > 0) d = d <= length / 2 ? Math.round(d / step) * step : length - Math.round((length - d) / step) * step;
  if (d < margin || d > length - margin) d = Math.min(length - margin, Math.max(margin, at * length));
  return d / length;
}

export function snap(v: number, step: number): number {
  const r = step > 0 ? Math.round(v / step) * step : Math.round(v * 100) / 100;
  return Math.round(r * 1000) / 1000;
}
