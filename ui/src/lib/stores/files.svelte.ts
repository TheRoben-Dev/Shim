/**
 * Open, save, export and send to slicer, with the desktop's native file dialogs.
 */
import { ask, open, save } from "@tauri-apps/plugin-dialog";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { api, errorText, inApp, type Slicer } from "../api";
import { docStore } from "./doc.svelte";
import { settings } from "./settings.svelte";

const SHIM_3MF = [{ name: "Shim part (3MF)", extensions: ["3mf"] }];

class Files {
  path = $state<string | null>(null);
  slicers = $state<Slicer[]>([]);
  /** Last action's result, shown briefly. */
  note = $state<string | null>(null);
  #noteTimer: ReturnType<typeof setTimeout> | undefined;

  async init() {
    if (!inApp) return;
    const win = getCurrentWindow();
    // Ask before closing over unsaved work.
    void win.onCloseRequested(async (e) => {
      if (docStore.state?.dirty && !(await this.#canDiscard())) e.preventDefault();
    });
    // Window title: document name, with a dot while unsaved.
    $effect.root(() => {
      $effect(() => {
        const name = docStore.doc?.name ?? "Untitled";
        void win.setTitle(`${docStore.state?.dirty ? "• " : ""}${name} — Shim`);
      });
    });
    this.path = await api.docPath();
    this.slicers = await api.slicers().catch(() => []);
  }

  #say(text: string) {
    this.note = text;
    clearTimeout(this.#noteTimer);
    this.#noteTimer = setTimeout(() => (this.note = null), 4000);
  }

  #fail(e: unknown) {
    docStore.error = errorText(e);
  }

  /** True when it's fine to drop the open document. */
  async #canDiscard() {
    if (!docStore.state?.dirty || !inApp) return true;
    return ask(`“${docStore.doc?.name}” has unsaved changes. Discard them?`, { title: "Shim", kind: "warning", okLabel: "Discard", cancelLabel: "Keep" });
  }

  async newDoc() {
    if (!(await this.#canDiscard())) return;
    await docStore.newDoc(settings.value.defaultMode);
    this.path = null;
  }

  async open() {
    try {
      if (!(await this.#canDiscard())) return;
      const path = await open({ multiple: false, directory: false, filters: SHIM_3MF });
      if (typeof path !== "string") return;
      const r = await api.docOpen(path);
      docStore.selected = null;
      docStore.state = r.state;
      void docStore.refreshMesh();
      this.path = r.path;
    } catch (e) {
      this.#fail(e);
    }
  }

  /** Adds an STL or 3MF as an editable solid (move, rotate, scale, cut holes into it). */
  async importMesh() {
    try {
      const path = await open({ multiple: false, directory: false, filters: [{ name: "Mesh", extensions: ["stl", "3mf"] }] });
      if (typeof path !== "string") return;
      const before = new Set(docStore.doc?.features.map((f) => f.id));
      docStore.state = await api.docImport(path);
      void docStore.refreshMesh();
      docStore.selected = docStore.doc?.features.find((f) => !before.has(f.id))?.id ?? null;
    } catch (e) {
      this.#fail(e);
    }
  }

  async save(as = false) {
    try {
      let path = as ? null : this.path;
      if (!path) {
        path = await save({ defaultPath: `${docStore.doc?.name ?? "Untitled"}.3mf`, filters: SHIM_3MF });
        if (!path) return;
        if (!path.toLowerCase().endsWith(".3mf")) path += ".3mf";
      }
      const r = await api.docSave(path);
      docStore.state = r.state;
      this.path = r.path;
      this.#say("Saved");
    } catch (e) {
      this.#fail(e);
    }
  }

  async exportAs(format: "stl" | "3mf") {
    try {
      let path = await save({
        defaultPath: `${docStore.doc?.name ?? "Untitled"}.${format}`,
        filters: [{ name: format === "stl" ? "STL mesh" : "3MF mesh", extensions: [format] }],
      });
      if (!path) return;
      if (!path.toLowerCase().endsWith(`.${format}`)) path += `.${format}`;
      await api.docExport(path, format);
      this.#say(`Exported ${format.toUpperCase()}`);
    } catch (e) {
      this.#fail(e);
    }
  }

  async send(slicer: Slicer) {
    try {
      await api.sendToSlicer(slicer);
      this.#say(`Opening in ${slicer === "bambu" ? "Bambu Studio" : "OrcaSlicer"}…`);
    } catch (e) {
      this.#fail(e);
    }
  }
}

export const files = new Files();
