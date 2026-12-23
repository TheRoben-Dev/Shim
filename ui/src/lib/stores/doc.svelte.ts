/**
 * The open document as the UI sees it. Every change is an edit sent to the
 * Rust core, which answers with the new state; the UI never edits the
 * document itself. Meshes are fetched as raw bytes after each change.
 */
import { api, errorText, type DocState, type Edit, type Feature, type FeatureKind, type Mode, type Op, type ShapeOp, type Topology } from "../api";
import { decodeMesh, type Part } from "../mesh";
import { BED } from "../viewport/viewport";

class DocStore {
  state = $state<DocState | null>(null);
  selected = $state<number | null>(null);
  error = $state<string | null>(null);
  parts = $state.raw<Part[]>([]);
  /** Corners, edges and faces per feature; only kept up to date while `wantTopology`. */
  topology = $state.raw<Topology[]>([]);
  #wantTopology = false;
  /** Milliseconds the last mesh round trip took (evaluate + IPC + decode). */
  meshMs = $state(0);

  #meshBusy = false;
  #meshAgain = false;
  #meshDone: Promise<void> = Promise.resolve();
  #errorTimer: ReturnType<typeof setTimeout> | undefined;

  get doc() {
    return this.state?.doc ?? null;
  }

  get mode(): Mode {
    return this.state?.doc.mode ?? "simple";
  }

  get selectedFeature(): Feature | null {
    return this.doc?.features.find((f) => f.id === this.selected) ?? null;
  }

  async load() {
    await this.#take(api.docState());
  }

