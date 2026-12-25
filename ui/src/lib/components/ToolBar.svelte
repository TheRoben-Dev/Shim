<script lang="ts">
  import AmountBar from "./AmountBar.svelte";
  import Icon, { type IconName } from "./Icon.svelte";
  import { docStore } from "../stores/doc.svelte";
  import { edit, type EditMode, type Tool } from "../stores/edit.svelte";
  import type { Filter } from "../viewport/editor";

  const MODES: { id: EditMode; label: string; hint: string }[] = [
    { id: "shape", label: "Whole shape", hint: "Move, turn and combine whole shapes (Tab)" },
    { id: "edit", label: "Faces & edges", hint: "Drag faces, edges and corners (Tab, or double-click a shape)" },
  ];
  const FILTERS: { id: Filter; label: string; key: string }[] = [
    { id: "any", label: "Anything", key: "0" },
    { id: "corner", label: "Corners", key: "1" },
    { id: "edge", label: "Edges", key: "2" },
    { id: "face", label: "Faces", key: "3" },
  ];
  const TOOLS: { id: Tool; label: string; key: string; hint: string }[] = [
    { id: "move", label: "Move", key: "G", hint: "Drag what you pick, or an arrow for one direction" },
    { id: "rotate", label: "Rotate", key: "R", hint: "Drag a ring; 15° steps, Shift for free" },
    { id: "scale", label: "Scale", key: "S", hint: "Drag a handle; the middle one scales evenly" },
    { id: "extrude", label: "Extrude", key: "E", hint: "Drag a face: out adds material, in cuts a pocket" },
    { id: "inset", label: "Inset", key: "I", hint: "Drag a face towards its middle for a smaller face inside it" },
    { id: "bevel", label: "Bevel", key: "B", hint: "Drag an edge to round it or cut it flat" },
    { id: "cut", label: "Loop cut", key: "C", hint: "Click an edge to add a ring of new edges around the shape" },
  ];

  const f = $derived(docStore.selectedFeature);
  const tools = $derived(edit.mode === "shape" ? TOOLS.slice(0, 3) : TOOLS);
  const cut = $derived(f?.op === "cut");
  const several = $derived((docStore.doc?.features.filter((x) => !x.suppressed).length ?? 0) > 1);

  const hint = $derived.by(() => {
    if (edit.mode === "shape") {
      if (!docStore.doc?.features.length) return "Pick a shape on the left to start";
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

{#snippet tool(icon: IconName, label: string, title: string, run: () => void, pressed?: boolean)}
  <button type="button" class="tool" aria-pressed={pressed} {title} onclick={run}>
    <Icon name={icon} size={22} />
    <span>{label}</span>
  </button>
{/snippet}

<p class="hint card">
  {#if edit.locked}
    This one follows its settings.
    <button type="button" class="btn small" title="Turns it into a plain shape: every face and edge can be edited, its settings go away. Undo brings them back." onclick={() => void edit.makeEditable()}>Make editable</button>
  {:else}
    {hint}
  {/if}
</p>

<div class="dock">
  <AmountBar />
  <div class="card bar">
    <div class="modes">
      <div class="seg" role="radiogroup" aria-label="What to work on">
        {#each MODES as m (m.id)}
          <button type="button" role="radio" aria-checked={edit.mode === m.id} title={m.hint} onclick={() => void edit.setMode(m.id)}>{m.label}</button>
        {/each}
      </div>
      {#if edit.mode === "edit"}
        <div class="seg picks" role="radiogroup" aria-label="What can be picked">
          {#each FILTERS as x (x.id)}
            <button type="button" role="radio" aria-checked={edit.picks === x.id} title={`Pick ${x.id === "any" ? "whatever is nearest" : `${x.label.toLowerCase()} only`} (${x.key})`} onclick={() => edit.setFilter(x.id)}>{x.label}</button>
          {/each}
        </div>
      {/if}
    </div>
    <div class="tools" role="toolbar" aria-label="Tools">
      {#each tools as t (t.id)}
        {@render tool(t.id, t.label, `${t.hint} (${t.key})`, () => void edit.setTool(t.id), edit.tool === t.id)}
      {/each}
    </div>
    {#if edit.mode === "shape" && f}
      <div class="tools" role="toolbar" aria-label="Combine">
        {@render tool("subtract", "Subtract", cut ? "Make it solid again" : "Cut this shape out of everything else", () => void docStore.subtract(f.id, !cut), cut)}
        {@render tool("copy", "Duplicate", "Copy this shape (Shift+D)", () => void docStore.duplicate(f.id))}
        {#if several}
          {@render tool("merge", "Merge all", "Bake all shapes and holes into one, so the edges where they meet can be edited too. Their size fields go away; Undo brings them back.", () => void edit.merge())}
        {/if}
      </div>
    {/if}
  </div>
</div>

<style>
  .hint {
    position: absolute;
    top: 0;
    left: 50%;
    transform: translateX(-50%);
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 10px;
    width: max-content;
    max-width: 100%;
    min-height: 34px;
    margin: 0;
    padding: 4px 16px;
    border-radius: 17px;
    color: var(--ink-2);
    font-size: var(--fs-sm);
    font-weight: 600;
    text-align: center;
  }
  .hint .btn {
    margin-right: -10px;
    min-height: 26px;
  }
  .dock {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    pointer-events: none;
  }
  .dock > :global(*) {
    pointer-events: auto;
  }
  .bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: center;
    gap: 6px 14px;
    max-width: 100%;
    padding: 8px 10px;
  }
  .modes {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
  .picks > button {
    padding: 0 7px;
    min-height: 24px;
    font-size: var(--fs-xs);
  }
  .tools {
    display: flex;
    gap: 2px;
  }
  .tools + .tools {
    padding-left: 14px;
    border-left: 1px solid var(--line);
  }
  .tool {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 3px;
    min-width: calc(58px * var(--ui-scale));
    padding: 8px 5px 6px;
    border: 0;
    border-radius: 14px;
    background: none;
    color: var(--ink-2);
    font-size: var(--fs-xs);
    font-weight: 700;
    white-space: nowrap;
    transition: background var(--dur) var(--ease);
  }
  .tool:hover {
    background: var(--sunk);
    color: var(--ink);
  }
  .tool[aria-pressed="true"] {
    background: var(--accent);
    color: var(--on-accent);
  }
</style>
