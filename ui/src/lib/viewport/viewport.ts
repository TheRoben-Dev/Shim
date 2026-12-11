/**
 * The 3D viewport: three.js on WebGL. Z is up and the build plate is Z = 0,
 * like a slicer. Renders on demand (camera moves, parts change); the
 * performance test and the FPS readout switch to a continuous loop.
 *
 * Meshes arrive as `SHM1` parts (flat Float32Arrays straight from Rust) and
 * become BufferGeometry without copying.
 */

import {
  AmbientLight,
  BufferAttribute,
  BufferGeometry,
  Color,
  DirectionalLight,
  EdgesGeometry,
  Group,
  HemisphereLight,
  LineBasicMaterial,
  LineSegments,
  Mesh,
  MeshStandardMaterial,
  PerspectiveCamera,
  Plane,
  Raycaster,
  Scene,
  Vector2,
  Vector3,
  WebGLRenderer,
  type Material,
  type Object3D,
} from "three";
import { OrbitControls } from "three/addons/controls/OrbitControls.js";
import { TOOL, type Part } from "../mesh";

/** Bambu Lab A1 mini build plate, mm. */
export const BED = { x: 180, y: 180 };

export interface ViewportOptions {
  antialias: boolean;
  /** 0 = follow the display. */
  pixelRatio: number;
}

export interface Palette {
  bg: string;
  part: string;
  select: string;
  grid: string;
  gridMajor: string;
  bedEdge: string;
  edge: string;
}

export function paletteFromCss(el: Element = document.documentElement): Palette {
  const css = getComputedStyle(el);
  const v = (k: string, fallback: string) => css.getPropertyValue(k).trim() || fallback;
  return {
    bg: v("--bg-0", "#0A0A0B"),
    part: v("--part", "#B9BBC2"),
    select: v("--magenta", "#FF4D57"),
    grid: v("--grid", "#232327"),
    gridMajor: v("--line", "#2C2C31"),
    bedEdge: v("--accent", "#D91E2A"),
    edge: v("--bg-0", "#0A0A0B"),
  };
}

export function geometryOf(part: Part): BufferGeometry {
  const g = new BufferGeometry();
  g.setAttribute("position", new BufferAttribute(part.positions, 3));
  g.setAttribute("normal", new BufferAttribute(part.normals, 3));
  g.computeBoundingSphere();
  g.computeBoundingBox();
  return g;
}

/** dx/dy: plate millimetres from where the drag started. free: Shift held (no snapping). */
export type DragEvent = { id: number; dx: number; dy: number; free: boolean; done: boolean };
export type DragHandler = (e: DragEvent) => void;
/** distance: mm along the face normal (out is positive). */
export type PushEvent = { phase: "start" | "move" | "end"; body: number; tri: number; distance: number; free: boolean };
export type PushHandler = (e: PushEvent) => void;

export class Viewport {
  readonly renderer: WebGLRenderer;
  readonly scene = new Scene();
  readonly camera = new PerspectiveCamera(40, 1, 0.5, 5000);
  readonly controls: OrbitControls;
  /** Where the document's parts go. Other content (the perf test) can use `scene` directly. */
  readonly parts = new Group();
  readonly bed = new Group();

  #palette: Palette;
  /** Bodies by index. */
  #meshes = new Map<number, Mesh>();
  /** Cut/intersect shapes by feature id, shown as ghosts while selected. */
  #tools = new Map<number, Mesh>();
  #ghostMaterial: MeshStandardMaterial;
  #selected: number | null = null;
  #pending = 0;
  #loop = 0;
  #resize: ResizeObserver;
  #onPick: ((id: number | null) => void) | null = null;
  #onFrame: ((t: number) => void) | null = null;
  #down: Vector2 | null = null;
  #onDrag: DragHandler | null = null;
  #onPush: PushHandler | null = null;
  /** Push/pull mode: a drag on any flat face moves it along its normal. */
  pushMode = false;
  #push: { body: number; tri: number; point: Vector3; normal: Vector3; pointer: number } | null = null;
  /** A move drag in progress: the feature, the horizontal plane it slides on and where it was grabbed. */
  #drag: { id: number; plane: Plane; start: Vector3; pointer: number } | null = null;
  #host: HTMLElement;
  #raycaster = new Raycaster();
  #partMaterial: MeshStandardMaterial;
  #selectMaterial: MeshStandardMaterial;
  #edgeMaterial: LineBasicMaterial;

