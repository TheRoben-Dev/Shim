/**
 * Edit mode on top of the viewport: highlights the face, edge or corner under
 * the pointer, turns drags into millimetres along a guide the active tool
 * chooses, and shows the move/turn/scale gizmo (also for whole shapes).
 *
 * It only reports what the pointer does; stores/edit.svelte.ts decides what
 * that means for the document.
 */
import {
  BufferAttribute,
  BufferGeometry,
  Color,
  DoubleSide,
  Group,
  Mesh,
  MeshBasicMaterial,
  Object3D,
  Plane,
  Points,
  PointsMaterial,
  Quaternion,
  Vector2,
  Vector3,
} from "three";
import { TransformControls } from "three/addons/controls/TransformControls.js";
import { LineMaterial } from "three/addons/lines/LineMaterial.js";
import { LineSegments2 } from "three/addons/lines/LineSegments2.js";
import { LineSegmentsGeometry } from "three/addons/lines/LineSegmentsGeometry.js";
import type { Topology, Vec3 } from "../api";
import { crossSection, dot, faceAt, sub, triangleDistanceSq, whole, type ElementType, type Selection } from "./pick";
import type { Viewport } from "./viewport";

export type Filter = "any" | "face" | "edge" | "corner";

export interface Pick {
  sel: Selection;
  /** On the surface (or edge, or corner) where the pointer is. */
  point: Vec3;
  /** Outward normal of the surface there. */
  normal: Vec3;
}

/** How a drag is measured. */
export type Guide =
  /** Millimetres along a line. */
  | { type: "axis"; axis: Vec3 }
  /** A move within a plane. */
  | { type: "plane"; normal: Vec3 }
  /** Millimetres the pointer has moved on screen, in any direction. */
  | { type: "screen" }
  /** Millimetres closer to a point. */
  | { type: "inward"; centre: Vec3; normal: Vec3 }
  /** Position 0–1 along an edge. */
  | { type: "slide"; a: Vec3; b: Vec3 };

export interface EditorEvents {
  /** A click; null when it was on nothing. */
  click(pick: Pick | null, add: boolean): void;
  doubleClick(pick: Pick | null, clientX: number, clientY: number): void;
  /** A drag began on something: how to measure it, or null to orbit instead. */
  guide(pick: Pick): Guide | null;
  start(pick: Pick, add: boolean): void;
  move(value: Vec3 | number, free: boolean): void;
  end(): void;
  gizmoStart(): void;
  gizmoMove(change: GizmoChange, free: boolean): void;
  gizmoEnd(): void;
}

export type GizmoMode = "translate" | "rotate" | "scale";
export type GizmoChange =
  | { type: "translate"; delta: Vec3 }
  | { type: "rotate"; axis: Vec3; degrees: number }
  | { type: "scale"; scale: Vec3 };

const CORNER_PX = 13;
const EDGE_PX = 9;
/** Tools that only work on edges take the closest one from further away. */
const EDGE_ONLY_PX = 40;
const DRAG_PX = 3;
const TURN_STEP = Math.PI / 12;

interface Drag {
  guide: Guide;
  from: Vector3;
  start: Vector2;
  /** Millimetres per pixel where it began. */
  mm: number;
}

const v3 = (p: Vec3) => new Vector3(p[0], p[1], p[2]);
const arr = (v: Vector3): Vec3 => [v.x, v.y, v.z];

export class Editor {
  readonly gizmo: TransformControls;
  /** What can be picked right now. */
  filter: Filter = "any";
  /** Show where a cut would go instead of highlighting the edge alone. */
  cutPreview: ((pick: Pick) => { at: Vec3; along: Vec3 }) | null = null;

