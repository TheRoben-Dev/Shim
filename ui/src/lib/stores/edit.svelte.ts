/**
 * The modelling tools: what a click, a drag, the gizmo or a typed number does
 * to the document. The viewport's editor reports the pointer; this store turns
 * it into edits, one undo step each.
 *
 * Every tool works the same three ways: drag on the part, drag the gizmo, or
 * type into the amount bar. All of them end up in an `Operation`, whose amounts
 * can still be changed after the drag, until something else is done.
 */
import { Euler, Matrix4, Quaternion, Vector3 } from "three";
import { api, type Edit, type Face, type Feature, type FeatureKind, type Op, type ShapeOp, type Topology, type Transform, type Vec3 } from "../api";
import { Editor, type EditorEvents, type Filter, type GizmoChange, type GizmoMode, type Guide, type Pick } from "../viewport/editor";
import { centreOf, contains, cornersOf, dot, edgePair, len, mul, snap, snapAlong, sub, toggle, unit, type Selection } from "../viewport/pick";
import type { Viewport } from "../viewport/viewport";
import { docStore } from "./doc.svelte";
import { settings } from "./settings.svelte";

export type EditMode = "shape" | "edit";
export type Tool = "move" | "rotate" | "scale" | "extrude" | "inset" | "bevel" | "cut";

export interface Amount {
  label: string;
  value: number;
  unit: string;
  min?: number;
  step?: number;
}

/** Something being done, with amounts that can still be changed. */
export interface Operation {
  title: string;
  amounts: Amount[];
  /** Bevels: flat, or rounded in this many steps. */
  round: number | null;
  /** The document's revision when it began, or after its last change. */
  revision: number;
  /** Whether it has changed anything yet. */
  applied: boolean;
}

type Run = (amounts: number[], round: number | null) => Promise<void>;

const DEG = Math.PI / 180;
const GIZMO: Partial<Record<Tool, GizmoMode>> = { move: "translate", rotate: "rotate", scale: "scale" };
const round6 = (v: number) => Math.round(v * 1e6) / 1e6;

function quaternionOf(t: Transform): Quaternion {
  // Turned about X, then Y, then Z, which three.js calls ZYX.
  return new Quaternion().setFromEuler(new Euler(t.rotation[0] * DEG, t.rotation[1] * DEG, t.rotation[2] * DEG, "ZYX"));
}

/** `linear` about a fixed point, as the 3 × 4 matrix the core takes. */
function about(centre: Vec3, linear: Matrix4): number[] {
  const m = new Matrix4()
    .makeTranslation(centre[0], centre[1], centre[2])
    .multiply(linear)
    .multiply(new Matrix4().makeTranslation(-centre[0], -centre[1], -centre[2]));
  const e = m.elements;
  return [e[0], e[4], e[8], e[12], e[1], e[5], e[9], e[13], e[2], e[6], e[10], e[14]];
}

class EditStore implements EditorEvents {
  mode = $state<EditMode>("shape");
  tool = $state<Tool>("move");
  filter = $state<Filter>("any");
  selection = $state.raw<Selection | null>(null);
  op = $state<Operation | null>(null);
  busy = $state(false);
  /** Rounded or flat, remembered between bevels. */
  bevelRound = $state(6);
  /** Bumped to move the keyboard to the amount bar. */
  focusAmount = $state(0);

  #editor: Editor | null = null;
  #run: Run | null = null;
  #key = 0;
  #next: { run: Run; op: Operation; amounts: number[]; round: number | null } | null = null;
  #pump: Promise<void> = Promise.resolve();
  /** What the drag in progress does with the measured value. */
  #drag: ((v: Vec3 | number, free: boolean) => void) | null = null;
  #after: (() => void | Promise<void>) | null = null;

  // ---- derived -----------------------------------------------------------

  /** The operation whose amounts can still be changed. */
  get live(): Operation | null {
    const o = this.op;
    return o && (this.busy || o.revision === docStore.state?.revision) ? o : null;
  }

  get feature(): Feature | null {
    return docStore.selectedFeature;
  }

  topo(id: number | null | undefined): Topology | null {
    return docStore.topology.find((t) => t.id === id) ?? null;
  }

  /** What the selected feature loses if it is edited directly, or null when nothing. */
  get locked(): boolean {
    return this.mode === "edit" && !!this.topo(this.selection?.id ?? docStore.selected)?.locked;
  }

  get step() {
    return settings.value.snapStep;
  }