  constructor(
    readonly canvas: HTMLCanvasElement,
    opts: ViewportOptions,
  ) {
    this.renderer = new WebGLRenderer({ canvas, antialias: opts.antialias, powerPreference: "high-performance" });
    this.setPixelRatio(opts.pixelRatio);
    this.#palette = paletteFromCss();

    this.camera.up.set(0, 0, 1);
    this.camera.position.set(BED.x / 2 + 170, BED.y / 2 - 230, 190);
    this.controls = new OrbitControls(this.camera, canvas);
    this.controls.target.set(BED.x / 2, BED.y / 2, 0);
    this.controls.screenSpacePanning = true;
    this.controls.zoomToCursor = true;
    this.controls.addEventListener("change", () => this.requestRender());
    this.controls.update();

    this.#partMaterial = new MeshStandardMaterial({ roughness: 0.62, metalness: 0.05, polygonOffset: true, polygonOffsetFactor: 1, polygonOffsetUnits: 1 });
    // Bodies carry per-vertex colours so a selected feature's faces can be tinted.
    this.#selectMaterial = this.#partMaterial.clone();
    this.#selectMaterial.vertexColors = true;
    this.#ghostMaterial = new MeshStandardMaterial({ transparent: true, opacity: 0.28, depthWrite: false, roughness: 0.8 });
    this.#edgeMaterial = new LineBasicMaterial();

    this.scene.add(new HemisphereLight(0xffffff, 0x303034, 1.1));
    this.scene.add(new AmbientLight(0xffffff, 0.25));
    const key = new DirectionalLight(0xffffff, 1.6);
    key.position.set(-120, -200, 300);
    this.scene.add(key);
    const rim = new DirectionalLight(0xffffff, 0.5);
    rim.position.set(250, 300, 120);
    this.scene.add(rim);
    this.scene.add(this.bed, this.parts);
    this.setPalette(this.#palette);

    this.#resize = new ResizeObserver(() => this.#fit());
    this.#resize.observe(canvas.parentElement ?? canvas);
    this.#fit();

    // Capture on the parent so a grab on the selected part reaches us before OrbitControls.
    this.#host = canvas.parentElement ?? canvas;
    this.#host.addEventListener("pointerdown", this.#grab, { capture: true });
    canvas.addEventListener("pointerdown", this.#pointerDown);
    canvas.addEventListener("pointermove", this.#dragMove);
    canvas.addEventListener("pointerup", this.#pointerUp);
    canvas.addEventListener("pointercancel", this.#dragEnd);
  }

  setPixelRatio(ratio: number) {
    this.renderer.setPixelRatio(ratio > 0 ? ratio : window.devicePixelRatio || 1);
    this.#fit();
  }

  setPalette(p: Palette) {
    this.#palette = p;
    this.scene.background = new Color(p.bg);
    this.#partMaterial.color.set(p.part);
    this.#selectMaterial.color.set("#ffffff");
    this.#ghostMaterial.color.set(p.select);
    for (const m of this.#meshes.values()) this.#tint(m);
    this.#edgeMaterial.color.set(p.edge);
    this.#buildBed();
    this.requestRender();
  }

  /** The build plate: minor lines every 10 mm, major every 50, outline in the accent. */
  #buildBed() {
    for (const c of [...this.bed.children]) this.#dispose(c);
    this.bed.clear();
    const minor: number[] = [];
    const major: number[] = [];
    for (let x = 0; x <= BED.x; x += 10) (x % 50 === 0 ? major : minor).push(x, 0, 0, x, BED.y, 0);
    for (let y = 0; y <= BED.y; y += 10) (y % 50 === 0 ? major : minor).push(0, y, 0, BED.x, y, 0);
    const lines = (pts: number[], color: string) => {
      const g = new BufferGeometry();
      g.setAttribute("position", new BufferAttribute(new Float32Array(pts), 3));
      return new LineSegments(g, new LineBasicMaterial({ color }));
    };
    const { x, y } = BED;
    this.bed.add(lines(minor, this.#palette.grid), lines(major, this.#palette.gridMajor));
    this.bed.add(lines([0, 0, 0, x, 0, 0, x, 0, 0, x, y, 0, x, y, 0, 0, y, 0, 0, y, 0, 0, 0, 0], this.#palette.bedEdge));
  }

  /** Replaces the document's meshes. Small bodies get crease edges for a CAD look. */
  setParts(parts: Part[]) {
    for (const m of [...this.#meshes.values(), ...this.#tools.values()]) this.#dispose(m);
    this.parts.clear();
    this.#meshes.clear();
    this.#tools.clear();
    for (const p of parts) {
      const g = geometryOf(p);
      if (p.flags === TOOL) {
        const ghost = new Mesh(g, this.#ghostMaterial);
        ghost.userData.featureId = p.id;
        ghost.userData.ghost = true;
        ghost.visible = p.id === this.#selected;
        ghost.renderOrder = 1;
        this.parts.add(ghost);
        this.#tools.set(p.id, ghost);
        continue;
      }
      g.setAttribute("color", new BufferAttribute(new Float32Array(p.positions.length), 3));
      const mesh = new Mesh(g, this.#selectMaterial);
      mesh.userData.features = p.features;
      mesh.userData.body = p.id;
      if (p.triangles <= 100_000) mesh.add(new LineSegments(new EdgesGeometry(g, 30), this.#edgeMaterial));
      this.parts.add(mesh);
      this.#meshes.set(p.id, mesh);
      this.#tint(mesh);
    }
    this.requestRender();
  }

  /** Colours a body's triangles: the selected feature's in the select colour. */
  #tint(mesh: Mesh) {
    const colors = mesh.geometry.getAttribute("color") as BufferAttribute | undefined;
    const features = mesh.userData.features as Uint32Array | undefined;
    if (!colors || !features) return;
    const base = new Color(this.#palette.part);
    const sel = new Color(this.#palette.part).lerp(new Color(this.#palette.select), 0.6);
    const arr = colors.array as Float32Array;
    for (let t = 0; t < features.length; t++) {
      const c = features[t] === this.#selected ? sel : base;
      for (let k = 0; k < 3; k++) {
        const o = t * 9 + k * 3;
        arr[o] = c.r;
        arr[o + 1] = c.g;
        arr[o + 2] = c.b;
      }
    }
    colors.needsUpdate = true;
  }

  setSelected(id: number | null) {
    this.#selected = id;
    for (const m of this.#meshes.values()) this.#tint(m);
    for (const [fid, g] of this.#tools) g.visible = fid === id;
    this.requestRender();
  }

  onPick(cb: ((id: number | null) => void) | null) {
    this.#onPick = cb;
  }

  /** Dragging the selected feature slides it across the plate (XY) at the height it was grabbed. */
  onDrag(cb: DragHandler | null) {
    this.#onDrag = cb;
  }

  /** Push/pull drags: start with the face, then distances (mm along its normal) until done. */
  onPush(cb: PushHandler | null) {
    this.#onPush = cb;
  }

  #grabFace(e: PointerEvent): boolean {
    if (!this.pushMode || !this.#onPush) return false;
    this.#raycaster.setFromCamera(this.#ndc(e.clientX, e.clientY), this.camera);
    const hit = this.#raycaster
      .intersectObjects([this.parts], true)
      .find((h) => h.object instanceof Mesh && !h.object.userData.ghost && h.object.userData.body !== undefined);
    if (!hit || hit.faceIndex == null || !hit.face) return false;
    e.stopPropagation();
    this.#down = null;
    this.#push = { body: hit.object.userData.body as number, tri: hit.faceIndex, point: hit.point.clone(), normal: hit.face.normal.clone(), pointer: e.pointerId };
    this.canvas.setPointerCapture(e.pointerId);
    this.#onPush({ phase: "start", body: this.#push.body, tri: this.#push.tri, distance: 0, free: e.shiftKey });
    return true;
  }

  /** Signed distance along the face normal to the point on that line nearest the pointer's ray. */
  #pushDistance(clientX: number, clientY: number): number {
    const p = this.#push!;
    this.#raycaster.setFromCamera(this.#ndc(clientX, clientY), this.camera);
    const r = this.#raycaster.ray;
    const w0 = p.point.clone().sub(r.origin);
    const b = p.normal.dot(r.direction);
    const denom = 1 - b * b;
    if (denom < 1e-6) return 0; // looking straight down the normal
    const d = p.normal.dot(w0);
    const e = r.direction.dot(w0);
    return (b * e - d) / denom;
  }

  #grab = (e: PointerEvent) => {
    if (e.button !== 0 || e.target !== this.canvas) return;
    if (this.#grabFace(e)) return;
    if (!this.#onDrag || this.#selected === null) return;
    const hit = this.#hit(e.clientX, e.clientY);
    if (!hit || hit.id !== this.#selected) return;
    e.stopPropagation();
    this.#down = null;
    this.#drag = {
      id: hit.id,
      plane: new Plane(new Vector3(0, 0, 1), -hit.point.z),
      start: hit.point.clone(),
      pointer: e.pointerId,
    };
    this.canvas.setPointerCapture(e.pointerId);
    this.canvas.style.cursor = "grabbing";
  };

  #dragMove = (e: PointerEvent) => {
    const pp = this.#push;
    if (pp && e.pointerId === pp.pointer) {
      this.#onPush?.({ phase: "move", body: pp.body, tri: pp.tri, distance: this.#pushDistance(e.clientX, e.clientY), free: e.shiftKey });
      return;
    }
    const d = this.#drag;
    if (!d || e.pointerId !== d.pointer) return;
    this.#raycaster.setFromCamera(this.#ndc(e.clientX, e.clientY), this.camera);
    const p = this.#raycaster.ray.intersectPlane(d.plane, new Vector3());
    if (!p) return;
    this.#onDrag?.({ id: d.id, dx: p.x - d.start.x, dy: p.y - d.start.y, free: e.shiftKey, done: false });
  };

  #dragEnd = (e: PointerEvent) => {
    const pp = this.#push;
    if (pp && e.pointerId === pp.pointer) {
      this.#push = null;
      if (this.canvas.hasPointerCapture(e.pointerId)) this.canvas.releasePointerCapture(e.pointerId);
      this.#onPush?.({ phase: "end", body: pp.body, tri: pp.tri, distance: 0, free: e.shiftKey });
      return;
    }
    const d = this.#drag;
    if (!d || e.pointerId !== d.pointer) return;
    this.#drag = null;
    this.canvas.style.cursor = "";
    if (this.canvas.hasPointerCapture(e.pointerId)) this.canvas.releasePointerCapture(e.pointerId);
    this.#onDrag?.({ id: d.id, dx: 0, dy: 0, free: e.shiftKey, done: true });
  };

  #pointerDown = (e: PointerEvent) => {
    if (e.button === 0) this.#down = new Vector2(e.clientX, e.clientY);
  };

  /** A click (not a drag) picks the feature under the pointer. */
  #pointerUp = (e: PointerEvent) => {
    if (this.#drag || this.#push) return this.#dragEnd(e);
    const down = this.#down;
    this.#down = null;
    if (!down || !this.#onPick || down.distanceTo(new Vector2(e.clientX, e.clientY)) > 4) return;
    this.#onPick(this.pick(e.clientX, e.clientY));
  };

  #ndc(clientX: number, clientY: number) {
    const r = this.canvas.getBoundingClientRect();
    return new Vector2(((clientX - r.left) / r.width) * 2 - 1, -((clientY - r.top) / r.height) * 2 + 1);
  }

  #hit(clientX: number, clientY: number, objects: Object3D[] = [this.parts]): { id: number; point: Vector3 } | null {
    this.#raycaster.setFromCamera(this.#ndc(clientX, clientY), this.camera);
    const hits = this.#raycaster.intersectObjects(objects, true).filter((h) => h.object instanceof Mesh);
    // A body triangle names its feature; a visible ghost is picked only if nothing solid is in front.
    const hit = hits.find((h) => !h.object.userData.ghost) ?? hits.find((h) => h.object.visible);
    if (!hit) return null;
    const features = hit.object.userData.features as Uint32Array | undefined;
    const id =
      features && hit.faceIndex != null
        ? (features[hit.faceIndex] ?? null)
        : ((hit.object.userData.featureId as number | undefined) ?? 0);
    return id === null ? null : { id, point: hit.point };
  }

  pick(clientX: number, clientY: number, objects: Object3D[] = [this.parts]): number | null {
    return this.#hit(clientX, clientY, objects)?.id ?? null;
  }

  /** Points the camera at everything on the plate (or the plate when empty). */
  frameAll() {
    const box = new Vector3();
    const min = new Vector3(0, 0, 0);
    const max = new Vector3(BED.x, BED.y, 0);
    for (const m of this.#meshes.values()) {
      const b = m.geometry.boundingBox;
      if (b) {
        min.min(b.min);
        max.max(b.max);
      }
    }
    const centre = box.addVectors(min, max).multiplyScalar(0.5);
    const radius = Math.max(max.distanceTo(min) / 2, 40);
    const dir = this.camera.position.clone().sub(this.controls.target).normalize();
    const dist = radius / Math.sin((this.camera.fov * Math.PI) / 360);
    this.controls.target.copy(centre);
    this.camera.position.copy(centre).addScaledVector(dir, dist);
    this.controls.update();
  }

  #fit() {
    const host = this.canvas.parentElement;
    if (!host) return;
    const w = Math.max(1, host.clientWidth);
    const h = Math.max(1, host.clientHeight);
    this.renderer.setSize(w, h, false);
    this.camera.aspect = w / h;
    this.camera.updateProjectionMatrix();
    this.requestRender();
  }

  requestRender() {
    if (this.#pending || this.#loop) return;
    this.#pending = requestAnimationFrame(() => {
      this.#pending = 0;
      this.render();
    });
  }

  render() {
    this.renderer.render(this.scene, this.camera);
  }

  /** Continuous rendering; `onFrame` runs before each frame with the rAF time. */
  startLoop(onFrame?: (t: number) => void) {
    this.#onFrame = onFrame ?? null;
    if (this.#loop) return;
    cancelAnimationFrame(this.#pending);
    this.#pending = 0;
    const tick = (t: number) => {
      this.#loop = requestAnimationFrame(tick);
      this.#onFrame?.(t);
      this.render();
    };
    this.#loop = requestAnimationFrame(tick);
  }

  stopLoop() {
    cancelAnimationFrame(this.#loop);
    this.#loop = 0;
    this.#onFrame = null;
    this.requestRender();
  }

  #dispose(o: Object3D) {
    o.traverse((c) => {
      const g = (c as Mesh).geometry as BufferGeometry | undefined;
      g?.dispose();
      const m = (c as Mesh).material as Material | undefined;
      if (m && m !== this.#partMaterial && m !== this.#selectMaterial && m !== this.#edgeMaterial && m !== this.#ghostMaterial) m.dispose();
    });
  }

  dispose() {
    this.stopLoop();
    cancelAnimationFrame(this.#pending);
    this.#resize.disconnect();
    this.#host.removeEventListener("pointerdown", this.#grab, { capture: true });
    this.canvas.removeEventListener("pointerdown", this.#pointerDown);
    this.canvas.removeEventListener("pointermove", this.#dragMove);
    this.canvas.removeEventListener("pointerup", this.#pointerUp);
    this.canvas.removeEventListener("pointercancel", this.#dragEnd);
    this.controls.dispose();
    for (const m of this.#meshes.values()) this.#dispose(m);
    this.#dispose(this.bed);
    this.#partMaterial.dispose();
    this.#selectMaterial.dispose();
    this.#edgeMaterial.dispose();
    this.#ghostMaterial.dispose();
    for (const m of this.#tools.values()) this.#dispose(m);
    this.renderer.dispose();
  }
}
