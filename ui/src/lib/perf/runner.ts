/**
 * The viewport performance test. Each scene orbits the camera once around
 * the plate while every frame is timed, the way a user spinning a part
 * would. Scenes:
 *
 *  - idle:   plate only. Gives the display refresh rate to judge against.
 *  - flat:   the test part (default 200k triangles), lit, flat-shaded, like an imported STL.
 *  - tint:   same part with per-vertex overhang colours (the print-check view).
 *  - stress: 5× the triangles, for headroom. Reported, not judged.
 *
 * Plus: the IPC round trip for the mesh (Rust → bytes → typed arrays), the
 * first frame after upload, and ray picking against the part.
 */

import { BufferAttribute, Color, Mesh, MeshStandardMaterial, Vector3 } from "three";
import { api, inApp, type AppInfo } from "../api";
import { decodeMesh, type Part } from "../mesh";
import { BED, geometryOf, type Viewport } from "../viewport/viewport";
import { frameStats, refreshHz, SOFTWARE_GL, verdict, worst, type FrameStats, type Verdict } from "./stats";

export interface SceneResult extends FrameStats {
  id: "idle" | "flat" | "tint" | "stress";
  label: string;
  triangles: number;
  /** Not part of the verdict (idle, stress). */
  judged: boolean;
  verdict: Verdict | null;
}

export interface GlInfo {
  version: string;
  shading: string;
  vendor: string;
  renderer: string;
  webgl2: boolean;
  maxTexture: number;
  software: boolean;
}

export interface PerfReport {
  stamp: string;
  verdict: Verdict;
  refreshHz: number;
  config: { triangles: number; seconds: number; stress: boolean };
  app: AppInfo;
  userAgent: string;
  gl: GlInfo;
  canvas: { width: number; height: number; cssWidth: number; cssHeight: number; devicePixelRatio: number; antialias: boolean };
  ipc: { triangles: number; bytes: number; ms: number; mbPerS: number };
  firstFrameMs: number;
  tintComputeMs: number;
  raycast: { picks: number; hits: number; avgMs: number; worstMs: number };
  scenes: SceneResult[];
  notes: string[];
}

export interface Progress {
  step: string;
  /** 0–1 over the whole run. */
  fraction: number;
}

export interface RunOptions {
  triangles: number;
  seconds: number;
  stress: boolean;
  antialias: boolean;
  signal?: AbortSignal;
  onProgress?: (p: Progress) => void;
}

const WARMUP_MS = 800;

function glInfo(v: Viewport): GlInfo {
  const gl = v.renderer.getContext();
  const dbg = gl.getExtension("WEBGL_debug_renderer_info");
  const vendor = String(dbg ? gl.getParameter(dbg.UNMASKED_VENDOR_WEBGL) : gl.getParameter(gl.VENDOR));
  const renderer = String(dbg ? gl.getParameter(dbg.UNMASKED_RENDERER_WEBGL) : gl.getParameter(gl.RENDERER));
  return {
    version: String(gl.getParameter(gl.VERSION)),
    shading: String(gl.getParameter(gl.SHADING_LANGUAGE_VERSION)),
    vendor,
    renderer,
    webgl2: typeof WebGL2RenderingContext !== "undefined" && gl instanceof WebGL2RenderingContext,
    maxTexture: Number(gl.getParameter(gl.MAX_TEXTURE_SIZE)),
    software: SOFTWARE_GL.test(renderer),
  };
}

/** Blocks until the GPU has drawn: a 1-pixel read can't return before. */
function syncGpu(v: Viewport) {
  const gl = v.renderer.getContext();
  gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array(4));
}

async function fetchPart(triangles: number): Promise<{ part: Part; bytes: number; ms: number }> {
  const t0 = performance.now();
  const buf = await api.perfMesh(triangles);
  const part = decodeMesh(buf)[0];
  return { part, bytes: buf.byteLength, ms: performance.now() - t0 };
}

/** Overhang tint: faces pointing down more than 45° go red, the rest stay part-grey. */
function tint(part: Part, base: string, warn: string): Float32Array {
  const colors = new Float32Array(part.positions.length);
  const a = new Color(base);
  const b = new Color(warn);
  const limit = -Math.cos(Math.PI / 4);
  for (let i = 0; i < part.normals.length; i += 3) {
    const c = part.normals[i + 2] < limit ? b : a;
    colors[i] = c.r;
    colors[i + 1] = c.g;
    colors[i + 2] = c.b;
  }
  return colors;
}

