/**
 * The Rust backend, typed. Shapes mirror app/src and core/src (camelCase).
 * Outside the app (vite dev in a browser) a small in-page stand-in answers
 * instead, so the interface and the performance test can run in any browser
 * for comparison; it is never part of the app build's behaviour.
 */

import { invoke } from "@tauri-apps/api/core";

export type Mode = "simple" | "advanced";
export type Op = "join" | "cut" | "intersect" | "new";
export type RenderMode = "auto" | "gpu" | "compat" | "software";
export type Vec3 = [number, number, number];

import type { TemplatePart } from "./templates";

export type FeatureKind =
  | { type: "box"; size: Vec3 }
  | { type: "cylinder"; radius: number; height: number; segments: number }
  | { type: "sphere"; radius: number; segments: number }
  | { type: "cone"; radiusBottom: number; radiusTop: number; height: number; segments: number }
  | { type: "wedge"; size: Vec3 }
  | { type: "tube"; outerRadius: number; innerRadius: number; height: number; segments: number }
  | { type: "hole"; diameter: number; depth: number; through: boolean; head: HoleHead; segments: number }
  | { type: "template"; part: TemplatePart }
  | { type: "mesh"; source: string; vertices: string; triangles: string; scale: number }
  | { type: "shape"; solid: { verts: Vec3[]; faces: number[][][] } }
  | { type: "extrude"; profile: [number, number][][]; distance: number }
  | { type: "text"; text: string; size: number; height: number; font: "sans" | "mono"; align: "left" | "center" | "right" };

export interface Opened {
  state: DocState;
  path: string;
}

export type Slicer = "bambu" | "orca";

export interface PrintCheck {
  level: "ok" | "info" | "warn" | "error";
  title: string;
  detail: string;
  feature: number | null;
}

/** A flat face picked for push/pull. */
export interface Face {
  position: Vec3;
  rotation: Vec3;
  normal: Vec3;
  profile: [number, number][][];
}

/** A direct edit (core/src/reshape.rs). Lengths in mm in the part's space. */
export type ShapeOp =
  | { type: "makeEditable" }
  | { type: "transform"; verts: number[]; matrix: number[] }
  | { type: "offset"; faces: number[]; distance: number }
  | { type: "extrude"; faces: number[]; distance: number }
  | { type: "inset"; faces: number[]; distance: number }
  | { type: "bevel"; edges: [number, number][]; width: number; segments: number }
  | { type: "loopCut"; edge: [number, number]; at: number }
  | { type: "dissolve"; edges: [number, number][] }
  | { type: "scale"; scale: Vec3; pivot: Vec3 };

export interface TopoEdge {
  a: number;
  b: number;
  /** Edges of one round outline share a chain. */
  chain: number;
  faces: [number, number];
  /** Between two facets of one round surface. */
  soft: boolean;
}

export interface TopoFace {
  triangles: [number, number, number][];
  verts: number[];
  normal: Vec3;
  center: Vec3;
  /** Facets of one round surface share a patch. */
  patch: number;
}

/** A feature's own corners, edges and faces, placed in the part. */
export interface Topology {
  id: number;
  verts: Vec3[];
  soft: boolean[];
  edges: TopoEdge[];
  faces: TopoFace[];
  /** Has settings a direct edit would lose; must be made editable first. */
  locked: boolean;
}

export type HoleHead =
  | { type: "plain" }
  | { type: "countersink"; diameter: number; angle: number }
  | { type: "counterbore"; diameter: number; depth: number }
  | { type: "nutTrap"; acrossFlats: number; depth: number };

export interface Transform {
  position: Vec3;
  rotation: Vec3;
  mirror?: [boolean, boolean, boolean];
}

export type Pattern =
  | { type: "linear"; count: number; spacing: Vec3 }
  | { type: "circular"; count: number; center: [number, number]; angle: number };

export interface Feature {
  id: number;
  name: string;
  op: Op;
  suppressed: boolean;
  transform: Transform;
  pattern?: Pattern | null;
  kind: FeatureKind;
}

export interface Document {
  format: number;
  name: string;
  mode: Mode;
  features: Feature[];
  nextId: number;
}

export type Edit =
  | { type: "add"; kind: FeatureKind; name?: string; op?: Op; transform?: Transform; index?: number }
  | { type: "remove"; id: number }
  | { type: "setKind"; id: number; kind: FeatureKind }
  | { type: "setTransform"; id: number; transform: Transform }
  | { type: "rename"; id: number; name: string }
  | { type: "setOp"; id: number; op: Op }
  | { type: "setSuppressed"; id: number; suppressed: boolean }
  | { type: "setPattern"; id: number; pattern: Pattern | null }
  | { type: "reorder"; id: number; index: number }
  | { type: "setMode"; mode: Mode }
  | { type: "setName"; name: string };

export interface DocState {
  doc: Document;
  canUndo: boolean;
  canRedo: boolean;
  undoLabel: string | null;
  redoLabel: string | null;
  dirty: boolean;
  revision: number;
}

