<script lang="ts">
  import { docStore } from "../stores/doc.svelte";
  import { ui, type View } from "../stores/ui.svelte";
  import { edit } from "../stores/edit.svelte";
  import { files } from "../stores/files.svelte";

  const VIEWS: { id: View; label: string }[] = [
    { id: "model", label: "MODEL" },
    { id: "perf", label: "PERF TEST" },
    { id: "settings", label: "SETTINGS" },
  ];
  const st = $derived(docStore.state);
  const mod = typeof navigator !== "undefined" && /Mac/.test(navigator.platform) ? "⌘" : "Ctrl+";
</script>

<header class="top">
  <div class="brand">
    <span class="mark" aria-hidden="true"></span>
    <span class="word">SHIM</span>
  </div>
  <span class="doc">
    {docStore.doc?.name ?? ""}{#if st?.dirty}<span class="dot" title="Unsaved changes">•</span>{/if}
  </span>

  <div class="tabstrip" role="tablist" aria-label="Views">
    {#each VIEWS as v (v.id)}
      <button type="button" role="tab" aria-selected={ui.view === v.id} onclick={() => (ui.view = v.id)}>{v.label}</button>
    {/each}
  </div>

  <span class="spacer"></span>

  {#if ui.view === "model"}
    <div class="tabstrip choice" role="radiogroup" aria-label="Mode">
      {#each ["simple", "advanced"] as const as m (m)}
        <button type="button" role="radio" aria-checked={docStore.mode === m} onclick={() => void docStore.setMode(m)}>{m.toUpperCase()}</button>
      {/each}
    </div>
    <button type="button" class="btn ghost" disabled={!st?.canUndo} title={st?.undoLabel ? `Undo ${st.undoLabel} (${mod}Z)` : "Nothing to undo"} onclick={() => void edit.undo()}>UNDO</button>
    <button type="button" class="btn ghost" disabled={!st?.canRedo} title={st?.redoLabel ? `Redo ${st.redoLabel} (${mod}Shift+Z)` : "Nothing to redo"} onclick={() => void edit.undo(true)}>REDO</button>
    <div class="file">
      <button type="button" class="btn ghost" title="New ({mod}N)" onclick={() => void files.newDoc()}>NEW</button>
      <button type="button" class="btn ghost" title="Open a Shim 3MF ({mod}O)" onclick={() => void files.open()}>OPEN</button>
      <button type="button" class="btn ghost" title="Add an STL or 3MF mesh ({mod}I)" onclick={() => void files.importMesh()}>IMPORT</button>
      <button type="button" class="btn ghost" title={files.path ? `Save to ${files.path} (${mod}S)` : `Save as 3MF (${mod}S)`} onclick={() => void files.save()}>SAVE</button>
    </div>
    <select
      class="input export"
      aria-label="Export or send"
      onchange={(e) => {
        const v = e.currentTarget.value;
        e.currentTarget.value = "";
        if (v === "stl" || v === "3mf") void files.exportAs(v);
        else if (v === "bambu" || v === "orca") void files.send(v);
        else if (v === "saveAs") void files.save(true);
      }}
    >
      <option value="">EXPORT ▾</option>
      <option value="stl">STL… ({mod}E)</option>
      <option value="3mf">3MF mesh…</option>
      <option value="saveAs">Save as…</option>
      {#if files.slicers.includes("bambu")}<option value="bambu">Open in Bambu Studio</option>{/if}
      {#if files.slicers.includes("orca")}<option value="orca">Open in OrcaSlicer</option>{/if}
    </select>
    {#if files.slicers.length}
      <button type="button" class="btn primary" title="Save a 3MF and open it in your slicer" onclick={() => void files.send(files.slicers[0])}>
        SEND TO {files.slicers[0] === "bambu" ? "BAMBU" : "ORCA"}
      </button>
    {/if}
    {#if files.note}<span class="note mono">{files.note}</span>{/if}
  {/if}
</header>

<style>
  .file {
    display: flex;
    gap: var(--sp-2);
  }
  select.export {
    width: auto;
    font-family: var(--font-display);
    letter-spacing: 0.1em;
    font-size: var(--fs-xs);
  }
  .note {
    color: var(--text-1);
    font-size: var(--fs-xs);
  }
  .top {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-3) var(--sp-6);
    min-height: var(--topbar-h);
    padding: 4px var(--sp-6);
    flex: 0 0 auto;
    border-bottom: 1px solid var(--line);
    background: var(--bg-1);
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  /* The shim: a thin wedge. */
  .mark {
    width: 18px;
    height: 18px;
    background: var(--accent);
    clip-path: polygon(0 100%, 100% 100%, 100% 62%);
    box-shadow: var(--glow-accent);
  }
  .word {
    font-family: var(--font-display);
    font-weight: 700;
    font-size: var(--fs-lg);
    letter-spacing: 0.32em;
  }
  .doc {
    color: var(--text-1);
    min-width: 80px;
  }
  .dot {
    color: var(--magenta);
    margin-left: 4px;
  }
  .spacer {
    flex: 1;
  }
</style>