  async #take(p: Promise<DocState>) {
    try {
      const s = await p;
      const changed = s.revision !== this.state?.revision;
      this.state = s;
      if (this.selected !== null && !s.doc.features.some((f) => f.id === this.selected)) this.selected = null;
      this.error = null;
      if (changed || this.parts.length === 0) void this.refreshMesh();
    } catch (e) {
      this.#fail(e);
    }
  }

  /** Shows a message for a few seconds. */
  fail(e: unknown) {
    this.#fail(e);
  }

  #fail(e: unknown) {
    this.error = errorText(e);
    clearTimeout(this.#errorTimer);
    this.#errorTimer = setTimeout(() => (this.error = null), 5000);
  }

  /** Edit mode needs the parts of every feature; the rest of the app doesn't. */
  setWantTopology(on: boolean) {
    if (on === this.#wantTopology) return Promise.resolve();
    this.#wantTopology = on;
    if (!on) this.topology = [];
    return on ? this.refreshMesh() : Promise.resolve();
  }

  /** Resolves once the viewport's meshes match the document. */
  refreshMesh(): Promise<void> {
    if (this.#meshBusy) this.#meshAgain = true;
    else this.#meshDone = this.#fetchMesh();
    return this.#meshDone;
  }

  settled() {
    return this.#meshDone;
  }

  /** Coalesces: while a fetch runs, later changes cause one more fetch. */
  async #fetchMesh() {
    this.#meshBusy = true;
    try {
      do {
        this.#meshAgain = false;
        const t0 = performance.now();
        const [mesh, topology] = await Promise.all([api.docMesh(), this.#wantTopology ? api.docTopology() : []]);
        this.parts = decodeMesh(mesh);
        this.topology = this.#wantTopology ? topology : [];
        this.meshMs = performance.now() - t0;
      } while (this.#meshAgain);
    } catch (e) {
      this.#fail(e);
    } finally {
      this.#meshBusy = false;
    }
  }

  apply(label: string, edits: Edit[], mergeKey?: string) {
    return this.#take(api.docApply(label, edits, mergeKey));
  }

  /** A direct edit of a feature; calls with the same key are one drag and one undo step. */
  reshape(label: string, id: number, op: ShapeOp, mergeKey?: string) {
    return this.#take(api.docReshape(label, id, op, mergeKey));
  }

  /** Bakes everything into one editable shape per body. */
  async merge() {
    await this.#take(api.docMerge());
    this.selected = this.doc?.features[0]?.id ?? null;
  }

  async duplicate(id: number) {
    const i = this.doc?.features.findIndex((f) => f.id === id) ?? -1;
    const f = this.doc?.features[i];
    if (!f) return;
    const before = new Set(this.doc?.features.map((x) => x.id));
    const p = f.transform.position;
    const transform = { ...f.transform, position: [p[0] + 10, p[1] + 10, p[2]] as [number, number, number] };
    await this.apply(`Duplicate ${f.name}`, [{ type: "add", kind: f.kind, op: f.op, transform, index: i + 1 }]);
    const made = this.doc?.features.find((x) => !before.has(x.id));
    if (!made) return;
    if (f.pattern) await this.apply(`Duplicate ${f.name}`, [{ type: "setPattern", id: made.id, pattern: f.pattern }]);
    this.selected = made.id;
  }

  /** Makes a feature cut the rest of the part (or solid again). A cut only reaches what is before it, so it goes last. */
  subtract(id: number, on: boolean) {
    const f = this.doc?.features.find((x) => x.id === id);
    if (!f || !this.doc) return;
    const edits: Edit[] = [{ type: "setOp", id, op: on ? "cut" : "join" }];
    if (on) edits.push({ type: "reorder", id, index: this.doc.features.length - 1 });
    return this.apply(on ? `Subtract ${f.name}` : `Make ${f.name} solid`, edits);
  }

  /** End of a drag or typing burst: the next edit is a new undo step. */
  seal() {
    void api.docSeal();
  }

  undo() {
    return this.#take(api.docUndo());
  }

  redo() {
    return this.#take(api.docRedo());
  }

  newDoc(mode?: Mode) {
    this.selected = null;
    return this.#take(api.docNew(mode));
  }

  async add(kind: FeatureKind, position: [number, number, number], op: Op = "join", name?: string) {
    const before = new Set(this.doc?.features.map((f) => f.id));
    await this.apply(`Add ${name ?? kind.type}`, [{ type: "add", kind, op, name, transform: { position, rotation: [0, 0, 0] } }]);
    const made = this.doc?.features.find((f) => !before.has(f.id));
    if (made) this.selected = made.id;
  }

  /** Adds a hole centred on top of the selected solid (or the last one), else mid-plate. */
  async addHole(kind: FeatureKind, name?: string) {
    const solids = this.doc?.features.filter((f) => f.op !== "cut" && f.kind.type !== "hole") ?? [];
    const target = solids.find((f) => f.id === this.selected) ?? solids.at(-1);
    let at: [number, number, number] = [BED.x / 2, BED.y / 2, 0];
    if (target) {
      try {
        const b = await api.docFeatureBounds(target.id);
        if (b) at = [(b[0][0] + b[1][0]) / 2, (b[0][1] + b[1][1]) / 2, b[1][2]].map((v) => Math.round(v * 1000) / 1000) as typeof at;
      } catch (e) {
        this.#fail(e);
      }
    }
    return this.add(kind, at, "cut", name);
  }

  remove(id: number) {
    const f = this.doc?.features.find((x) => x.id === id);
    return this.apply(`Delete ${f?.name ?? "feature"}`, [{ type: "remove", id }]);
  }

  /** Moves a feature so its lowest point (or its centre) lands on the plate. */
  async arrange(id: number, how: "drop" | "center") {
    const f = this.doc?.features.find((x) => x.id === id);
    if (!f) return;
    try {
      const b = await api.docFeatureBounds(id);
      if (!b) return;
      const [lo, hi] = b;
      const p = [...f.transform.position] as [number, number, number];
      if (how === "drop") {
        p[2] -= lo[2];
      } else {
        p[0] += BED.x / 2 - (lo[0] + hi[0]) / 2;
        p[1] += BED.y / 2 - (lo[1] + hi[1]) / 2;
      }
      const round = (v: number) => Math.round(v * 1000) / 1000;
      await this.apply(how === "drop" ? `Place ${f.name} on plate` : `Center ${f.name}`, [
        { type: "setTransform", id, transform: { ...f.transform, position: p.map(round) as [number, number, number] } },
      ]);
    } catch (e) {
      this.#fail(e);
    }
  }

  #drag: {
    id: number;
    origin: [number, number, number];
    last: string;
    busy: boolean;
    next: [number, number] | null;
    done: boolean;
  } | null = null;

  /**
   * One step of a viewport drag: moves the feature by (dx, dy) mm from where the drag began,
   * snapped to `step` (0 = free). The whole drag is one undo step.
   */
  dragMove(id: number, dx: number, dy: number, step: number, done: boolean) {
    if (done) {
      if (this.#drag) this.#drag.done = true;
      void this.#pumpDrag();
      return;
    }
    const f = this.doc?.features.find((x) => x.id === id);
    if (!f) return;
    if (this.#drag?.id !== id || this.#drag.done)
      this.#drag = { id, origin: [...f.transform.position], last: "", busy: false, next: null, done: false };
    const snap = (v: number) => (step > 0 ? Math.round(v / step) * step : Math.round(v * 100) / 100);
    this.#drag.next = [snap(dx), snap(dy)];
    void this.#pumpDrag();
  }

  /** Sends at most one move at a time; the newest position wins. Seals the undo step once the drag ends. */
  async #pumpDrag() {
    const d = this.#drag;
    if (!d || d.busy) return;
    if (!d.next) {
      if (d.done) {
        this.#drag = null;
        if (d.last !== "") this.seal();
      }
      return;
    }
    const [dx, dy] = d.next;
    d.next = null;
    const key = `${dx},${dy}`;
    const f = this.doc?.features.find((x) => x.id === d.id);
    if (f && key !== (d.last || "0,0")) {
      const round = (v: number) => Math.round(v * 1000) / 1000;
      const position: [number, number, number] = [round(d.origin[0] + dx), round(d.origin[1] + dy), d.origin[2]];
      d.busy = true;
      try {
        await this.apply(`Move ${f.name}`, [{ type: "setTransform", id: d.id, transform: { ...f.transform, position } }], `move:${d.id}`);
        d.last = key;
      } finally {
        d.busy = false;
      }
    }
    void this.#pumpDrag();
  }

  mirror(id: number, axis: 0 | 1 | 2) {
    const f = this.doc?.features.find((x) => x.id === id);
    if (!f) return;
    const m = [...(f.transform.mirror ?? [false, false, false])] as [boolean, boolean, boolean];
    m[axis] = !m[axis];
    return this.apply(`Mirror ${f.name} ${"XYZ"[axis]}`, [{ type: "setTransform", id, transform: { ...f.transform, mirror: m } }]);
  }

  setMode(mode: Mode) {
    return this.apply(mode === "advanced" ? "Advanced mode" : "Simple mode", [{ type: "setMode", mode }]);
  }
}

export const docStore = new DocStore();
