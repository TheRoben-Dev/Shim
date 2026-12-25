/**
 * The 3D viewport: three.js on WebGL. Z is up and the build plate is Z = 0,
 * like a slicer. Renders on demand (camera moves, parts change); the
 * performance test and the FPS readout switch to a continuous loop.
 *
 * Meshes arrive as `SHM1` parts (flat Float32Arrays straight from Rust) and
 * become BufferGeometry without copying.
 */

import {
  BufferAttribute,
  BufferGeometry,
  Color,
  DirectionalLight,
  EdgesGeometry,
  ExtrudeGeometry,
  Group,
  HemisphereLight,
  LineBasicMaterial,
  LineSegments,
  Mesh,
  MeshStandardMaterial,
  PCFShadowMap,
  PerspectiveCamera,
  Plane,
  Raycaster,
  Scene,
  Shape,
  Vector2,
  Vector3,
  MOUSE,
  WebGLRenderer,
  type Material,
  type Object3D,
} from "three";
import { OrbitControls } from "three/addons/controls/OrbitControls.js";
import { TOOL, type Part } from "../mesh";
import { THEMES, type ThemeTokens } from "../theme/themes";

/** Bambu Lab A1 mini build plate, mm. */
export const BED = { x: 180, y: 180 };

export interface ViewportOptions {
  antialias: boolean;
  /** 0 = follow the display. */
  pixelRatio: number;
}

