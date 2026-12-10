/**
 * The open document as the UI sees it. Every change is an edit sent to the
 * Rust core, which answers with the new state; the UI never edits the
 * document itself. Meshes are fetched as raw bytes after each change.
 */
import { api, errorText, type DocState, type Edit, type Face, type Feature, type FeatureKind, type Mode, type Op } from "../api";
import { decodeMesh, type Part } from "../mesh";
import { BED } from "../viewport/viewport";

class DocStore {
  state = $state<DocState | null>(null);
  selected = $state<number | null>(null);
  error = $state<string | null>(null);
  parts = $state.raw<Part[]>([]);
  /** Milliseconds the last mesh round trip took (evaluate + IPC + decode). */
  meshMs = $state(0);

  #meshBusy = false;
  #meshAgain = false;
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

  #fail(e: unknown) {
    this.error = errorText(e);
    clearTimeout(this.#errorTimer);
    this.#errorTimer = setTimeout(() => (this.error = null), 5000);
  }

  /** Coalesces: while a fetch runs, later changes cause one more fetch. */
  async refreshMesh() {
    if (this.#meshBusy) {
      this.#meshAgain = true;
      return;
    }
    this.#meshBusy = true;
    try {
      do {
        this.#meshAgain = false;
        const t0 = performance.now();
        this.parts = decodeMesh(await api.docMesh());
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

  #push: { face: Face | null; id: number | null; busy: boolean; next: number | null; done: boolean; ready: Promise<void> } | null = null;

  /**
   * Push/pull gesture. On start the face outline is fetched; once the drag passes a step a
   * feature is added, then its distance (and join/cut) follows the pointer. One undo step.
   */
  pushPull(phase: "start" | "move" | "end", body: number, tri: number, distance: number, step: number) {
    if (phase === "start") {
      const g = { face: null as Face | null, id: null as number | null, busy: false, next: null as number | null, done: false, ready: Promise.resolve() };
      g.ready = api
        .docFaceAt(body, tri)
        .then((f) => {
          g.face = f;
          if (!f) this.#fail("Only flat faces can be pushed or pulled");
        })
        .catch((e) => this.#fail(e));
      this.#push = g;
      return;
    }
    const g = this.#push;
    if (!g) return;
    if (phase === "end") g.done = true;
    else {
      const s = step > 0 ? step : 0.1;
      g.next = Math.round(distance / s) * s;
    }
    void g.ready.then(() => this.#pumpPush(g));
  }

  async #pumpPush(g: NonNullable<DocStore["push"]>) {
    if (g.busy || !g.face) return;
    if (g.next === null || Math.abs(g.next) < 0.01) {
      g.next = null;
      if (g.done) {
        if (g.id !== null) {
          this.seal();
          this.selected = g.id;
        }
        if (this.#push === g) this.#push = null;
      }
      return;
    }
    const d = Math.round(g.next * 1000) / 1000;
    g.next = null;
    g.busy = true;
    try {
      const op: Op = d < 0 ? "cut" : "join";
      if (g.id === null) {
        const before = new Set(this.doc?.features.map((f) => f.id));
        const kind: FeatureKind = { type: "extrude", profile: g.face.profile, distance: d };
        const transform = { position: g.face.position, rotation: g.face.rotation };
        await this.apply(d < 0 ? "Push face" : "Pull face", [{ type: "add", kind, op, transform }], "pushpull");
        g.id = this.doc?.features.find((f) => !before.has(f.id))?.id ?? null;
      } else {
        const f = this.doc?.features.find((x) => x.id === g.id);
        if (f && f.kind.type === "extrude" && f.kind.distance !== d) {
          const edits: Edit[] = [{ type: "setKind", id: f.id, kind: { ...f.kind, distance: d } }];
          if (f.op !== op) edits.push({ type: "setOp", id: f.id, op });
          await this.apply(d < 0 ? "Push face" : "Pull face", edits, "pushpull");
        }
      }
    } finally {
      g.busy = false;
    }
    void this.#pumpPush(g);
  }

  get push() {
    return this.#push;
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
