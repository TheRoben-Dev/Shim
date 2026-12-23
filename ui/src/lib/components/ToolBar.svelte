<script lang="ts">
  import { docStore } from "../stores/doc.svelte";
  import { edit, type EditMode, type Tool } from "../stores/edit.svelte";
  import type { Filter } from "../viewport/editor";

  const MODES: { id: EditMode; label: string; hint: string }[] = [
    { id: "shape", label: "SHAPE", hint: "Move, turn and combine whole shapes (Tab)" },
    { id: "edit", label: "EDIT", hint: "Drag faces, edges and corners (Tab, or double-click a shape)" },
  ];
  const FILTERS: { id: Filter; label: string; key: string }[] = [
    { id: "any", label: "ANY", key: "0" },
    { id: "corner", label: "CORNER", key: "1" },
    { id: "edge", label: "EDGE", key: "2" },
    { id: "face", label: "FACE", key: "3" },
  ];
  /** Icons are drawn on a 16 px grid. */
  const TOOLS: { id: Tool; label: string; key: string; hint: string; icon: string }[] = [
    { id: "move", label: "Move", key: "G", hint: "Drag what you pick, or an arrow for one direction", icon: "M8 1v14M1 8h14M6 3l2-2 2 2M6 13l2 2 2-2M3 6L1 8l2 2M13 6l2 2-2 2" },
    { id: "rotate", label: "Rotate", key: "R", hint: "Drag a ring; 15° steps, Shift for free", icon: "M13.5 8a5.5 5.5 0 1 1-1.8-4.1M12 1v3.2H8.8" },
    { id: "scale", label: "Scale", key: "S", hint: "Drag a handle; the middle one scales evenly", icon: "M2 9v5h5M2 14l6-6M7 2h7v7H7z" },
    { id: "extrude", label: "Extrude", key: "E", hint: "Drag a face: out adds material, in cuts a pocket", icon: "M2 10v4h12v-4M4 10h8M8 10V2M5.5 4.5L8 2l2.5 2.5" },
    { id: "inset", label: "Inset", key: "I", hint: "Drag a face towards its middle for a smaller face inside it", icon: "M2 2h12v12H2zM5 5h6v6H5z" },
    { id: "bevel", label: "Bevel", key: "B", hint: "Drag an edge to round it or cut it flat", icon: "M2 14V7a5 5 0 0 1 5-5h7M2 14h12V2" },
    { id: "cut", label: "Loop cut", key: "C", hint: "Click an edge to add a ring of new edges around the shape", icon: "M2 3h12v10H2zM8 1v14" },
  ];

  const f = $derived(docStore.selectedFeature);
  const tools = $derived(edit.mode === "shape" ? TOOLS.slice(0, 3) : TOOLS);
  const cut = $derived(f?.op === "cut");
  const several = $derived((docStore.doc?.features.filter((x) => !x.suppressed).length ?? 0) > 1);

  const hint = $derived.by(() => {
    if (edit.mode === "shape") {
      if (!docStore.doc?.features.length) return "Add a shape on the left to start";
      return f ? "Drag it or its handles · double-click to edit faces, edges, corners" : "Click a shape to pick it · double-click to edit faces, edges, corners";
    }
    const more = " · Shift-click picks more";
    switch (edit.tool) {
      case "move":
        return edit.selection ? `Drag it, or an arrow for one direction${more}` : "Point at a face, edge or corner and drag it";
      case "rotate":
      case "scale":
        return edit.selection ? `Drag a handle to ${edit.tool} it${more}` : `Click a face, edge or corner to ${edit.tool}`;
      case "extrude":
        return "Drag a face out to add material, in to cut a pocket";
      case "inset":
        return `Drag a face towards its middle${more}`;
      case "bevel":
        return `Drag an edge to round it${more}`;
      case "cut":
        return "Click an edge to add a ring of edges there, then drag the ring";
    }
  });
</script>