/** Space at the edges that cards cover, px. */
export interface Insets {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

export interface Palette {
  bg: string;
  part: string;
  edge: string;
  select: string;
  cut: string;
  plate: string;
  grid: string;
  gridMajor: string;
  /** Dots on corners and the highlight under the pointer. */
  ink: string;
  axes: [string, string, string];
  dark: boolean;
}

export function paletteFromCss(el: HTMLElement = document.documentElement): Palette {
  const css = getComputedStyle(el);
  const v = (k: keyof ThemeTokens) => css.getPropertyValue(`--${k}`).trim() || THEMES.light.tokens[k];
  return {
    bg: v("ground"),
    part: v("part"),
    edge: v("part-edge"),
    select: v("pick"),
    cut: v("cut"),
    plate: v("plate"),
    grid: v("plate-line"),
    gridMajor: v("plate-major"),
    ink: v("ink"),
    axes: [v("axis-x"), v("axis-y"), v("axis-z")],
    dark: el.dataset.theme === "dark",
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
/** A point on a body under the pointer. */
export interface BodyHit {
  body: number;
  tri: number;
  /** The feature that made the triangle. */
  feature: number;
  point: Vector3;
  normal: Vector3;
}

export class Viewport {
  readonly renderer: WebGLRenderer;
  readonly scene = new Scene();
  readonly camera = new PerspectiveCamera(40, 1, 0.5, 5000);
  readonly controls: OrbitControls;
  /** Where the document's parts go. Other content (the perf test) can use `scene` directly. */
  readonly parts = new Group();
  readonly bed = new Group();

  #palette: Palette;
  #insets: Insets = { left: 0, top: 0, right: 0, bottom: 0 };
  /** Until someone moves the camera, it keeps the plate framed as the window settles. */
  #untouched = true;
  #slab: Mesh | null = null;
  #hemi = new HemisphereLight(0xffffff, 0xffffff, 1);
  #key = new DirectionalLight(0xffffff, 1);
  #fill = new DirectionalLight(0xffffff, 1);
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
  /** Edit mode has its own picking and dragging (editor.ts); this one's stay out of the way. */
  editing = false;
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
    this.renderer.setPixelRatio(opts.pixelRatio > 0 ? opts.pixelRatio : window.devicePixelRatio || 1);
    this.#palette = paletteFromCss();

    this.camera.up.set(0, 0, 1);
    this.camera.position.set(BED.x / 2 + 150, BED.y / 2 - 260, 215);
    this.controls = new OrbitControls(this.camera, canvas);
    this.controls.target.set(BED.x / 2, BED.y / 2, 0);
    this.controls.screenSpacePanning = true;
    this.controls.zoomToCursor = true;
    // The wheel already zooms, so the middle button orbits (Shift pans), also with the pointer on the part.
    this.controls.mouseButtons = { LEFT: MOUSE.ROTATE, MIDDLE: MOUSE.ROTATE, RIGHT: MOUSE.PAN };
    this.controls.addEventListener("change", () => this.requestRender());
    this.controls.addEventListener("start", () => (this.#untouched = false));
    this.controls.update();

    this.#partMaterial = new MeshStandardMaterial({ roughness: 0.7, metalness: 0, polygonOffset: true, polygonOffsetFactor: 1, polygonOffsetUnits: 1 });
    // Bodies carry per-vertex colours so a selected feature's faces can be tinted.
    this.#selectMaterial = this.#partMaterial.clone();
    this.#selectMaterial.vertexColors = true;
    this.#ghostMaterial = new MeshStandardMaterial({ transparent: true, opacity: 0.28, depthWrite: false, roughness: 0.8 });
    this.#edgeMaterial = new LineBasicMaterial({ transparent: true, opacity: 0.6 });

    // A soft shadow on the plate shows at a glance whether a shape stands on it. The light and the
    // parts only move on edits, so the shadow is drawn then and reused while orbiting.
    this.renderer.shadowMap.enabled = true;
    this.renderer.shadowMap.type = PCFShadowMap;
    this.renderer.shadowMap.autoUpdate = false;
    const key = this.#key;
    key.position.set(BED.x / 2 - 130, BED.y / 2 - 90, 330);
    key.target.position.set(BED.x / 2, BED.y / 2, 0);
    key.castShadow = true;
    key.shadow.mapSize.set(2048, 2048);
    key.shadow.radius = 5;
    Object.assign(key.shadow.camera, { left: -190, right: 190, top: 190, bottom: -190, near: 20, far: 700 });
    // From the front, so the sides facing the default view stay sunny too.
    this.#fill.position.set(-120, -260, 60);
    this.scene.add(this.#hemi, key, key.target, this.#fill);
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
    this.#ghostMaterial.color.set(p.cut);
    // Light from below keeps undersides a warm shade instead of black.
    this.#hemi.groundColor.set(p.dark ? "#a9aea2" : "#d9cfb8");
    this.#hemi.intensity = p.dark ? 1.7 : 1.9;
    this.#key.intensity = p.dark ? 1.4 : 1.5;
    this.#fill.intensity = p.dark ? 1 : 1.1;
    this.#key.shadow.intensity = p.dark ? 0.5 : 0.3;
    this.renderer.shadowMap.needsUpdate = true;
    for (const m of this.#meshes.values()) this.#tint(m);
    this.#edgeMaterial.color.set(p.edge);
    this.#buildBed();
    this.requestRender();
  }

  /** The build plate: a rounded slab, minor lines every 10 mm, major every 50 and around the printable area. */
  #buildBed() {
    for (const c of [...this.bed.children]) this.#dispose(c);
    this.bed.clear();
    const { x, y } = BED;
    const [m, r] = [7, 14];
    const outline = new Shape();
    outline.moveTo(-m + r, -m).lineTo(x + m - r, -m).quadraticCurveTo(x + m, -m, x + m, -m + r);
    outline.lineTo(x + m, y + m - r).quadraticCurveTo(x + m, y + m, x + m - r, y + m);
    outline.lineTo(-m + r, y + m).quadraticCurveTo(-m, y + m, -m, y + m - r);
    outline.lineTo(-m, -m + r).quadraticCurveTo(-m, -m, -m + r, -m);
    // The top sits a hair under Z = 0, so the grid and the underside of parts never flicker into it.
    const slab = new ExtrudeGeometry(outline, { depth: 3, bevelEnabled: true, bevelThickness: 0.8, bevelSize: 0.8, bevelSegments: 3, curveSegments: 10 }).translate(0, 0, -3.95);
    this.#slab = new Mesh(slab, new MeshStandardMaterial({ color: this.#palette.plate, roughness: 0.9, polygonOffset: true, polygonOffsetFactor: 2, polygonOffsetUnits: 8 }));
    this.#slab.receiveShadow = true;
    this.bed.add(this.#slab);

    const minor: number[] = [];
    const major: number[] = [];
    for (let i = 0; i <= x; i += 10) (i % 50 === 0 || i === x ? major : minor).push(i, 0, 0, i, y, 0);
    for (let i = 0; i <= y; i += 10) (i % 50 === 0 || i === y ? major : minor).push(0, i, 0, x, i, 0);
    const lines = (pts: number[], color: string) => {
      const g = new BufferGeometry();
      g.setAttribute("position", new BufferAttribute(new Float32Array(pts), 3));
      return new LineSegments(g, new LineBasicMaterial({ color }));
    };
    this.bed.add(lines(minor, this.#palette.grid), lines(major, this.#palette.gridMajor));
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
      mesh.castShadow = true;
      if (p.triangles <= 100_000) mesh.add(new LineSegments(new EdgesGeometry(g, 30), this.#edgeMaterial));
      this.parts.add(mesh);
      this.#meshes.set(p.id, mesh);
      this.#tint(mesh);
    }
    this.renderer.shadowMap.needsUpdate = true;
    this.requestRender();
  }

  /** Colours a body's triangles: the selected feature's in the select colour. */
  #tint(mesh: Mesh) {
    const colors = mesh.geometry.getAttribute("color") as BufferAttribute | undefined;
    const features = mesh.userData.features as Uint32Array | undefined;
    if (!colors || !features) return;
    const base = new Color(this.#palette.part);
    const sel = new Color(this.#palette.part).lerp(new Color(this.#palette.select), 0.94);
    const arr = colors.array as Float32Array;
    for (let t = 0; t < features.length; t++) {
      const c = !this.editing && features[t] === this.#selected ? sel : base;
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

  /** In edit mode the picked face is highlighted instead of the whole feature. */
  setEditing(on: boolean) {
    this.editing = on;
    this.canvas.style.cursor = "";
    this.setSelected(this.#selected);
  }

  onPick(cb: ((id: number | null) => void) | null) {
    this.#onPick = cb;
  }

  /** Dragging the selected feature slides it across the plate (XY) at the height it was grabbed. */
  onDrag(cb: DragHandler | null) {
    this.#onDrag = cb;
  }

  #grab = (e: PointerEvent) => {
    if (e.button !== 0 || e.target !== this.canvas || this.busy()) return;
    if (this.editing || !this.#onDrag || this.#selected === null) return;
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
    const d = this.#drag;
    if (!d || e.pointerId !== d.pointer) return;
    this.#raycaster.setFromCamera(this.#ndc(e.clientX, e.clientY), this.camera);
    const p = this.#raycaster.ray.intersectPlane(d.plane, new Vector3());
    if (!p) return;
    this.#onDrag?.({ id: d.id, dx: p.x - d.start.x, dy: p.y - d.start.y, free: e.shiftKey, done: false });
  };

  #dragEnd = (e: PointerEvent) => {
    const d = this.#drag;
    if (!d || e.pointerId !== d.pointer) return;
    this.#drag = null;
    this.canvas.style.cursor = "";
    if (this.canvas.hasPointerCapture(e.pointerId)) this.canvas.releasePointerCapture(e.pointerId);
    this.#onDrag?.({ id: d.id, dx: 0, dy: 0, free: e.shiftKey, done: true });
  };

  /** True while the pointer is on something else that wants the click (the gizmo). */
  busy: () => boolean = () => false;

  #pointerDown = (e: PointerEvent) => {
    if (e.button === 0 && !this.busy()) this.#down = new Vector2(e.clientX, e.clientY);
  };

  /** A click (not a drag) picks the feature under the pointer. */
  #pointerUp = (e: PointerEvent) => {
    if (this.#drag) return this.#dragEnd(e);
    const down = this.#down;
    this.#down = null;
    if (this.editing || !down || !this.#onPick || down.distanceTo(new Vector2(e.clientX, e.clientY)) > 4) return;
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

  /** The solid surface under the pointer. */
  bodyAt(clientX: number, clientY: number): BodyHit | null {
    this.#raycaster.setFromCamera(this.#ndc(clientX, clientY), this.camera);
    return this.#nearest();
  }

  #nearest(): BodyHit | null {
    const h = this.#raycaster.intersectObjects([...this.#meshes.values()], false)[0];
    if (!h?.face || h.faceIndex == null) return null;
    const features = h.object.userData.features as Uint32Array;
    return { body: h.object.userData.body as number, tri: h.faceIndex, feature: features[h.faceIndex], point: h.point, normal: h.face.normal.clone() };
  }

  /** Whether something solid is in front of a point. */
  hidden(p: Vector3): boolean {
    const o = this.camera.position;
    const dist = p.distanceTo(o);
    this.#raycaster.set(o, p.clone().sub(o).normalize());
    const hit = this.#nearest();
    return !!hit && hit.point.distanceTo(o) < dist - Math.max(0.02, dist * 2e-4);
  }

  /** The pointer's ray. */
  rayAt(clientX: number, clientY: number) {
    this.#raycaster.setFromCamera(this.#ndc(clientX, clientY), this.camera);
    return this.#raycaster.ray.clone();
  }

  /** Where a point is on the page, px, or null behind the camera. */
  toScreen(p: Vector3): Vector2 | null {
    const r = this.canvas.getBoundingClientRect();
    const q = p.clone().project(this.camera);
    return q.z > 1 ? null : new Vector2(r.left + ((q.x + 1) / 2) * r.width, r.top + ((1 - q.y) / 2) * r.height);
  }

  /** Millimetres one pixel covers at a point. */
  mmPerPixel(p: Vector3): number {
    const depth = p.clone().sub(this.camera.position).dot(this.camera.getWorldDirection(new Vector3()));
    return (2 * Math.max(depth, 0.1) * Math.tan((this.camera.fov * Math.PI) / 360)) / Math.max(1, this.canvas.clientHeight);
  }

  get palette(): Palette {
    return this.#palette;
  }

  /** Bodies on screen: triangle positions and the feature behind each triangle. */
  bodies(): { body: number; positions: Float32Array; features: Uint32Array }[] {
    return [...this.#meshes.values()].map((m) => ({
      body: m.userData.body as number,
      positions: (m.geometry.getAttribute("position") as BufferAttribute).array as Float32Array,
      features: m.userData.features as Uint32Array,
    }));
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
    // The box around the plate reaches past what shows from this angle, so it can sit closer.
    const dist = (radius * 0.86) / Math.sin(this.#halfAngle());
    this.controls.target.copy(centre);
    this.camera.position.copy(centre).addScaledVector(dir, dist);
    this.controls.update();
  }

  #glide = 0;

  /** Brings a box to the middle of the view at a comfortable size, keeping the viewing angle. */
  frameBox(lo: [number, number, number], hi: [number, number, number], ms = 0) {
    const min = new Vector3(...lo);
    const max = new Vector3(...hi);
    const target = min.clone().add(max).multiplyScalar(0.5);
    const dir = this.camera.position.clone().sub(this.controls.target).normalize();
    const radius = Math.max(max.distanceTo(min) / 2, 2);
    const position = target.clone().addScaledVector(dir, (radius * 2.2) / Math.sin(this.#halfAngle()));
    const from = { target: this.controls.target.clone(), position: this.camera.position.clone() };
    const t0 = performance.now();
    cancelAnimationFrame(this.#glide);
    const step = () => {
      const t = ms > 0 ? Math.min(1, (performance.now() - t0) / ms) : 1;
      const k = 1 - (1 - t) ** 3;
      this.controls.target.lerpVectors(from.target, target, k);
      this.camera.position.lerpVectors(from.position, position, k);
      this.controls.update();
      if (t < 1) this.#glide = requestAnimationFrame(step);
    };
    step();
  }

  /** How much of the view's height a box takes up, roughly. */
  shareOfView(lo: [number, number, number], hi: [number, number, number]): number {
    const min = new Vector3(...lo);
    const max = new Vector3(...hi);
    const mid = min.clone().add(max).multiplyScalar(0.5);
    return max.distanceTo(min) / Math.max(1e-6, this.mmPerPixel(mid) * this.#free().h);
  }

  #fit() {
    const host = this.canvas.parentElement;
    if (!host) return;
    const w = Math.max(1, host.clientWidth);
    const h = Math.max(1, host.clientHeight);
    this.renderer.setSize(w, h, false);
    this.camera.aspect = w / h;
    // Shifts the picture so the camera's target sits in the middle of the uncovered part.
    const { left, right, top, bottom } = this.#insets;
    this.camera.setViewOffset(w, h, (right - left) / 2, (bottom - top) / 2, w, h);
    if (this.#untouched) this.frameAll();
    this.requestRender();
  }

  /** The part of the canvas no card covers, px. */
  #free() {
    const { left, right, top, bottom } = this.#insets;
    return { w: Math.max(80, this.canvas.clientWidth - left - right), h: Math.max(80, this.canvas.clientHeight - top - bottom) };
  }

  /** Half the angle the uncovered part spans, along its shorter side. */
  #halfAngle() {
    const { w, h } = this.#free();
    return Math.atan((Math.tan((this.camera.fov * Math.PI) / 360) * Math.min(w, h)) / Math.max(1, this.canvas.clientHeight));
  }

  /** Tells the camera what the cards over the canvas cover, so framing uses the space between them. */
  setInsets(i: Insets) {
    this.#insets = i;
    this.#fit();
  }

  requestRender() {
    if (this.#pending || this.#loop) return;
    this.#pending = requestAnimationFrame(() => {
      this.#pending = 0;
      this.render();
    });
  }

  render() {
    // Seen from below, the plate would hide the part's underside.
    if (this.#slab) this.#slab.visible = this.camera.position.z > 0;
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
    cancelAnimationFrame(this.#glide);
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
