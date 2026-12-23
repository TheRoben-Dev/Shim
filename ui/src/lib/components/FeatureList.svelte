<script lang="ts">
  import Panel from "./Panel.svelte";
  import { docStore } from "../stores/doc.svelte";
  import type { Feature, FeatureKind } from "../api";
  import { BED } from "../viewport/viewport";
  import { settings } from "../stores/settings.svelte";
  import { HARDWARE, HARDWARE_GROUPS, SCREWS, holeFor } from "../holes";
  import { TEMPLATES, specOf, templateKind } from "../templates";

  async function addTemplate(e: Event & { currentTarget: HTMLSelectElement }) {
    const t = TEMPLATES.find((x) => x.name === e.currentTarget.value);
    e.currentTarget.value = "";
    if (!t) return;
    await docStore.add(templateKind(t, settings.value.fit), [0, 0, 0]);
    if (docStore.selected !== null) await docStore.arrange(docStore.selected, "center");
  }

  function addHardware(e: Event & { currentTarget: HTMLSelectElement }) {
    const h = HARDWARE.find((x) => x.name === e.currentTarget.value);
    e.currentTarget.value = "";
    if (h) void docStore.addHole(h.kind(settings.value.fit), h.name);
  }

  const cx = BED.x / 2;
  const cy = BED.y / 2;
  const PRIMITIVES: { label: string; kind: FeatureKind; at: [number, number, number] }[] = [
    { label: "Box", kind: { type: "box", size: [20, 20, 20] }, at: [cx - 10, cy - 10, 0] },
    { label: "Cylinder", kind: { type: "cylinder", radius: 10, height: 20, segments: 64 }, at: [cx, cy, 0] },
    { label: "Sphere", kind: { type: "sphere", radius: 10, segments: 48 }, at: [cx, cy, 10] },
    { label: "Cone", kind: { type: "cone", radiusBottom: 10, radiusTop: 0, height: 20, segments: 64 }, at: [cx, cy, 0] },
    { label: "Wedge", kind: { type: "wedge", size: [20, 20, 10] }, at: [cx - 10, cy - 10, 0] },
    { label: "Text", kind: { type: "text", text: "Shim", size: 10, height: 2, font: "sans", align: "center" }, at: [cx, cy, 0] },
    { label: "Tube", kind: { type: "tube", outerRadius: 10, innerRadius: 6, height: 20, segments: 64 }, at: [cx, cy, 0] },
  ];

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

<Panel title="FEATURES" count={features.length} fill>
  <div class="add">
    {#each PRIMITIVES as p (p.label)}
      <button type="button" class="btn ghost tiny" onclick={() => void docStore.add(p.kind, p.at)}>+ {p.label}</button>
    {/each}
    <button
      type="button"
      class="btn ghost tiny"
      title="Screw hole on top of the selected part (M3 by default)"
      onclick={() => void docStore.addHole(holeFor(SCREWS[2], "plain", settings.value.fit))}>+ Hole</button
    >
    <select class="input tiny template" aria-label="Add a template part" onchange={addTemplate}>
      <option value="">+ Template…</option>
      {#each TEMPLATES as t (t.name)}
        <option value={t.name} title={t.hint}>{t.label}</option>
      {/each}
    </select>
    {#if advanced}
      <select class="input tiny hardware" aria-label="Add a pocket for hardware" title="Pocket for an insert, magnet, bearing or nut, on top of the selected part" onchange={addHardware}>
        <option value="">+ Hardware…</option>
        {#each HARDWARE_GROUPS as g (g)}
          <optgroup label={g}>
            {#each HARDWARE.filter((h) => h.group === g) as h (h.name)}
              <option value={h.name}>{h.name}</option>
            {/each}
          </optgroup>
        {/each}
      </select>
    {/if}
  </div>
  {#if features.length === 0}
    <p class="muted small empty">Add a shape or pick a template to start.</p>
  {:else}
    <ol class="list">
      {#each features as f, i (f.id)}
        <li class:on={docStore.selected === f.id} class:off={f.suppressed}>
          <button type="button" class="row" onclick={() => (docStore.selected = f.id)} ondblclick={() => (renaming = f.id)}>
            <span class="idx">{String(i + 1).padStart(2, "0")}</span>
            {#if renaming === f.id}
              <input
                class="input tiny"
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
              <span class="name cell-clip">{f.name}</span>
            {/if}
            <span class="meta cell-clip">{#if f.op === "cut"}<span class="hole">hole</span> · {:else if f.op !== "join"}{f.op} · {/if}{summary(f)}</span>
          </button>
          <span class="tools">
            {#if advanced}
              <button type="button" class="icon" title="Move up" disabled={i === 0} onclick={() => void docStore.apply(`Move ${f.name}`, [{ type: "reorder", id: f.id, index: i - 1 }])}>↑</button>
              <button type="button" class="icon" title="Move down" disabled={i === features.length - 1} onclick={() => void docStore.apply(`Move ${f.name}`, [{ type: "reorder", id: f.id, index: i + 1 }])}>↓</button>
            {/if}
            <button
              type="button"
              class="icon"
              title={f.suppressed ? "Show" : "Hide (suppress)"}
              aria-pressed={f.suppressed}
              onclick={() => void docStore.apply(f.suppressed ? `Show ${f.name}` : `Hide ${f.name}`, [{ type: "setSuppressed", id: f.id, suppressed: !f.suppressed }])}
              >{f.suppressed ? "○" : "●"}</button
            >
            <button type="button" class="icon del" title="Delete" onclick={() => void docStore.remove(f.id)}>×</button>
          </span>
        </li>
      {/each}
    </ol>
  {/if}
</Panel>

<style>
  .add {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-3);
    margin-bottom: var(--sp-5);
  }
  .empty {
    margin: var(--sp-4) 0 0;
    line-height: 1.5;
  }
  .list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  li {
    display: flex;
    align-items: stretch;
    border-left: 2px solid transparent;
    background: var(--bg-2);
  }
  li.on {
    border-left-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 12%, var(--bg-2));
  }
  li.off .name,
  li.off .meta {
    opacity: 0.45;
    text-decoration: line-through;
  }
  .row {
    flex: 1;
    min-width: 0;
    display: grid;
    grid-template-columns: 22px 1fr;
    grid-template-rows: auto auto;
    column-gap: var(--sp-3);
    padding: 6px 4px 6px 8px;
    border: 0;
    background: none;
    text-align: left;
    cursor: pointer;
  }
  .idx {
    grid-row: span 2;
    color: var(--text-1);
    font-size: var(--fs-xs);
    padding-top: 2px;
  }
  li.on .idx {
    color: var(--magenta);
  }
  .name {
    color: var(--text-0);
  }
  .meta {
    color: var(--text-1);
    font-size: var(--fs-xs);
  }
  .hole {
    color: var(--magenta);
  }
  .tools {
    display: flex;
    align-items: center;
    padding-right: 4px;
  }
  .icon {
    width: 22px;
    height: 22px;
    border: 0;
    background: none;
    color: var(--text-1);
    cursor: pointer;
    font-size: 12px;
  }
  .icon:hover:not(:disabled) {
    color: var(--text-0);
  }
  .icon.del:hover {
    color: var(--danger);
  }
  .icon:disabled {
    opacity: 0.3;
    cursor: default;
  }
</style>
