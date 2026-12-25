<script lang="ts">
  import Icon from "./Icon.svelte";
  import ShapePicture from "./ShapePicture.svelte";
  import { docStore } from "../stores/doc.svelte";
  import type { Feature } from "../api";
  import { specOf } from "../templates";

  const features = $derived(docStore.doc?.features ?? []);
  const advanced = $derived(docStore.mode === "advanced");
  let renaming = $state<number | null>(null);

  function summary(f: Feature): string {
    const k = f.kind;
    switch (k.type) {
      case "box":
        return k.size.map((v) => +v.toFixed(2)).join(" × ");
      case "cylinder":
        return `⌀ ${+(k.radius * 2).toFixed(2)} × ${+k.height.toFixed(2)}`;
      case "sphere":
        return `⌀ ${+(k.radius * 2).toFixed(2)}`;
      case "cone":
        return `⌀ ${+(k.radiusBottom * 2).toFixed(2)} → ${+(k.radiusTop * 2).toFixed(2)} × ${+k.height.toFixed(2)}`;
      case "wedge":
        return k.size.map((v) => +v.toFixed(2)).join(" × ");
      case "tube":
        return `⌀ ${+(k.outerRadius * 2).toFixed(2)} / ${+(k.innerRadius * 2).toFixed(2)} × ${+k.height.toFixed(2)}`;
      case "mesh":
        return `${k.source}${k.scale !== 1 ? ` · ${+(k.scale * 100).toFixed(1)} %` : ""}`;
      case "shape":
        return `${k.solid.faces.length} faces, edited`;
      case "extrude":
        return `${k.distance < 0 ? "in" : "out"} ${+Math.abs(k.distance).toFixed(2)} mm`;
      case "template":
        return f.name === specOf(k.part).label ? "template" : specOf(k.part).label;
      case "text":
        return `“${k.text.split("\n")[0]}” ${+k.size.toFixed(2)} mm`;
      case "hole":
        return `⌀ ${+k.diameter.toFixed(2)} ${k.through ? "through" : `× ${+k.depth.toFixed(2)}`}${k.head.type === "plain" ? "" : ` · ${k.head.type === "nutTrap" ? "nut" : k.head.type}`}`;
    }
  }

  function rename(f: Feature, name: string) {
    renaming = null;
    if (name.trim() && name.trim() !== f.name) void docStore.apply(`Rename ${f.name}`, [{ type: "rename", id: f.id, name }]);
  }

  function focusSelect(node: HTMLInputElement) {
    node.focus();
    node.select();
  }
</script>

<section class="card list" aria-label="Your shapes">
  <h2>Your shapes{#if features.length}<span class="count">{features.length}</span>{/if}</h2>
  {#if features.length === 0}
    <div class="empty">
      <p class="muted">Nothing on the plate yet. Pick a shape above and it lands in the middle.</p>
    </div>
  {:else}
    <ol>
      {#each features as f, i (f.id)}
        <li class:on={docStore.selected === f.id} class:off={f.suppressed}>
          <button type="button" class="row" title="Double-click to rename" onclick={() => (docStore.selected = f.id)} ondblclick={() => (renaming = f.id)}>
            <span class="pic"><ShapePicture name={f.kind.type === "template" ? f.kind.part.name : f.kind.type} cut={f.op === "cut" && f.kind.type !== "hole"} /></span>
            <span class="text">
              {#if renaming === f.id}
                <input
                  class="input"
                  value={f.name}
                  use:focusSelect
                  onclick={(e) => e.stopPropagation()}
                  onblur={(e) => rename(f, e.currentTarget.value)}
                  onkeydown={(e) => {
                    if (e.key === "Enter") e.currentTarget.blur();
                    if (e.key === "Escape") renaming = null;
                  }}
                />
              {:else}
                <span class="name clip">{f.name}</span>
              {/if}
              <span class="meta clip">{#if f.op === "cut" && f.kind.type !== "hole"}<span class="cut">cuts</span>{" · "}{:else if f.op === "intersect"}{"overlap · "}{:else if f.op === "new"}{"separate · "}{/if}{summary(f)}</span>
            </span>
          </button>
          <span class="tools">
            {#if advanced}
              <button type="button" class="tool" aria-label="Move up" title="Move up" disabled={i === 0} onclick={() => void docStore.apply(`Move ${f.name}`, [{ type: "reorder", id: f.id, index: i - 1 }])}><Icon name="up" size={16} /></button>
              <button type="button" class="tool" aria-label="Move down" title="Move down" disabled={i === features.length - 1} onclick={() => void docStore.apply(`Move ${f.name}`, [{ type: "reorder", id: f.id, index: i + 1 }])}><Icon name="down" size={16} /></button>
            {/if}
            <button
              type="button"
              class="tool"
              class:stay={f.suppressed}
              aria-label={f.suppressed ? "Show" : "Hide"}
              title={f.suppressed ? "Show" : "Hide (leaves it out of the part)"}
              aria-pressed={f.suppressed}
              onclick={() => void docStore.apply(f.suppressed ? `Show ${f.name}` : `Hide ${f.name}`, [{ type: "setSuppressed", id: f.id, suppressed: !f.suppressed }])}
            ><Icon name={f.suppressed ? "hidden" : "eye"} size={18} /></button>
            <button type="button" class="tool del" aria-label="Delete" title="Delete" onclick={() => void docStore.remove(f.id)}><Icon name="trash" size={18} /></button>
          </span>
        </li>
      {/each}
    </ol>
  {/if}
</section>

<style>
  .list {
    flex: 1 1 auto;
    display: flex;
    flex-direction: column;
    min-height: 150px;
    padding: 14px 8px 8px;
    overflow: hidden;
  }
  h2 {
    display: flex;
    align-items: baseline;
    gap: 8px;
    margin: 0 8px 8px;
    font-size: var(--fs-lg);
    font-weight: 800;
  }
  .count {
    color: var(--ink-2);
    font-size: var(--fs-sm);
    font-weight: 700;
  }
  .empty {
    padding: 0 8px;
  }
  .empty p {
    margin: 0;
  }
  ol {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-height: 0;
    overflow-y: auto;
  }
  li {
    position: relative;
    display: flex;
    flex: none;
    align-items: center;
    border-radius: 14px;
  }
  li:hover {
    background: var(--sunk);
  }
  li.on {
    background: var(--accent-soft);
  }
  li.off .pic,
  li.off .text {
    opacity: 0.45;
  }
  .row {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 8px;
    border: 0;
    border-radius: 14px;
    background: none;
    text-align: left;
  }
  .pic {
    flex: none;
    width: 32px;
    height: 30px;
  }
  .text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    line-height: 1.3;
  }
  .name {
    font-weight: 700;
  }
  .meta {
    color: var(--ink-2);
    font-size: var(--fs-xs);
  }
  .cut {
    color: var(--cut);
    font-weight: 700;
  }
  .text .input {
    width: 100%;
  }
  /* Row buttons show on the row being pointed at or worked on, so the list stays calm. */
  .tools {
    display: flex;
    padding-right: 6px;
  }
  .tool {
    display: none;
    place-items: center;
    width: 26px;
    height: 28px;
    padding: 0;
    border: 0;
    border-radius: 8px;
    background: none;
    color: var(--ink-2);
  }
  li:hover .tool,
  li:focus-within .tool,
  li.on .tool,
  .tool.stay {
    display: grid;
  }
  .tool:hover:not(:disabled) {
    background: var(--card);
    color: var(--ink);
  }
  .tool.del:hover {
    color: var(--danger);
  }
  .tool:disabled {
    opacity: 0.3;
  }
</style>