<div class="bar">
  <div class="tabstrip choice modes" role="radiogroup" aria-label="What to work on">
    {#each MODES as m (m.id)}
      <button type="button" role="radio" aria-checked={edit.mode === m.id} title={m.hint} onclick={() => void edit.setMode(m.id)}>{m.label}</button>
    {/each}
  </div>

  {#if edit.mode === "edit"}
    <div class="filters" role="radiogroup" aria-label="What can be picked">
      {#each FILTERS as x (x.id)}
        <button type="button" role="radio" aria-checked={edit.picks === x.id} title={`Pick ${x.id === "any" ? "whatever is nearest" : `${x.label.toLowerCase()}s only`} (${x.key})`} onclick={() => edit.setFilter(x.id)}>{x.label}</button>
      {/each}
    </div>
  {/if}

  <div class="group" role="toolbar" aria-label="Tools" aria-orientation="vertical">
    {#each tools as t (t.id)}
      <button type="button" class="tool" aria-pressed={edit.tool === t.id} title={`${t.hint} (${t.key})`} onclick={() => void edit.setTool(t.id)}>
        <svg viewBox="0 0 16 16" aria-hidden="true"><path d={t.icon} /></svg>
        <span>{t.label}</span>
        <kbd>{t.key}</kbd>
      </button>
    {/each}
  </div>

  {#if edit.mode === "shape" && f}
    <div class="group" role="toolbar" aria-label="Combine" aria-orientation="vertical">
      <button type="button" class="tool" aria-pressed={cut} title={cut ? "Make it solid again" : "Cut this shape out of everything else"} onclick={() => void docStore.subtract(f.id, !cut)}>
        <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M10 6V2H2v8h4M6 6h8v8H6z" stroke-dasharray={cut ? "none" : "2 1.5"} /></svg>
        <span>{cut ? "Subtracted" : "Subtract"}</span>
      </button>
      <button type="button" class="tool" title="Copy this shape (Shift+D)" onclick={() => void docStore.duplicate(f.id)}>
        <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M2 2h8v8H2zM6 12v2h8V6h-2" /></svg>
        <span>Duplicate</span>
      </button>
      {#if several}
        <button
          type="button"
          class="tool"
          title="Bake all shapes and holes into one, so the edges where they meet can be edited too. Their size fields go away; Undo brings them back."
          onclick={() => void edit.merge()}
        >
          <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M2 2h8v4h4v8H6v-4H2z" /></svg>
          <span>Merge all</span>
        </button>
      {/if}
    </div>
  {/if}
</div>

<p class="hint">
  {#if edit.locked}
    This one follows its settings.
    <button type="button" class="btn tiny" title="Turns it into a plain shape: every face and edge can be edited, its settings go away. Undo brings them back." onclick={() => void edit.makeEditable()}>MAKE EDITABLE</button>
  {:else}
    {hint}
  {/if}
</p>

<style>
  .bar {
    position: absolute;
    top: 8px;
    left: 8px;
    width: 132px;
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
  }
  .modes,
  .filters,
  .group {
    background: color-mix(in srgb, var(--bg-1) 90%, transparent);
  }
  .modes {
    display: flex;
  }
  .modes > button {
    flex: 1;
    justify-content: center;
  }
  .filters {
    display: grid;
    grid-template-columns: 1fr 1fr;
    border: 1px solid var(--line);
  }
  .filters button {
    min-height: var(--ctl-h-sm);
    border: 0;
    background: none;
    color: var(--text-1);
    font-family: var(--font-display);
    font-weight: 600;
    font-size: var(--fs-xs);
    letter-spacing: 0.1em;
    cursor: pointer;
  }
  .filters button:hover {
    color: var(--text-0);
  }
  .filters button[aria-checked="true"] {
    color: var(--text-0);
    background: color-mix(in srgb, var(--magenta) 16%, transparent);
  }
  .group {
    display: flex;
    flex-direction: column;
    border: 1px solid var(--line);
  }
  .tool {
    display: grid;
    grid-template-columns: 16px 1fr auto;
    align-items: center;
    gap: var(--sp-4);
    min-height: var(--hit);
    padding: 0 var(--sp-3) 0 var(--sp-4);
    border: 0;
    background: none;
    color: var(--text-1);
    font-family: var(--font-display);
    font-weight: 600;
    font-size: var(--fs-sm);
    letter-spacing: 0.04em;
    text-align: left;
    cursor: pointer;
  }
  .tool:hover {
    color: var(--text-0);
    background: var(--bg-2);
  }
  .tool[aria-pressed="true"] {
    color: var(--text-0);
    background: color-mix(in srgb, var(--magenta) 16%, transparent);
    box-shadow: inset 2px 0 0 var(--magenta);
  }
  svg {
    width: 16px;
    height: 16px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.4;
  }
  .hint {
    position: absolute;
    top: 8px;
    left: 152px;
    right: 64px;
    margin: 0;
    min-height: var(--ctl-h-sm);
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: center;
    gap: var(--sp-4);
    color: var(--text-1);
    font-size: var(--fs-sm);
    text-align: center;
    pointer-events: none;
  }
  .hint .btn {
    pointer-events: auto;
  }
</style>
