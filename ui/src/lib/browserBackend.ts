/**
 * Browser preview only (`pnpm dev` opened in a normal browser): a stand-in
 * for the Rust commands so the interface runs and the performance test can
 * be compared against Chrome or Firefox on the same machine. The app itself
 * always uses the Rust core; this keeps no history beyond whole-document
 * snapshots and is not tested as a model.
 */

import { BoxGeometry, BufferGeometry, CylinderGeometry, Euler, Matrix4, SphereGeometry, Vector3 } from "three";
import type { AppInfo, AppSettings, Document, DocState, Edit, Feature, FeatureKind } from "./api";
import { DEFAULT_SETTINGS } from "./api";
import { encodeMesh, perfMeshJs, type Part } from "./mesh";

let doc: Document = { format: 1, name: "Untitled", mode: "simple", features: [], nextId: 1 };
let undo: { label: string; doc: Document; key: string | null }[] = [];
let redo: { label: string; doc: Document }[] = [];
let open = false;
let revision = 0;
let settings: AppSettings = { ...DEFAULT_SETTINGS, ...JSON.parse(localStorage.getItem("shim-settings") ?? "{}") };

const clone = <T>(v: T): T => structuredClone(v);
const state = (): DocState => ({
  doc: clone(doc),
  canUndo: undo.length > 0,
  canRedo: redo.length > 0,
  undoLabel: undo.at(-1)?.label ?? null,
  redoLabel: redo.at(-1)?.label ?? null,
  dirty: undo.length > 0,
  revision,
});

function find(d: Document, id: number): Feature {
  const f = d.features.find((x) => x.id === id);
  if (!f) throw new Error(`no feature with id ${id}`);
  return f;
}

function applyOne(d: Document, e: Edit) {
  switch (e.type) {
    case "add": {
      const base = e.kind.type[0].toUpperCase() + e.kind.type.slice(1);
      let name = base;
      for (let i = 2; d.features.some((f) => f.name === name); i++) name = `${base} ${i}`;
      const f: Feature = {
        id: d.nextId++,
        name: e.name ?? name,
        op: e.op ?? "join",
        suppressed: false,
        transform: e.transform ?? { position: [0, 0, 0], rotation: [0, 0, 0] },
        kind: e.kind,
      };
      d.features.splice(e.index ?? d.features.length, 0, f);
      break;
    }
    case "remove":
      d.features = d.features.filter((f) => f.id !== find(d, e.id).id);
      break;
    case "setKind":
      find(d, e.id).kind = e.kind;
      break;
    case "setTransform":
      find(d, e.id).transform = e.transform;
      break;
    case "rename":
      find(d, e.id).name = e.name;
      break;
    case "setOp":
      find(d, e.id).op = e.op;
      break;
    case "setSuppressed":
      find(d, e.id).suppressed = e.suppressed;
      break;
    case "reorder": {
      const f = find(d, e.id);
      d.features = d.features.filter((x) => x !== f);
      d.features.splice(e.index, 0, f);
      break;
    }
    case "setMode":
      d.mode = e.mode;
      break;
    case "setName":
      d.name = e.name;
      break;
  }
}

function geometry(k: FeatureKind): BufferGeometry {
  switch (k.type) {
    case "box":
      return new BoxGeometry(...k.size).translate(k.size[0] / 2, k.size[1] / 2, k.size[2] / 2);
    case "cylinder":
      return new CylinderGeometry(k.radius, k.radius, k.height, k.segments).rotateX(Math.PI / 2).translate(0, 0, k.height / 2);
    case "sphere":
      return new SphereGeometry(k.radius, k.segments, Math.max(2, k.segments >> 1));
  }
}

function meshOf(f: Feature): Part {
  const g = geometry(f.kind).toNonIndexed();
  const r = f.transform.rotation.map((d) => (d * Math.PI) / 180);
  const m = new Matrix4().makeRotationFromEuler(new Euler(r[0], r[1], r[2], "XYZ"));
  m.setPosition(new Vector3(...f.transform.position));
  g.applyMatrix4(m);
  const positions = g.getAttribute("position").array as Float32Array;
  return { id: f.id, triangles: positions.length / 9, positions, normals: g.getAttribute("normal").array as Float32Array };
}

const info: AppInfo = {
  version: "browser preview",
  os: navigator.platform,
  arch: "",
  osName: null,
  kernel: null,
  desktop: null,
  sessionType: null,
  webkit: null,
  nvidiaDriver: null,
  gpus: [],
  glRenderer: null,
  appimage: false,
  dataDir: null,
  render: { supported: false, chosen: "auto", applied: "gpu", pending: null, envOverride: null, nvidia: false, wayland: false, slow: false },
};

export async function call<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  const r = (v: unknown) => v as T;
  switch (cmd) {
    case "app_info":
      return r({ ...info, os: "browser", osName: navigator.userAgent });
    case "app_exit":
      return r(undefined);
    case "settings_get":
      return r(settings);
    case "settings_set":
      settings = args.settings as AppSettings;
      localStorage.setItem("shim-settings", JSON.stringify(settings));
      return r(settings);
    case "render_mode_set":
      return r(info.render);
    case "doc_state":
      return r(state());
    case "doc_apply": {
      const { label, edits, mergeKey } = args.args as { label: string; edits: Edit[]; mergeKey: string | null };
      const next = clone(doc);
      for (const e of edits) applyOne(next, e);
      const top = undo.at(-1);
      if (!(mergeKey && open && top?.key === mergeKey)) undo.push({ label, doc, key: mergeKey });
      open = !!mergeKey;
      redo = [];
      doc = next;
      revision++;
      return r(state());
    }
    case "doc_seal":
      open = false;
      return r(undefined);
    case "doc_undo": {
      const s = undo.pop();
      if (s) {
        redo.push({ label: s.label, doc });
        doc = s.doc;
        revision++;
      }
      open = false;
      return r(state());
    }
    case "doc_redo": {
      const s = redo.pop();
      if (s) {
        undo.push({ label: s.label, doc, key: null });
        doc = s.doc;
        revision++;
      }
      open = false;
      return r(state());
    }
    case "doc_new":
      doc = { format: 1, name: "Untitled", mode: (args.mode as Document["mode"]) ?? "simple", features: [], nextId: 1 };
      undo = [];
      redo = [];
      revision++;
      return r(state());
    case "doc_mesh":
      return r(encodeMesh(doc.features.filter((f) => !f.suppressed).map(meshOf)));
    case "perf_mesh":
      return r(encodeMesh([perfMeshJs(args.triangles as number)]));
    case "perf_autorun":
      return r(new URLSearchParams(location.search).has("perf") ? { triangles: 200_000, seconds: 8, outDir: null } : null);
    case "update_check":
      return r({ kind: "notSupported", reason: "Browser preview" });
    case "perf_report_save":
      return r({ paths: [] });
  }
  throw new Error(`${cmd} is not available in the browser preview`);
}