  #on = false;
  #topo = new Map<number, Topology>();
  #active: number | null = null;
  #cuts = new Set<number>();
  #selection: Selection | null = null;
  #hover: Pick | null = null;
  #layers = { cage: new Group(), selection: new Group(), hover: new Group(), preview: new Group() };
  #dummy = new Object3D();
  #gizmoFrom: { position: Vector3; quaternion: Quaternion; pointer: Vector2 } | null = null;
  #pointer = new Vector2();
  #down: { pick: Pick | null; x: number; y: number; pointer: number; alt: boolean } | null = null;
  #drag: Drag | null = null;
  #moveQueued: PointerEvent | null = null;
  #frame = 0;
  #host: HTMLElement;

  constructor(
    readonly vp: Viewport,
    readonly events: EditorEvents,
  ) {
    for (const g of Object.values(this.#layers)) vp.scene.add(g);
    vp.scene.add(this.#dummy);
    this.gizmo = new TransformControls(vp.camera, vp.canvas);
    this.gizmo.setSize(0.85);
    this.gizmo.rotationSnap = TURN_STEP;
    this.#trimGizmo();
    vp.scene.add(this.gizmo.getHelper());
    this.gizmo.addEventListener("change", () => vp.requestRender());
    this.gizmo.addEventListener("dragging-changed", (e) => {
      vp.controls.enabled = !e.value;
      if (e.value) {
        this.#gizmoFrom = { position: this.#dummy.position.clone(), quaternion: this.#dummy.quaternion.clone(), pointer: this.#pointer.clone() };
        this.events.gizmoStart();
      } else {
        this.#gizmoFrom = null;
        this.#dummy.scale.setScalar(1);
        this.events.gizmoEnd();
      }
    });
    this.gizmo.addEventListener("objectChange", this.#gizmoMoved);
    vp.busy = () => this.gizmo.dragging || (this.gizmo.object !== undefined && this.gizmo.axis !== null);

    this.#host = vp.canvas.parentElement ?? vp.canvas;
    // Before OrbitControls and the gizmo see it.
    this.#host.addEventListener("pointerdown", this.#pointerDown, { capture: true });
    this.#host.addEventListener("pointermove", this.#pointerMove, { capture: true });
    vp.canvas.addEventListener("pointerup", this.#pointerUp);
    vp.canvas.addEventListener("pointercancel", this.#pointerUp);
    vp.canvas.addEventListener("pointerleave", this.#leave);
    vp.canvas.addEventListener("dblclick", this.#double);
  }

  /**
   * One handle per axis is enough: the ones pointing the other way lie across the part and catch
   * drags meant for its faces.
   */
  #trimGizmo() {
    const extra: Mesh[] = [];
    this.gizmo.getHelper().traverse((o) => {
      if (!(o instanceof Mesh) || !["X", "Y", "Z"].includes(o.name)) return;
      const g = o.geometry as BufferGeometry;
      g.computeBoundingBox();
      const c = g.boundingBox!.getCenter(new Vector3());
      if (c.x + c.y + c.z < -0.1) extra.push(o);
    });
    for (const o of extra) o.removeFromParent();
  }

  dispose() {
    this.#host.removeEventListener("pointerdown", this.#pointerDown, { capture: true });
    this.#host.removeEventListener("pointermove", this.#pointerMove, { capture: true });
    this.vp.canvas.removeEventListener("pointerup", this.#pointerUp);
    this.vp.canvas.removeEventListener("pointercancel", this.#pointerUp);
    this.vp.canvas.removeEventListener("pointerleave", this.#leave);
    this.vp.canvas.removeEventListener("dblclick", this.#double);
    cancelAnimationFrame(this.#frame);
    this.vp.busy = () => false;
    this.gizmo.detach();
    this.gizmo.dispose();
    this.vp.scene.remove(this.gizmo.getHelper(), this.#dummy, ...Object.values(this.#layers));
    for (const g of Object.values(this.#layers)) this.#clear(g);
  }

  // ---- state from the store ----------------------------------------------

  setEditing(on: boolean) {
    this.#on = on;
    this.vp.setEditing(on);
    if (!on) {
      this.#down = this.#drag = null;
      this.#setHover(null);
      for (const g of Object.values(this.#layers)) this.#clear(g);
    }
    this.redraw();
  }

  /** `active` is the selected feature; cuts are only pickable while selected (their ghost shows then). */
  setTopology(topo: Topology[], active: number | null, cuts: Set<number>) {
    this.#topo = new Map(topo.map((t) => [t.id, t]));
    this.#active = active;
    this.#cuts = cuts;
    // Whatever was under the pointer may have moved.
    if (!this.#drag) this.#hover = null;
    this.redraw();
  }

  setSelection(s: Selection | null) {
    this.#selection = s;
    this.redraw();
  }

  setGizmo(g: { mode: GizmoMode; at: Vec3; turn?: Quaternion } | null) {
    if (this.gizmo.dragging) return;
    if (!g) {
      if (this.gizmo.object) this.gizmo.detach();
      this.gizmo.axis = null;
      this.vp.requestRender();
      return;
    }
    this.#dummy.position.copy(v3(g.at));
    this.#dummy.quaternion.copy(g.turn ?? new Quaternion());
    this.#dummy.scale.setScalar(1);
    this.#dummy.updateMatrixWorld();
    this.gizmo.setMode(g.mode);
    this.gizmo.setSpace(g.mode === "scale" ? "local" : "world");
    // The middle square of the move gizmo would sit on top of the picked face and steal its drags.
    this.gizmo.showXY = this.gizmo.showYZ = this.gizmo.showXZ = g.mode !== "translate";
    this.gizmo.showE = g.mode !== "rotate";
    if (this.gizmo.object !== this.#dummy) this.gizmo.attach(this.#dummy);
    this.vp.requestRender();
  }

  /** Where the gizmo sits. */
  pivot(): Vec3 {
    return arr(this.#gizmoFrom?.position ?? this.#dummy.position);
  }

  // ---- picking -----------------------------------------------------------

  /** Whether a point of a feature is still on the part (a later cut may have taken it away). */
  #onSurface(p: Vec3): boolean {
    for (const { positions: q } of this.vp.bodies()) {
      for (let i = 0; i < q.length; i += 9) {
        let out = false;
        for (let k = 0; k < 3 && !out; k++) {
          const a = q[i + k], b = q[i + 3 + k], c = q[i + 6 + k];
          out = p[k] < Math.min(a, b, c) - 0.03 || p[k] > Math.max(a, b, c) + 0.03;
        }
        if (out) continue;
        const d = triangleDistanceSq(p, [q[i], q[i + 1], q[i + 2]], [q[i + 3], q[i + 4], q[i + 5]], [q[i + 6], q[i + 7], q[i + 8]]);
        if (d < 0.0009) return true;
      }
    }
    return false;
  }

  #visible(p: Vec3, id: number): boolean {
    return (this.#cuts.has(id) || this.#onSurface(p)) && !this.vp.hidden(v3(p));
  }

  /** `single`: one facet or segment of something round instead of all of it. */
  pickAt(x: number, y: number, single = false): Pick | null {
    const hit = this.vp.bodyAt(x, y);
    const at = new Vector2(x, y);
    const candidates = [...this.#topo.values()].filter((t) =>
      this.#cuts.has(t.id) ? t.id === this.#active : hit ? t.id === hit.feature || t.id === this.#active : true,
    );
    const normal: Vec3 = hit ? arr(hit.normal) : [0, 0, 1];
    const items = (t: Topology, type: ElementType, i: number) => (single ? [i] : whole(t, type, i));

    if (this.filter === "any" || this.filter === "corner") {
      const near: { t: Topology; i: number; d: number }[] = [];
      const reach = this.filter === "corner" ? CORNER_PX * 1.8 : CORNER_PX;
      for (const t of candidates) {
        t.verts.forEach((p, i) => {
          if (t.soft[i] && !single) return;
          const s = this.vp.toScreen(v3(p));
          const d = s ? s.distanceTo(at) : Infinity;
          if (d < reach) near.push({ t, i, d });
        });
      }
      near.sort((a, b) => a.d - b.d);
      for (const { t, i } of near.slice(0, 6)) {
        if (this.#visible(t.verts[i], t.id)) return { sel: { id: t.id, type: "corner", items: [i] }, point: t.verts[i], normal };
      }
      if (this.filter === "corner") return null;
    }

    if (this.filter === "any" || this.filter === "edge") {
      const near: { t: Topology; i: number; d: number; p: Vec3 }[] = [];
      const reach = this.filter === "edge" ? EDGE_ONLY_PX : EDGE_PX;
      for (const t of candidates) {
        const screen = t.verts.map((p) => this.vp.toScreen(v3(p)));
        t.edges.forEach((e, i) => {
          if (e.soft && !single) return;
          const a = screen[e.a], b = screen[e.b];
          if (!a || !b) return;
          const ab = b.clone().sub(a);
          const k = Math.min(1, Math.max(0, at.clone().sub(a).dot(ab) / Math.max(1e-6, ab.lengthSq())));
          const d = a.clone().addScaledVector(ab, k).distanceTo(at);
          if (d < reach) near.push({ t, i, d, p: this.#alongEdge(t, i, x, y) });
        });
      }
      near.sort((a, b) => a.d - b.d);
      for (const { t, i, p } of near.slice(0, 8)) {
        if (this.#visible(p, t.id)) return { sel: { id: t.id, type: "edge", items: items(t, "edge", i) }, point: p, normal };
      }
      if (this.filter === "edge") return null;
    }

    if (!hit) return null;
    const point = arr(hit.point);
    const t = this.#topo.get(hit.feature);
    if (!t) return hit.feature ? { sel: { id: hit.feature, type: "hole", items: [] }, point, normal } : null;
    const f = faceAt(t, point);
    return f === null ? null : { sel: { id: t.id, type: "face", items: items(t, "face", f) }, point, normal };
  }

  /** The point of an edge nearest the pointer's ray. */
  #alongEdge(t: Topology, i: number, x: number, y: number): Vec3 {
    const { a, b } = t.edges[i];
    const p = new Vector3();
    this.vp.rayAt(x, y).distanceSqToSegment(v3(t.verts[a]), v3(t.verts[b]), undefined, p);
    return arr(p);
  }

  // ---- pointer -----------------------------------------------------------

  #pointerDown = (e: PointerEvent) => {
    this.#pointer.set(e.clientX, e.clientY);
    if (e.target !== this.vp.canvas) return;
    (document.activeElement as HTMLElement | null)?.blur?.();
    if (!this.#on || e.button !== 0 || this.vp.busy()) return;
    const pick = this.pickAt(e.clientX, e.clientY, e.altKey);
    this.#setHover(pick);
    this.#down = { pick, x: e.clientX, y: e.clientY, pointer: e.pointerId, alt: e.altKey };
    // Alt always orbits, so there is a way to turn a part that fills the view.
    if (!pick || e.altKey) return;
    const guide = this.events.guide(pick);
    if (!guide) return;
    e.stopPropagation();
    this.vp.canvas.setPointerCapture(e.pointerId);
    const from = v3(pick.point);
    this.#drag = { guide, from, start: new Vector2(e.clientX, e.clientY), mm: this.vp.mmPerPixel(from) };
  };

  #dragging = false;

  #pointerMove = (e: PointerEvent) => {
    this.#pointer.set(e.clientX, e.clientY);
    this.gizmo.rotationSnap = e.shiftKey ? null : TURN_STEP;
    if (!this.#on || e.target !== this.vp.canvas) return;
    if (this.#drag && this.#down) {
      if (!this.#dragging) {
        if (this.#drag.start.distanceTo(new Vector2(e.clientX, e.clientY)) < DRAG_PX) return;
        this.#dragging = true;
        // Its number may name something else as soon as the shape changes.
        this.#hover = null;
        this.vp.canvas.style.cursor = "grabbing";
        this.events.start(this.#down.pick!, e.shiftKey);
      }
      const v = this.#measure(this.#drag, e.clientX, e.clientY);
      if (v !== null) this.events.move(v, e.shiftKey);
      return;
    }
    if (e.buttons) return;
    this.#moveQueued = e;
    this.#frame ||= requestAnimationFrame(() => {
      this.#frame = 0;
      const m = this.#moveQueued;
      if (!m || !this.#on || this.#down) return;
      this.#setHover(this.vp.busy() ? null : this.pickAt(m.clientX, m.clientY, m.altKey));
    });
  };

  #pointerUp = (e: PointerEvent) => {
    const d = this.#down;
    this.#down = null;
    this.#drag = null;
    if (!d || e.pointerId !== d.pointer) return;
    if (this.vp.canvas.hasPointerCapture(e.pointerId)) this.vp.canvas.releasePointerCapture(e.pointerId);
    if (this.#dragging) {
      this.#dragging = false;
      this.vp.canvas.style.cursor = "";
      this.events.end();
    } else if (e.type === "pointerup" && Math.hypot(e.clientX - d.x, e.clientY - d.y) <= 4) {
      this.events.click(d.pick, e.shiftKey);
    }
  };

  #leave = () => {
    this.#moveQueued = null;
    if (!this.#drag) this.#setHover(null);
  };

  #double = (e: MouseEvent) => {
    if (this.vp.busy()) return;
    this.events.doubleClick(this.#on ? this.pickAt(e.clientX, e.clientY) : null, e.clientX, e.clientY);
  };

  #measure(d: Drag, x: number, y: number): Vec3 | number | null {
    const ray = this.vp.rayAt(x, y);
    const g = d.guide;
    switch (g.type) {
      case "screen":
        return d.start.distanceTo(new Vector2(x, y)) * d.mm;
      case "axis": {
        // The point on the line nearest the pointer's ray.
        const n = v3(g.axis);
        const w = d.from.clone().sub(ray.origin);
        const b = n.dot(ray.direction);
        const k = 1 - b * b;
        // Looking along the axis: up on screen is out.
        if (k < 0.01) return (d.start.y - y) * d.mm;
        return (b * ray.direction.dot(w) - n.dot(w)) / k;
      }
      case "plane":
      case "inward": {
        const p = ray.intersectPlane(new Plane().setFromNormalAndCoplanarPoint(v3(g.normal), d.from), new Vector3());
        if (!p) return null;
        if (g.type === "plane") return arr(p.sub(d.from));
        const c = v3(g.centre);
        return d.from.distanceTo(c) - p.distanceTo(c);
      }
      case "slide": {
        const p = new Vector3();
        const [a, b] = [v3(g.a), v3(g.b)];
        ray.distanceSqToSegment(a, b, undefined, p);
        return p.distanceTo(a) / Math.max(1e-9, a.distanceTo(b));
      }
    }
  }

  #gizmoMoved = () => {
    const from = this.#gizmoFrom;
    if (!from) return;
    const free = this.gizmo.rotationSnap === null;
    if (this.gizmo.mode === "translate") {
      this.events.gizmoMove({ type: "translate", delta: arr(this.#dummy.position.clone().sub(from.position)) }, free);
    } else if (this.gizmo.mode === "rotate") {
      const q = this.#dummy.quaternion.clone().multiply(from.quaternion.clone().invert()).normalize();
      if (q.w < 0) q.set(-q.x, -q.y, -q.z, -q.w);
      const s = Math.sqrt(Math.max(0, 1 - q.w * q.w));
      if (s < 1e-6) return this.events.gizmoMove({ type: "rotate", axis: [0, 0, 1], degrees: 0 }, free);
      this.events.gizmoMove({ type: "rotate", axis: [q.x / s, q.y / s, q.z / s], degrees: (2 * Math.acos(q.w) * 180) / Math.PI }, free);
    } else if (this.gizmo.axis === "XYZ") {
      // three.js divides by the distance from the centre, which starts near zero. Right or up
      // doubles the size every 160 px instead, left or down halves it.
      const d = this.#pointer.clone().sub(from.pointer);
      const k = 2 ** ((d.x - d.y) / 160);
      this.events.gizmoMove({ type: "scale", scale: [k, k, k] }, free);
    } else {
      this.events.gizmoMove({ type: "scale", scale: arr(this.#dummy.scale) }, free);
    }
  };

  // ---- drawing -----------------------------------------------------------

  #setHover(p: Pick | null) {
    const same = p && this.#hover && p.sel.id === this.#hover.sel.id && p.sel.type === this.#hover.sel.type && p.sel.items.join() === this.#hover.sel.items.join();
    this.#hover = p;
    if (!this.#drag && !this.vp.busy()) this.vp.canvas.style.cursor = p ? "pointer" : "";
    if (same && !this.cutPreview) return;
    if (!p && !this.#layers.hover.children.length && !this.#layers.preview.children.length) return;
    this.redraw();
  }

  redraw() {
    this.gizmo.setColors(...this.vp.palette.axes, this.vp.palette.select);
    for (const g of Object.values(this.#layers)) this.#clear(g);
    if (this.#on) {
      const pal = this.vp.palette;
      const ids = new Set([this.#hover?.sel.id, this.#selection?.id, this.#active]);
      for (const id of ids) {
        const t = id == null ? undefined : this.#topo.get(id);
        if (t && !t.locked) this.#drawCage(t);
      }
      if (this.#selection) this.#drawSelection(this.#layers.selection, this.#selection, pal.select, 0.6);
      if (this.#hover) this.#drawSelection(this.#layers.hover, this.#hover.sel, pal.ink, 0.16);
      if (this.#hover && this.cutPreview && this.#hover.sel.type === "edge") {
        const t = this.#topo.get(this.#hover.sel.id);
        const { at, along } = this.cutPreview(this.#hover);
        if (t) this.#layers.preview.add(this.#segments(crossSection(t, at, along), pal.select, 2.5, false));
      }
    }
    this.vp.requestRender();
  }

  /** Dots on the corners, so it is plain that they can be dragged. */
  #drawCage(t: Topology) {
    const pts = t.verts.flatMap((p, i) => (t.soft[i] ? [] : [...p]));
    if (pts.length && pts.length < 3 * 2000) this.#layers.cage.add(this.#dots(pts, this.vp.palette.ink, 6, true));
  }

  #drawSelection(layer: Group, s: Selection, color: string, opacity: number) {
    const t = this.#topo.get(s.id);
    if (s.type === "hole") {
      layer.add(this.#surface(this.#ownTriangles(s.id), color, opacity));
      return;
    }
    if (!t) return;
    if (s.type === "corner") {
      layer.add(this.#dots(s.items.flatMap((i) => t.verts[i] ?? []), color, 11, false));
    } else if (s.type === "edge") {
      const pts = s.items.flatMap((i) => (t.edges[i] ? [...t.verts[t.edges[i].a], ...t.verts[t.edges[i].b]] : []));
      layer.add(this.#segments(pts, color, 4, false));
    } else {
      const own = s.items.length <= 100 ? this.#facesOnBody(t, s.items) : [];
      const tris = own.length ? own : s.items.flatMap((f) => (t.faces[f]?.triangles ?? []).flatMap((tri) => tri.flatMap((v) => t.verts[v])));
      layer.add(this.#surface(tris, color, opacity));
      const inside = new Set(s.items);
      const rim = t.edges.filter((e) => inside.has(e.faces[0]) !== inside.has(e.faces[1]));
      layer.add(this.#segments(rim.flatMap((e) => [...t.verts[e.a], ...t.verts[e.b]]), color, 2, true));
    }
  }

  #ownTriangles(id: number): number[] {
    const out: number[] = [];
    for (const { positions, features } of this.vp.bodies()) {
      for (let i = 0; i < features.length; i++) if (features[i] === id) out.push(...positions.subarray(i * 9, i * 9 + 9));
    }
    return out;
  }

  /** The visible part of some faces: what later cuts left of them. */
  #facesOnBody(t: Topology, items: number[]): number[] {
    const out: number[] = [];
    const planes = items.filter((f) => t.faces[f]).map((f) => ({ f: t.faces[f], n: t.faces[f].normal, d: dot(t.faces[f].normal, t.verts[t.faces[f].verts[0]]) }));
    for (const { positions: q, features } of this.vp.bodies()) {
      for (let i = 0; i < features.length; i++) {
        if (features[i] !== t.id) continue;
        const o = i * 9;
        const c: Vec3 = [(q[o] + q[o + 3] + q[o + 6]) / 3, (q[o + 1] + q[o + 4] + q[o + 7]) / 3, (q[o + 2] + q[o + 5] + q[o + 8]) / 3];
        const on = planes.some(
          ({ f, n, d }) =>
            Math.abs(dot(n, c) - d) < 0.05 &&
            f.triangles.some(([a, b, e]) => triangleDistanceSq(c, t.verts[a], t.verts[b], t.verts[e]) < 0.0025),
        );
        if (on) for (let k = 0; k < 9; k++) out.push(q[o + k]);
      }
    }
    return out;
  }

  /** A triangle of the finished part that lies on a face, for asking the core about it. */
  triangleOn(t: Topology, face: number): { body: number; tri: number } | null {
    const f = t.faces[face];
    if (!f) return null;
    const p0 = t.verts[f.verts[0]];
    for (const { body, positions: q, features } of this.vp.bodies()) {
      for (let i = 0; i < features.length; i++) {
        if (features[i] !== t.id) continue;
        const o = i * 9;
        const c: Vec3 = [(q[o] + q[o + 3] + q[o + 6]) / 3, (q[o + 1] + q[o + 4] + q[o + 7]) / 3, (q[o + 2] + q[o + 5] + q[o + 8]) / 3];
        if (Math.abs(dot(f.normal, sub(c, p0))) > 0.02) continue;
        if (f.triangles.some(([a, b, e]) => triangleDistanceSq(c, t.verts[a], t.verts[b], t.verts[e]) < 0.0004)) return { body, tri: i };
      }
    }
    return null;
  }

  #surface(tris: number[], color: string, opacity: number) {
    const g = new BufferGeometry();
    g.setAttribute("position", new BufferAttribute(new Float32Array(tris), 3));
    const m = new Mesh(g, new MeshBasicMaterial({ color, transparent: true, opacity, depthWrite: false, side: DoubleSide }));
    m.renderOrder = 2;
    return m;
  }

  #segments(pts: number[], color: string, width: number, depthTest: boolean) {
    const g = new LineSegmentsGeometry();
    if (pts.length) g.setPositions(pts);
    const mat = new LineMaterial({ color: new Color(color).getHex(), linewidth: width, depthTest, transparent: true });
    const l = new LineSegments2(g, mat);
    l.visible = pts.length > 0;
    l.renderOrder = 3;
    return l;
  }

  #dots(pts: number[], color: string, size: number, depthTest: boolean) {
    const g = new BufferGeometry();
    g.setAttribute("position", new BufferAttribute(new Float32Array(pts), 3));
    const m = new PointsMaterial({ color, size, sizeAttenuation: false, depthTest, transparent: true });
    const p = new Points(g, m);
    p.renderOrder = 4;
    return p;
  }

  #clear(g: Group) {
    for (const c of g.children as (Mesh | Points | LineSegments2)[]) {
      c.geometry.dispose();
      (c.material as MeshBasicMaterial).dispose();
    }
    g.clear();
  }
}
