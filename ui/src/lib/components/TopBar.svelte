<script lang="ts">
  import { docStore } from "../stores/doc.svelte";
  import { ui, type View } from "../stores/ui.svelte";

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
    <button type="button" class="btn ghost" disabled={!st?.canUndo} title={st?.undoLabel ? `Undo ${st.undoLabel} (${mod}Z)` : "Nothing to undo"} onclick={() => void docStore.undo()}>UNDO</button>
    <button type="button" class="btn ghost" disabled={!st?.canRedo} title={st?.redoLabel ? `Redo ${st.redoLabel} (${mod}Shift+Z)` : "Nothing to redo"} onclick={() => void docStore.redo()}>REDO</button>
    <button type="button" class="btn primary" disabled title="Export arrives in week 5">EXPORT STL</button>
  {/if}
</header>

<style>
  .top {
    display: flex;
    align-items: center;
    gap: var(--sp-6);
    height: var(--topbar-h);
    padding: 0 var(--sp-6);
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
