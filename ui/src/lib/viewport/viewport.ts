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
  Raycaster,
  Scene,
  Vector2,
  Vector3,
  WebGLRenderer,
  type Material,
  type Object3D,
} from "three";
import { OrbitControls } from "three/addons/controls/OrbitControls.js";
import type { Part } from "../mesh";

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

export class Viewport {
  readonly renderer: WebGLRenderer;
  readonly scene = new Scene();
  readonly camera = new PerspectiveCamera(40, 1, 0.5, 5000);
  readonly controls: OrbitControls;
  /** Where the document's parts go. Other content (the perf test) can use `scene` directly. */
  readonly parts = new Group();
  readonly bed = new Group();

  #palette: Palette;
  #meshes = new Map<number, Mesh>();
  #selected: number | null = null;
  #pending = 0;
  #loop = 0;
  #resize: ResizeObserver;
  #onPick: ((id: number | null) => void) | null = null;
  #onFrame: ((t: number) => void) | null = null;
  #down: Vector2 | null = null;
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
    this.#selectMaterial = this.#partMaterial.clone();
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

    canvas.addEventListener("pointerdown", this.#pointerDown);
    canvas.addEventListener("pointerup", this.#pointerUp);
  }

  setPixelRatio(ratio: number) {
    this.renderer.setPixelRatio(ratio > 0 ? ratio : window.devicePixelRatio || 1);
    this.#fit();
  }

  setPalette(p: Palette) {
    this.#palette = p;
    this.scene.background = new Color(p.bg);
    this.#partMaterial.color.set(p.part);
    this.#selectMaterial.color.set(p.part).lerp(new Color(p.select), 0.55);
    this.#selectMaterial.emissive.set(p.select).multiplyScalar(0.18);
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

  /** Replaces the document's meshes. Small parts get crease edges for a CAD look. */
  setParts(parts: Part[]) {
    for (const m of this.#meshes.values()) this.#dispose(m);
    this.parts.clear();
    this.#meshes.clear();
    for (const p of parts) {
      const g = geometryOf(p);
      const mesh = new Mesh(g, p.id === this.#selected ? this.#selectMaterial : this.#partMaterial);
      mesh.userData.featureId = p.id;
      if (p.triangles <= 50_000) mesh.add(new LineSegments(new EdgesGeometry(g, 30), this.#edgeMaterial));
      this.parts.add(mesh);
      this.#meshes.set(p.id, mesh);
    }
    this.requestRender();
  }

  setSelected(id: number | null) {
    this.#selected = id;
    for (const [fid, m] of this.#meshes) m.material = fid === id ? this.#selectMaterial : this.#partMaterial;
    this.requestRender();
  }

  onPick(cb: ((id: number | null) => void) | null) {
    this.#onPick = cb;
  }

  #pointerDown = (e: PointerEvent) => {
    if (e.button === 0) this.#down = new Vector2(e.clientX, e.clientY);
  };

  /** A click (not a drag) picks the feature under the pointer. */
  #pointerUp = (e: PointerEvent) => {
    const down = this.#down;
    this.#down = null;
    if (!down || !this.#onPick || down.distanceTo(new Vector2(e.clientX, e.clientY)) > 4) return;
    this.#onPick(this.pick(e.clientX, e.clientY));
  };

  pick(clientX: number, clientY: number, objects: Object3D[] = [this.parts]): number | null {
    const r = this.canvas.getBoundingClientRect();
    const ndc = new Vector2(((clientX - r.left) / r.width) * 2 - 1, -((clientY - r.top) / r.height) * 2 + 1);
    this.#raycaster.setFromCamera(ndc, this.camera);
    const hit = this.#raycaster.intersectObjects(objects, true).find((h) => h.object instanceof Mesh);
    return hit ? ((hit.object.userData.featureId as number | undefined) ?? 0) : null;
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
      if (m && m !== this.#partMaterial && m !== this.#selectMaterial && m !== this.#edgeMaterial) m.dispose();
    });
  }

  dispose() {
    this.stopLoop();
    cancelAnimationFrame(this.#pending);
    this.#resize.disconnect();
    this.canvas.removeEventListener("pointerdown", this.#pointerDown);
    this.canvas.removeEventListener("pointerup", this.#pointerUp);
    this.controls.dispose();
    for (const m of this.#meshes.values()) this.#dispose(m);
    this.#dispose(this.bed);
    this.#partMaterial.dispose();
    this.#selectMaterial.dispose();
    this.#edgeMaterial.dispose();
    this.renderer.dispose();
  }
}