  /** What the active tool can pick. */
  get picks(): Filter {
    if (this.tool === "extrude" || this.tool === "inset") return "face";
    if (this.tool === "bevel" || this.tool === "cut") return "edge";
    return this.filter;
  }

  // ---- wiring ------------------------------------------------------------

  attach(vp: Viewport): () => void {
    const editor = new Editor(vp, this);
    this.#editor = editor;
    return () => {
      if (this.#editor === editor) this.#editor = null;
      editor.dispose();
    };
  }

  /** Keeps the editor in step with this store; called from an effect. */
  syncEditor() {
    const e = this.#editor;
    if (!e) return;
    e.setEditing(this.mode === "edit");
    e.filter = this.picks;
    e.cutPreview = this.tool === "cut" ? (p) => this.#cutAt(p, this.step) : null;
    const cuts = new Set(docStore.doc?.features.filter((f) => f.op === "cut" || f.op === "intersect").map((f) => f.id));
    e.setTopology(docStore.topology, docStore.selected, cuts);
    e.setSelection(this.selection);
  }

  #gizmoTurn = 0;

  async syncGizmo() {
    const turn = ++this.#gizmoTurn;
    const mode = GIZMO[this.tool];
    const f = this.feature;
    if (!mode) return this.#editor?.setGizmo(null);
    if (this.mode === "edit") {
      const s = this.selection;
      const t = this.topo(s?.id);
      if (!s || !t || t.locked || s.type === "hole") return this.#editor?.setGizmo(null);
      return this.#editor?.setGizmo({ mode, at: centreOf(t, s) });
    }
    if (!f || f.suppressed) return this.#editor?.setGizmo(null);
    // Sizes of these come from their own fields.
    if (mode === "scale" && (f.kind.type === "template" || f.kind.type === "hole")) return this.#editor?.setGizmo(null);
    const at = await this.#middle(f);
    if (turn === this.#gizmoTurn && at) this.#editor?.setGizmo({ mode, at, turn: mode === "scale" ? quaternionOf(f.transform) : undefined });
  }

  async #middle(f: Feature): Promise<Vec3 | null> {
    if (f.kind.type === "hole") return f.transform.position;
    const b = await api.docFeatureBounds(f.id).catch(() => null);
    return b && mul([b[0][0] + b[1][0], b[0][1] + b[1][1], b[0][2] + b[1][2]], 0.5);
  }

  // ---- modes and tools ---------------------------------------------------

  async setMode(mode: EditMode) {
    if (mode === this.mode) return;
    this.close();
    this.selection = null;
    this.mode = mode;
    if (mode === "shape" && !GIZMO[this.tool]) this.tool = "move";
    await docStore.setWantTopology(mode === "edit");
    // A 20 mm box on a 180 mm plate is too small to aim at its edges.
    if (mode === "edit") await this.frame(0.3);
  }

  /** Brings the selected shape close, unless it already takes up more than `enough` of the view. */
  async frame(enough = Infinity) {
    const vp = this.#editor?.vp;
    const f = this.feature;
    if (!vp || !f) return false;
    const b = await api.docFeatureBounds(f.id).catch(() => null);
    if (!b) return false;
    if (vp.shareOfView(b[0], b[1]) < enough) vp.frameBox(b[0], b[1], settings.value.reduceEffects || settings.osReducedMotion ? 0 : 220);
    return true;
  }

  /** What was picked may name something else once the shape is a different one. */
  async undo(redo = false) {
    this.close();
    this.selection = null;
    await (redo ? docStore.redo() : docStore.undo());
  }

  async setTool(tool: Tool, keyboard = false) {
    if (!GIZMO[tool] && this.mode === "shape") await this.setMode("edit");
    this.close();
    this.tool = tool;
    // With something fitting already picked, the amount can be typed straight away.
    const s = this.selection;
    const fits =
      s && ((tool === "bevel" && s.type === "edge") || ((tool === "extrude" || tool === "inset") && s.type === "face"));
    if (!fits) {
      if (s && !GIZMO[tool]) this.selection = null;
      return;
    }
    if (tool === "extrude") await this.#beginExtrude(s);
    else if (tool === "inset") this.#beginInset(s);
    else this.#beginBevel(s);
    if (keyboard && this.op) this.focusAmount++;
  }

  setFilter(f: Filter) {
    this.filter = f;
    if (!GIZMO[this.tool]) this.tool = "move";
    if (f !== "any" && this.selection && this.selection.type !== f) this.select(null);
  }

  select(s: Selection | null) {
    this.close();
    this.selection = s;
    if (s) docStore.selected = s.id;
  }

  /** Escape: one step back out. */
  back() {
    if (this.op) this.close();
    else if (this.selection) this.selection = null;
    else if (!GIZMO[this.tool]) this.tool = "move";
    else if (this.mode === "edit") void this.setMode("shape");
    else docStore.selected = null;
  }

  // ---- operations --------------------------------------------------------

  #begin(title: string, amounts: Amount[], run: Run, round: number | null = null, after?: () => void | Promise<void>) {
    this.close();
    this.#key++;
    this.op = { title, amounts, round, revision: docStore.state?.revision ?? 0, applied: false };
    this.#run = run;
    this.#after = after ?? null;
  }