const ORBIT_TARGET = new Vector3(BED.x / 2, BED.y / 2, 20);
const ORBIT_RADIUS = 300;

function placeCamera(v: Viewport, angle: number) {
  const t = ORBIT_TARGET;
  v.camera.position.set(t.x + Math.cos(angle) * ORBIT_RADIUS, t.y + Math.sin(angle) * ORBIT_RADIUS, 160);
  v.camera.lookAt(t);
  v.camera.updateMatrixWorld();
}

/** One orbit of the plate over `seconds`, timing every frame. */
function orbit(v: Viewport, seconds: number, signal: AbortSignal | undefined, onTick: (f: number) => void): Promise<number[]> {
  return new Promise((resolve, reject) => {
    const deltas: number[] = [];
    let start = -1;
    let last = -1;
    const total = WARMUP_MS + seconds * 1000;
    v.controls.enabled = false;
    v.controls.target.copy(ORBIT_TARGET);
    v.startLoop((t) => {
      if (signal?.aborted) {
        v.stopLoop();
        v.controls.enabled = true;
        reject(new DOMException("stopped", "AbortError"));
        return;
      }
      if (start < 0) start = t;
      const el = t - start;
      if (el > WARMUP_MS && last >= 0) deltas.push(t - last);
      last = t;
      placeCamera(v, (el / total) * Math.PI * 2);
      onTick(Math.min(1, el / total));
      if (el >= total) {
        v.stopLoop();
        v.controls.enabled = true;
        v.controls.update();
        resolve(deltas);
      }
    });
  });
}