export interface RenderInfo {
  supported: boolean;
  chosen: RenderMode;
  applied: RenderMode;
  pending: RenderMode | null;
  envOverride: string | null;
  nvidia: boolean;
  wayland: boolean;
  slow: boolean;
}

export interface AppInfo {
  version: string;
  os: string;
  arch: string;
  osName: string | null;
  kernel: string | null;
  desktop: string | null;
  sessionType: string | null;
  webkit: string | null;
  nvidiaDriver: string | null;
  gpus: string[];
  glRenderer: string | null;
  appimage: boolean;
  dataDir: string | null;
  render: RenderInfo;
}

export interface AppSettings {
  theme: string;
  uiScale: number;
  reduceEffects: boolean;
  defaultMode: Mode;
  pixelRatio: number;
  antialias: boolean;
  showFps: boolean;
  autoUpdate: boolean;
  snapStep: number;
  /** How snug holes and lids are made: tight, normal or loose. */
  fit: "tight" | "normal" | "loose";
}

export const DEFAULT_SETTINGS: AppSettings = {
  theme: "shim",
  uiScale: 100,
  reduceEffects: false,
  defaultMode: "simple",
  pixelRatio: 0,
  antialias: true,
  showFps: false,
  autoUpdate: true,
  snapStep: 1,
  fit: "normal",
};

export type UpdateStatus =
  | { kind: "notSupported"; reason: string }
  | { kind: "upToDate"; current: string }
  | { kind: "available"; current: string; version: string; notes: string | null; size: number };

export type InstallResult = { kind: "installed"; version: string } | { kind: "upToDate" };

export interface PerfConfig {
  triangles: number;
  seconds: number;
  outDir: string | null;
}

export const inApp = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

type Call = <T>(cmd: string, args?: Record<string, unknown>) => Promise<T>;

let browserCall: Promise<Call> | null = null;
const call: Call = (cmd, args) => {
  if (inApp) return invoke(cmd, args);
  browserCall ??= import("./browserBackend").then((m) => m.call);
  return browserCall.then((c) => c(cmd, args));
};

export const api = {
  appInfo: () => call<AppInfo>("app_info"),
  appExit: (code: number) => call<void>("app_exit", { code }),
  settingsGet: () => call<AppSettings>("settings_get"),
  settingsSet: (settings: AppSettings) => call<AppSettings>("settings_set", { settings }),
  renderModeSet: (mode: RenderMode) => call<RenderInfo>("render_mode_set", { mode }),

  docState: () => call<DocState>("doc_state"),
  docApply: (label: string, edits: Edit[], mergeKey?: string) =>
    call<DocState>("doc_apply", { args: { label, edits, mergeKey: mergeKey ?? null } }),
  docSeal: () => call<void>("doc_seal"),
  docUndo: () => call<DocState>("doc_undo"),
  docRedo: () => call<DocState>("doc_redo"),
  docNew: (mode?: Mode) => call<DocState>("doc_new", { mode: mode ?? null }),
  /** `SHM2` bytes; decode with `decodeMesh`. */
  docMesh: () => call<ArrayBuffer>("doc_mesh"),
  docFeatureBounds: (id: number) => call<[Vec3, Vec3] | null>("doc_feature_bounds", { id }),
  docFaceAt: (body: number, tri: number) => call<Face | null>("doc_face_at", { body, tri }),
  /** Same `mergeKey` = one drag; `op` is always measured from where the drag began. */
  docReshape: (label: string, id: number, op: ShapeOp, mergeKey?: string) =>
    call<DocState>("doc_reshape", { args: { label, id, op, mergeKey: mergeKey ?? null } }),
  docMerge: () => call<DocState>("doc_merge"),
  docTopology: () => call<Topology[]>("doc_topology"),
  docChecks: () => call<PrintCheck[]>("doc_checks"),
  docSave: (path: string) => call<Opened>("doc_save", { path }),
  docOpen: (path: string) => call<Opened>("doc_open", { path }),
  docImport: (path: string) => call<DocState>("doc_import", { path }),
  docPath: () => call<string | null>("doc_path"),
  openedAtStart: () => call<boolean>("opened_at_start"),
  docExport: (path: string, format: "stl" | "3mf") => call<void>("doc_export", { path, format }),
  slicers: () => call<Slicer[]>("slicers"),
  sendToSlicer: (slicer: Slicer) => call<string>("send_to_slicer", { slicer }),

  updateCheck: () => call<UpdateStatus>("update_check"),
  updateInstall: () => call<InstallResult>("update_install"),
  updateRestart: () => call<void>("update_restart"),

  perfMesh: (triangles: number) => call<ArrayBuffer>("perf_mesh", { triangles }),
  perfAutorun: () => call<PerfConfig | null>("perf_autorun"),
  perfReportSave: (stamp: string, markdown: string, json: string) =>
    call<{ paths: string[] }>("perf_report_save", { stamp, markdown, json }),
};

export function errorText(e: unknown): string {
  if (typeof e === "string") return e;
  return String((e as { message?: string })?.message ?? e);
}
