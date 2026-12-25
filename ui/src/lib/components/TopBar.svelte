<script lang="ts">
  import Icon from "./Icon.svelte";
  import Menu, { type MenuItem } from "./Menu.svelte";
  import { docStore } from "../stores/doc.svelte";
  import { ui } from "../stores/ui.svelte";
  import { edit } from "../stores/edit.svelte";
  import { files } from "../stores/files.svelte";

  const st = $derived(docStore.state);
  const mac = typeof navigator !== "undefined" && /Mac/.test(navigator.platform);
  const mod = mac ? "⌘" : "Ctrl+";
  const shift = mac ? "⇧⌘" : "Ctrl+Shift+";
  const advanced = $derived(docStore.mode === "advanced");
  const slicerName = { bambu: "Bambu Studio", orca: "OrcaSlicer" } as const;

  const FILE: MenuItem[] = [
    { label: "New", hint: `${mod}N`, run: () => void files.newDoc() },
    { label: "Open…", hint: `${mod}O`, run: () => void files.open() },
    { label: "Add a mesh (STL, 3MF)…", hint: `${mod}I`, run: () => void files.importMesh() },
    { label: "Save", hint: `${mod}S`, run: () => void files.save(), divide: true },
    { label: "Save as…", hint: `${shift}S`, run: () => void files.save(true) },
  ];
  const share = $derived<MenuItem[]>([
    { label: "STL file…", hint: `${mod}E`, run: () => void files.exportAs("stl") },
    { label: "3MF mesh…", run: () => void files.exportAs("3mf") },
    ...files.slicers.slice(1).map((s, i) => ({ label: `Open in ${slicerName[s]}`, divide: i === 0, run: () => void files.send(s) })),
  ]);
</script>

<header class="top">
  {#if ui.view === "model"}
    <div class="card group">
      <svg class="mark" viewBox="0 0 32 32" aria-hidden="true">
        <rect width="32" height="32" rx="10" fill="var(--accent)" />
        <path d="M7.6 21.3 23.4 10.8a1 1 0 0 1 1.6.8v9.9a1.5 1.5 0 0 1-1.5 1.5H8.1a.95.95 0 0 1-.5-1.7Z" fill="var(--part)" />
      </svg>
      <span class="doc clip" title={files.path ?? "Not saved yet"}>{docStore.doc?.name ?? ""}</span>
      {#if st?.dirty}<span class="dot" title="Unsaved changes"></span>{/if}
      <Menu label="File" items={FILE} />
      <button type="button" class="btn plain icon" aria-label="Save" title="Save ({mod}S)" onclick={() => void files.save()}><Icon name="save" /></button>
    </div>
    <div class="card group">
      <button type="button" class="btn plain icon" aria-label="Undo" disabled={!st?.canUndo} title={st?.undoLabel ? `Undo ${st.undoLabel} (${mod}Z)` : "Nothing to undo"} onclick={() => void edit.undo()}><Icon name="undo" /></button>
      <button type="button" class="btn plain icon" aria-label="Redo" disabled={!st?.canRedo} title={st?.redoLabel ? `Redo ${st.redoLabel} (${shift}Z)` : "Nothing to redo"} onclick={() => void edit.undo(true)}><Icon name="redo" /></button>
    </div>

    <span class="spacer"></span>

    <div class="card group">
      <label class="toggle more" title="Shows rotation fields, hardware pockets and finer settings">
        <span>Advanced</span>
        <input type="checkbox" checked={advanced} onchange={(e) => void docStore.setMode(e.currentTarget.checked ? "advanced" : "simple")} />
      </label>
      <button type="button" class="btn plain icon" aria-label="Settings" title="Settings" onclick={() => (ui.view = "settings")}><Icon name="gear" /></button>
    </div>
    <div class="card group">
      <Menu label="Export" icon="share" items={share} align="right" primary={!files.slicers.length} />
      {#if files.slicers.length}
        <button type="button" class="btn primary" title="Save a 3MF and open it in {slicerName[files.slicers[0]]}" onclick={() => void files.send(files.slicers[0])}>Open in {slicerName[files.slicers[0]]}</button>
      {/if}
    </div>
  {:else}
    <button type="button" class="btn back" onclick={() => (ui.view = ui.view === "perf" ? "settings" : "model")}>
      <Icon name="back" />{ui.view === "perf" ? "Settings" : "Back to your part"}
    </button>
    <h1>{ui.view === "perf" ? "Speed test" : "Settings"}</h1>
  {/if}
</header>

<style>
  .top {
    position: relative;
    z-index: 10;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
    flex: none;
    padding: var(--edge) var(--edge) 0;
    /* The gaps between the cards belong to the model behind them. */
    pointer-events: none;
  }
  .top > * {
    pointer-events: auto;
  }
  .spacer {
    flex: 1;
    pointer-events: none;
  }
  .group {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 6px;
    border-radius: 18px;
  }
  .mark {
    width: var(--ctl-h);
    height: var(--ctl-h);
    flex: none;
  }
  .doc {
    max-width: 200px;
    padding: 0 4px 0 6px;
    font-weight: 800;
    font-size: var(--fs-lg);
  }
  .dot {
    width: 8px;
    height: 8px;
    margin-right: 4px;
    border-radius: 50%;
    background: var(--part);
  }
  .more {
    padding: 0 8px 0 10px;
    font-size: var(--fs-sm);
  }
  .back {
    background: var(--card);
    box-shadow: var(--shadow-card);
    padding-left: 8px;
  }
  h1 {
    margin: 0 0 0 8px;
    font-size: var(--fs-xl);
    font-weight: 800;
    letter-spacing: -0.01em;
  }
</style>