export async function runPerf(v: Viewport, app: AppInfo, opts: RunOptions): Promise<PerfReport> {
  const scenes: SceneResult[] = [];
  const notes: string[] = [];
  const plan = ["idle", "flat", "tint", ...(opts.stress ? ["stress"] : [])];
  const report = (step: string, i: number, f: number) => opts.onProgress?.({ step, fraction: (i + f) / (plan.length + 1) });
  const palette = getComputedStyle(document.documentElement);
  const partColour = palette.getPropertyValue("--part").trim() || "#B9BBC2";
  const warnColour = palette.getPropertyValue("--magenta").trim() || "#FF4D57";

  v.setParts([]);
  const gl = glInfo(v);
  // WebKit masks the WebGL renderer ("Apple GPU"), so also look at what the system reports.
  const softwareBy = [gl.renderer, app.glRenderer ?? ""].find((s) => SOFTWARE_GL.test(s));
  if (softwareBy) gl.software = true;
  if (app.os === "linux" && app.gpus.length === 0) notes.push("No GPU with a kernel driver was found under /sys/class/drm; the webview may be drawing in software.");
  if (gl.software) notes.push(`Drawing with a software renderer (${softwareBy}): GPU acceleration is off.`);

  // Idle: refresh rate.
  report("Measuring the display refresh rate", 0, 0);
  const idleDeltas = await orbit(v, Math.min(opts.seconds, 4), opts.signal, (f) => report("Measuring the display refresh rate", 0, f));
  const idle = frameStats(idleDeltas, 1000 / 60);
  const hz = refreshHz(idle);
  const refreshMs = 1000 / hz;
  scenes.push({ ...frameStats(idleDeltas, refreshMs), id: "idle", label: "Empty plate (refresh rate)", triangles: 0, judged: false, verdict: null });

  // IPC + upload.
  report(`Loading the ${opts.triangles.toLocaleString("en")}-triangle test part`, 1, 0);
  const { part, bytes, ms } = await fetchPart(opts.triangles);
  const geo = geometryOf(part);
  const material = new MeshStandardMaterial({ color: partColour, roughness: 0.62, metalness: 0.05 });
  const mesh = new Mesh(geo, material);
  v.scene.add(mesh);
  placeCamera(v, 0);
  const t0 = performance.now();
  v.render();
  syncGpu(v);
  const firstFrameMs = performance.now() - t0;

  // Ray picking (three.js default raycast, no acceleration structure yet).
  const picks: number[] = [];
  let hits = 0;
  const rect = v.canvas.getBoundingClientRect();
  for (let i = 0; i < 30; i++) {
    const x = rect.left + rect.width * (0.3 + 0.4 * ((i * 7) % 30) / 30);
    const y = rect.top + rect.height * (0.3 + 0.4 * ((i * 11) % 30) / 30);
    const p0 = performance.now();
    if (v.pick(x, y, [mesh]) !== null) hits++;
    picks.push(performance.now() - p0);
  }

  // Flat.
  const flat = await orbit(v, opts.seconds, opts.signal, (f) => report("Orbiting the test part", 1, f));
  const flatStats = frameStats(flat, refreshMs);
  const flatVerdict = verdict(flatStats, hz, gl.software);
  scenes.push({ ...flatStats, id: "flat", label: "Test part, lit", triangles: part.triangles, judged: true, verdict: flatVerdict });

  // Tint.
  const c0 = performance.now();
  geo.setAttribute("color", new BufferAttribute(tint(part, partColour, warnColour), 3));
  const tintComputeMs = performance.now() - c0;
  material.color.set("#ffffff");
  material.vertexColors = true;
  material.needsUpdate = true;
  const tinted = await orbit(v, opts.seconds, opts.signal, (f) => report("Orbiting with the overhang tint", 2, f));
  const tintStats = frameStats(tinted, refreshMs);
  const tintVerdict = verdict(tintStats, hz, gl.software);
  scenes.push({ ...tintStats, id: "tint", label: "Test part, overhang tint", triangles: part.triangles, judged: true, verdict: tintVerdict });
  v.scene.remove(mesh);
  geo.dispose();

  // Stress.
  if (opts.stress) {
    const n = Math.min(opts.triangles * 5, 5_000_000);
    report(`Loading ${n.toLocaleString("en")} triangles`, 3, 0);
    const big = await fetchPart(n);
    const bigGeo = geometryOf(big.part);
    material.vertexColors = false;
    material.color.set(partColour);
    material.needsUpdate = true;
    const bigMesh = new Mesh(bigGeo, material);
    v.scene.add(bigMesh);
    const d = await orbit(v, opts.seconds, opts.signal, (f) => report("Orbiting the stress part", 3, f));
    scenes.push({ ...frameStats(d, refreshMs), id: "stress", label: "Stress part, lit", triangles: big.part.triangles, judged: false, verdict: null });
    v.scene.remove(bigMesh);
    bigGeo.dispose();
  }
  material.dispose();
  report("Done", plan.length, 1);

  const overall = worst([flatVerdict, tintVerdict]);
  const avgPick = picks.reduce((a, b) => a + b, 0) / picks.length;
  if (avgPick > 8) notes.push(`Picking takes ${avgPick.toFixed(1)} ms per click on this part; a BVH (three-mesh-bvh) is planned for imported meshes.`);
  if (idle.p50 > 20) notes.push("Even the empty plate runs under 50 fps: the webview is throttled or on a slow path; check the render mode.");
  if (app.render.slow) notes.push("Frames take the CPU copy path (DMA-BUF or compositing off). Try the GPU render mode.");
  if (app.appimage) notes.push("Running from the AppImage, which bundles its own WebKitGTK. Run the binary or a source build to test the system WebKitGTK.");
  if (!inApp) notes.push("Browser preview: this measures the browser, not Shim's webview. Use it as a baseline only.");

  const dpr = v.renderer.getPixelRatio();
  return {
    stamp: new Date().toISOString().replace(/[:.]/g, "-").slice(0, 19),
    verdict: overall,
    refreshHz: Math.round(hz * 10) / 10,
    config: { triangles: opts.triangles, seconds: opts.seconds, stress: opts.stress },
    app,
    userAgent: navigator.userAgent,
    gl,
    canvas: {
      width: v.canvas.width,
      height: v.canvas.height,
      cssWidth: Math.round(v.canvas.width / dpr),
      cssHeight: Math.round(v.canvas.height / dpr),
      devicePixelRatio: window.devicePixelRatio,
      antialias: opts.antialias,
    },
    ipc: { triangles: part.triangles, bytes, ms, mbPerS: bytes / 1e6 / (ms / 1000) },
    firstFrameMs,
    tintComputeMs,
    raycast: { picks: picks.length, hits, avgMs: avgPick, worstMs: Math.max(...picks) },
    scenes,
    notes,
  };
}