  /** Undo key of the operation about to begin. */
  get #nextKey() {
    return `edit:${this.#key + 1}`;
  }

  /** Ends the operation; the next edit is its own undo step. */
  close() {
    this.op = null;
    this.#run = null;
    this.#after = null;
  }

  setAmount(i: number, v: number) {
    if (!this.op) return;
    this.#apply(this.op.amounts.map((a, k) => (k === i ? v : a.value)));
  }

  setRound(n: number) {
    this.bevelRound = n;
    const o = this.op;
    if (!o || o.round === null) return;
    o.round = n;
    if (o.applied) this.#apply(o.amounts.map((a) => a.value));
  }

  /** After typing: what a drag does when it ends. */
  finishAmount() {
    void this.#finish();
  }

  #apply(values: number[]) {
    const o = this.op;
    if (!o || !this.#run) return;
    if (!o.applied && o.amounts.every((a, i) => a.value === values[i])) return;
    values.forEach((v, i) => (o.amounts[i].value = v));
    this.#next = { run: this.#run, op: o, amounts: values, round: o.round };
    if (!this.busy) this.#pump = this.#work();
  }

  /** One edit at a time; while it runs only the newest amounts are kept. */
  async #work() {
    this.busy = true;
    try {
      while (this.#next) {
        const n = this.#next;
        this.#next = null;
        const before = docStore.state?.revision;
        await n.run(n.amounts, n.round);
        const now = docStore.state?.revision;
        if (now !== undefined && now !== before) {
          n.op.revision = now;
          n.op.applied = true;
        }
      }
    } catch (e) {
      docStore.fail(e);
    } finally {
      this.busy = false;
    }
  }

  async #finish() {
    const after = this.#after;
    const op = this.op;
    await this.#pump;
    if (after && op?.applied && this.op === op) {
      await docStore.settled();
      if (this.op === op) await after();
    }
  }

  #offerEditable() {
    docStore.fail("This follows its own settings. Press Make editable to change its faces and edges directly.");
  }

  // ---- edit mode: pointer ------------------------------------------------

  click(p: Pick | null, add: boolean) {
    if (!p) return this.select(null);
    if (this.tool === "cut" && p.sel.type === "edge") return void this.#cut(p);
    this.select(add ? toggle(this.selection, p.sel) : p.sel);
    // A click with a tool picks, and its amount can then be typed.
    if (!add && this.selection && !GIZMO[this.tool]) void this.setTool(this.tool);
  }

  doubleClick(p: Pick | null, x: number, y: number) {
    if (this.mode === "edit") {
      if (!p) void this.setMode("shape");
      return;
    }
    const id = this.#editor?.vp.pick(x, y) ?? null;
    if (id === null) return;
    docStore.selected = id;
    void this.setMode("edit");
  }

  guide(p: Pick): Guide | null {
    const { sel, normal, point } = p;
    const t = this.topo(sel.id);
    if (sel.type === "hole") return this.tool === "move" ? { type: "axis", axis: mul(normal, -1) } : null;
    if (!t) return null;
    switch (this.tool) {
      case "rotate":
      case "scale":
        return null;
      case "extrude":
        return { type: "axis", axis: normal };
      case "inset":
        return { type: "inward", centre: t.faces[sel.items[0]].center, normal };
      case "bevel":
        return { type: "screen" };
      case "cut": {
        const e = t.edges[this.#edgeUnder(t, p)];
        return { type: "slide", a: t.verts[e.a], b: t.verts[e.b] };
      }
      case "move":
        if (sel.type === "face") {
          // A hole's wall faces the other way on the part than on the shape that cut it.
          const own = t.faces[sel.items[0]].normal;
          return { type: "axis", axis: sel.items.length === 1 ? own : this.#isCut(sel.id) ? mul(normal, -1) : normal };
        }
        return { type: "plane", normal: this.#dragPlane(t, sel, point) };
    }
  }

  #isCut(id: number) {
    return docStore.doc?.features.find((f) => f.id === id)?.op === "cut";
  }

  /** The plane an edge or corner slides in: square to the edge, or whichever of the main planes faces the viewer. */
  #dragPlane(t: Topology, s: Selection, point: Vec3): Vec3 {
    const cam = this.#editor!.vp.camera.position;
    const look = unit(sub(point, [cam.x, cam.y, cam.z]));
    if (s.type === "edge" && s.items.length === 1) {
      const e = t.edges[s.items[0]];
      const along = unit(sub(t.verts[e.b], t.verts[e.a]));
      if (Math.abs(dot(look, along)) > 0.3) return along;
    }
    const axes: Vec3[] = [[1, 0, 0], [0, 1, 0], [0, 0, 1]];
    return axes.reduce((a, b) => (Math.abs(dot(look, b)) > Math.abs(dot(look, a)) + 0.05 ? b : a));
  }

  start(p: Pick, add: boolean) {
    const kept = contains(this.selection, p.sel) ? this.selection! : add ? (toggle(this.selection, p.sel) ?? p.sel) : p.sel;
    this.#drag = null;
    if (p.sel.type === "hole") return this.#startHole(p);
    if (this.tool === "cut") {
      this.select(null);
      docStore.selected = p.sel.id;
      this.#startCut(p);
      return;
    }
    this.select(kept);
    if (this.topo(kept.id)?.locked && this.tool !== "extrude") return this.#offerEditable();
    const s = (free: boolean) => (free ? 0 : this.step);
    switch (this.tool) {
      case "extrude": {
        // The outline comes from the core first; until then only the newest distance is kept.
        let last = 0;
        let ready = false;
        void this.#beginExtrude(kept).then(() => {
          ready = true;
          if (last) this.#apply([last]);
        });
        this.#drag = (v, free) => {
          last = snap(v as number, s(free));
          if (ready) this.#apply([last]);
        };
        break;
      }
      case "inset":
        this.#beginInset(kept);
        this.#drag = (v, free) => this.#apply([Math.max(0, snap(v as number, s(free) / 2))]);
        break;
      case "bevel":
        this.#beginBevel(kept);
        this.#drag = (v, free) => this.#apply([snap(v as number, s(free) / 2)]);
        break;
      default:
        if (kept.type === "face") {
          this.#beginOffset(kept);
          this.#drag = (v, free) => this.#apply([snap(v as number, s(free))]);
        } else {
          this.#beginMove(kept);
          this.#drag = (v, free) => this.#apply((v as Vec3).map((x) => snap(x, s(free))));
        }
    }
  }

  move(v: Vec3 | number, free: boolean) {
    this.#drag?.(v, free);
  }

  end() {
    this.#drag = null;
    void this.#finish();
  }

  // ---- edit mode: tools --------------------------------------------------

  #reshape(title: string, id: number, op: (v: number[], round: number | null) => ShapeOp): Run {
    const key = this.#nextKey;
    return (v, round) => docStore.reshape(title, id, op(v, round), key);
  }

  #beginOffset(s: Selection) {
    const title = s.items.length > 1 ? "Move faces" : "Move face";
    this.#begin(title, [{ label: "Distance", value: 0, unit: "mm" }], this.#reshape(title, s.id, ([distance]) => ({ type: "offset", faces: s.items, distance })));
  }

  #beginMove(s: Selection) {
    const t = this.topo(s.id);
    if (!t) return;
    const verts = cornersOf(t, s);
    const title = `Move ${s.type}${s.items.length > 1 ? "s" : ""}`;
    this.#begin(
      title,
      ["X", "Y", "Z"].map((label) => ({ label, value: 0, unit: "mm" })),
      this.#reshape(title, s.id, ([x, y, z]) => ({ type: "transform", verts, matrix: [1, 0, 0, x, 0, 1, 0, y, 0, 0, 1, z] })),
    );
  }

  #beginInset(s: Selection) {
    if (this.topo(s.id)?.locked) return this.#offerEditable();
    this.#begin(
      "Inset",
      [{ label: "Inset", value: 0, unit: "mm", min: 0, step: 0.5 }],
      this.#reshape("Inset face", s.id, ([distance]) => ({ type: "inset", faces: s.items, distance })),
    );
  }

  #beginBevel(s: Selection) {
    const t = this.topo(s.id);
    if (!t) return;
    if (t.locked) return this.#offerEditable();
    const edges = s.items.map((i) => edgePair(t.edges[i]));
    const run = this.#reshape(edges.length > 1 ? "Bevel edges" : "Bevel edge", s.id, ([width], round) => ({ type: "bevel", edges, width, segments: round ?? 1 }));
    this.#begin(
      "Bevel",
      [{ label: "Width", value: 0, unit: "mm", min: 0, step: 0.5 }],
      async (v, round) => {
        // The edge goes away; what is picked would name something else.
        this.selection = null;
        await run(v, round);
      },
      this.bevelRound,
    );
  }

  /**
   * An editable shape grows new walls itself. On anything else the pull is its own feature in the
   * list, so the box under it keeps its size fields and the distance can be changed later.
   */
  async #beginExtrude(s: Selection) {
    const t = this.topo(s.id);
    const f = docStore.doc?.features.find((x) => x.id === s.id);
    if (!t || !f) return;
    const amounts: Amount[] = [{ label: "Distance", value: 0, unit: "mm" }];
    if (f.kind.type === "shape") {
      const count = t.faces.length;
      const run = this.#reshape("Extrude face", s.id, ([distance]) => ({ type: "extrude", faces: s.items, distance }));
      return this.#begin("Extrude", amounts, run, null, () => {
        // Pushed right through: the picked face is no longer there.
        const now = this.topo(s.id);
        if (!now || now.faces.length < count) this.selection = null;
      });
    }
    if (s.items.length > 1) return docStore.fail("Only flat faces can be extruded. Drag a round one with Move to change its size.");
    const on = this.#editor?.triangleOn(t, s.items[0]);
    let face: Face | null = null;
    try {
      face = on ? await api.docFaceAt(on.body, on.tri) : null;
    } catch (e) {
      return docStore.fail(e);
    }
    if (!face) return docStore.fail("Only flat faces can be extruded");
    if (this.selection !== s) return;
    const { profile, position, rotation, normal } = face;
    const key = this.#nextKey;
    let id: number | null = null;
    let sign = 1;
    const run: Run = async ([v]) => {
      // Back at the start: a hair's breadth keeps the feature until the drag ends.
      const distance = Math.abs(v) < 0.01 ? 0.01 * sign : v;
      sign = distance < 0 ? -1 : 1;
      const op: Op = distance < 0 ? "cut" : "join";
      const title = distance < 0 ? "Push face" : "Pull face";
      const kind: FeatureKind = { type: "extrude", profile, distance };
      if (id === null) {
        const before = new Set(docStore.doc?.features.map((x) => x.id));
        await docStore.apply(title, [{ type: "add", kind, op, transform: { position, rotation } }], key);
        id = docStore.doc?.features.find((x) => !before.has(x.id))?.id ?? null;
        return;
      }
      const edits: Edit[] = [{ type: "setKind", id, kind }, { type: "setOp", id, op }];
      await docStore.apply(title, edits, key);
    };
    this.#begin("Extrude", amounts, run, null, () => {
      // Carry on from the new face.
      const made = this.topo(id);
      if (id === null || !made) return;
      const out = mul(normal, sign);
      const reach = (i: number) => (dot(made.faces[i].normal, out) > 0.99 ? dot(made.faces[i].center, out) : -Infinity);
      const best = made.faces.reduce((b, _, i) => (reach(i) > reach(b) ? i : b), 0);
      docStore.selected = id;
      this.selection = { id, type: "face", items: [best] };
    });
  }

  #startHole(p: Pick) {
    const f = docStore.doc?.features.find((x) => x.id === p.sel.id);
    if (f?.kind.type !== "hole") return;
    const k = f.kind;
    this.select(p.sel);
    const key = this.#nextKey;
    this.#begin("Hole", [{ label: "Diameter", value: k.diameter, unit: "mm", min: 0.1, step: 0.1 }], ([diameter]) =>
      docStore.apply(`Diameter of ${f.name}`, [{ type: "setKind", id: f.id, kind: { ...k, diameter } }], key),
    );
    this.#drag = (v, free) => this.#apply([Math.max(0.2, snap(k.diameter + 2 * (v as number), free ? 0 : Math.min(0.5, this.step || 0.5)))]);
  }

  // ---- loop cut ----------------------------------------------------------

  /** The one edge under the pointer (a round rim is picked whole). */
  #edgeUnder(t: Topology, p: Pick): number {
    const off = (i: number) => {
      const [a, b] = [t.verts[t.edges[i].a], t.verts[t.edges[i].b]];
      const ab = sub(b, a);
      const k = Math.min(1, Math.max(0, dot(sub(p.point, a), ab) / dot(ab, ab)));
      return len(sub(p.point, [a[0] + ab[0] * k, a[1] + ab[1] * k, a[2] + ab[2] * k]));
    };
    return p.sel.items.reduce((b, i) => (off(i) < off(b) ? i : b), p.sel.items[0]);
  }

  #cutAt(p: Pick, step: number): { at: Vec3; along: Vec3; k: number; edge: [number, number]; length: number } {
    const t = this.topo(p.sel.id)!;
    const e = t.edges[this.#edgeUnder(t, p)];
    const [a, b] = [t.verts[e.a], t.verts[e.b]];
    const ab = sub(b, a);
    const length = len(ab);
    const k = snapAlong(length, dot(sub(p.point, a), ab) / (length * length), step);
    return { at: [a[0] + ab[0] * k, a[1] + ab[1] * k, a[2] + ab[2] * k], along: unit(ab), k, edge: edgePair(e), length };
  }

  #beginCut(p: Pick) {
    const t = this.topo(p.sel.id);
    if (!t) return null;
    if (t.locked) {
      this.#offerEditable();
      return null;
    }
    const c = this.#cutAt(p, this.step);
    const old = t.verts.length;
    this.#begin(
      "Loop cut",
      [{ label: "From end", value: 0, unit: "mm", min: 0 }],
      this.#reshape("Loop cut", p.sel.id, ([d]) => ({ type: "loopCut", edge: c.edge, at: d / c.length })),
      null,
      () => {
        // Pick the new ring, ready to be dragged.
        const now = this.topo(p.sel.id);
        if (!now) return;
        const items = now.edges.flatMap((e, i) => (e.a >= old && e.b >= old ? [i] : []));
        const op = this.op;
        this.tool = "move";
        this.selection = items.length ? { id: p.sel.id, type: "edge", items } : null;
        this.op = op;
      },
    );
    return c;
  }

  async #cut(p: Pick) {
    docStore.selected = p.sel.id;
    this.selection = null;
    const c = this.#beginCut(p);
    if (!c) return;
    this.#apply([round6(c.k * c.length)]);
    await this.#finish();
  }

  #startCut(p: Pick) {
    const c = this.#beginCut(p);
    if (!c) return;
    this.#drag = (v, free) => this.#apply([round6(snapAlong(c.length, v as number, free ? 0 : this.step) * c.length)]);
  }

  // ---- buttons -----------------------------------------------------------

  /** Delete: the feature, or in edit mode the picked edges. */
  async remove() {
    const s = this.selection;
    if (this.mode === "shape" || !s) {
      if (this.mode === "shape" && docStore.selected !== null) await docStore.remove(docStore.selected);
      return;
    }
    const t = this.topo(s.id);
    if (!t) return;
    if (s.type === "face") return docStore.fail("A solid needs all its faces. Push the face in with Extrude, or pick its edges to remove them.");
    if (t.locked) return this.#offerEditable();
    const picked = s.type === "corner" ? t.edges.filter((e) => s.items.includes(e.a) || s.items.includes(e.b)) : s.items.map((i) => t.edges[i]);
    this.select(null);
    await docStore.reshape(s.type === "corner" ? "Remove corner" : "Remove edges", s.id, { type: "dissolve", edges: picked.map(edgePair) });
  }

  async makeEditable() {
    const id = this.selection?.id ?? docStore.selected;
    if (id === null) return;
    this.select(null);
    docStore.selected = id;
    const name = docStore.doc?.features.find((f) => f.id === id)?.name ?? "feature";
    await docStore.reshape(`Make ${name} editable`, id, { type: "makeEditable" });
  }

  async merge() {
    this.select(null);
    await docStore.merge();
  }

  // ---- gizmo -------------------------------------------------------------

  gizmoStart() {
    const s = this.selection;
    const t = this.topo(s?.id);
    if (this.mode === "edit") {
      if (!s || !t) return;
      const centre = centreOf(t, s);
      const verts = cornersOf(t, s);
      if (this.tool === "move") {
        this.#beginMove(s);
        this.#gizmo = (c, free) => c.type === "translate" && this.#apply(c.delta.map((v) => snap(v, free ? 0 : this.step)));
      } else if (this.tool === "rotate") {
        this.#beginTurn((axis, degrees, key) =>
          docStore.reshape(`Rotate ${s.type}`, s.id, { type: "transform", verts, matrix: about(centre, new Matrix4().makeRotationAxis(new Vector3(...axis), degrees * DEG)) }, key),
        );
      } else {
        this.#beginScale((k, key) => docStore.reshape(`Scale ${s.type}`, s.id, { type: "transform", verts, matrix: about(centre, new Matrix4().makeScale(...k)) }, key));
      }
      return;
    }
    const f = this.feature;
    if (!f) return;
    const from = f.transform;
    const pivot = this.#editor!.pivot();
    if (this.tool === "move") {
      const key = this.#nextKey;
      this.#begin(
        "Move",
        ["X", "Y", "Z"].map((label) => ({ label, value: 0, unit: "mm" })),
        (d) => {
          const position = from.position.map((v, i) => round6(v + d[i])) as Vec3;
          return docStore.apply(`Move ${f.name}`, [{ type: "setTransform", id: f.id, transform: { ...from, position } }], key);
        },
      );
      this.#gizmo = (c, free) => c.type === "translate" && this.#apply(c.delta.map((v) => snap(v, free ? 0 : this.step)));
    } else if (this.tool === "rotate") {
      this.#beginTurn((axis, degrees, key) => {
        const q = new Quaternion().setFromAxisAngle(new Vector3(...axis), degrees * DEG);
        const e = new Euler().setFromQuaternion(q.clone().multiply(quaternionOf(from)), "ZYX");
        const p = new Vector3(...from.position).sub(new Vector3(...pivot)).applyQuaternion(q).add(new Vector3(...pivot));
        const transform: Transform = {
          ...from,
          position: [round6(p.x), round6(p.y), round6(p.z)],
          rotation: [round6(e.x / DEG), round6(e.y / DEG), round6(e.z / DEG)],
        };
        return docStore.apply(`Rotate ${f.name}`, [{ type: "setTransform", id: f.id, transform }], key);
      });
    } else {
      this.#beginScale((scale, key) => docStore.reshape(`Scale ${f.name}`, f.id, { type: "scale", scale, pivot }, key));
    }
  }

  #gizmo: ((c: GizmoChange, free: boolean) => void) | null = null;

  #beginTurn(turn: (axis: Vec3, degrees: number, key: string) => Promise<void>) {
    let axis: Vec3 = [0, 0, 1];
    const key = this.#nextKey;
    this.#begin("Rotate", [{ label: "Angle", value: 0, unit: "°", step: 5 }], ([deg]) => turn(axis, deg, key));
    let first: Vec3 | null = null;
    this.#gizmo = (c, free) => {
      if (c.type !== "rotate" || (!c.degrees && !first)) return;
      if (c.degrees) {
        // Past half a turn the axis flips; keep the first one so the number stays readable.
        first ??= c.axis;
        axis = dot(c.axis, first) < 0 ? mul(c.axis, -1) : c.axis;
        c = { ...c, degrees: dot(c.axis, first) < 0 ? -c.degrees : c.degrees };
      }
      this.#apply([free ? Math.round(c.degrees * 10) / 10 : Math.round(c.degrees)]);
    };
  }

  #beginScale(scale: (k: Vec3, key: string) => Promise<void>) {
    const key = this.#nextKey;
    this.#begin(
      "Scale",
      ["X", "Y", "Z"].map((label) => ({ label, value: 100, unit: "%", min: 1, step: 5 })),
      (v) => scale(v.map((x) => x / 100) as Vec3, key),
    );
    this.#gizmo = (c, free) => {
      if (c.type !== "scale") return;
      this.#apply(c.scale.map((v) => Math.max(1, free ? Math.round(v * 1000) / 10 : Math.round(v * 20) * 5)));
    };
  }

  gizmoMove(c: GizmoChange, free: boolean) {
    this.#gizmo?.(c, free);
  }

  gizmoEnd() {
    this.#gizmo = null;
    void this.#finish().then(() => this.syncGizmo());
  }
}

export const edit = new EditStore();
