<script lang="ts">
  // Everything that can be put on the plate, as tiles that show what it is.
  import ShapePicture from "./ShapePicture.svelte";
  import { docStore } from "../stores/doc.svelte";
  import type { FeatureKind } from "../api";
  import { BED } from "../viewport/viewport";
  import { settings } from "../stores/settings.svelte";
  import { HARDWARE, HARDWARE_GROUPS, SCREWS, holeFor } from "../holes";
  import { TEMPLATES, templateKind, type TemplateSpec } from "../templates";

  type Tab = "shapes" | "templates" | "hardware";
  let picked = $state<Tab>("shapes");
  const advanced = $derived(docStore.mode === "advanced");
  // Hardware is an advanced-mode tab; leaving that mode goes back to the shapes.
  const tab = $derived(picked === "hardware" && !advanced ? "shapes" : picked);
  const tabs = $derived<[Tab, string][]>([["shapes", "Shapes"], ["templates", "Templates"], ...(advanced ? ([["hardware", "Hardware"]] as [Tab, string][]) : [])]);

  async function addTemplate(t: TemplateSpec) {
    await docStore.add(templateKind(t, settings.value.fit), [0, 0, 0]);
    if (docStore.selected !== null) await docStore.arrange(docStore.selected, "center");
  }

  const cx = BED.x / 2;
  const cy = BED.y / 2;
  const PRIMITIVES: { label: string; kind: FeatureKind; at: [number, number, number] }[] = [
    { label: "Box", kind: { type: "box", size: [20, 20, 20] }, at: [cx - 10, cy - 10, 0] },
    { label: "Cylinder", kind: { type: "cylinder", radius: 10, height: 20, segments: 64 }, at: [cx, cy, 0] },
    { label: "Sphere", kind: { type: "sphere", radius: 10, segments: 48 }, at: [cx, cy, 10] },
    { label: "Cone", kind: { type: "cone", radiusBottom: 10, radiusTop: 0, height: 20, segments: 64 }, at: [cx, cy, 0] },
    { label: "Wedge", kind: { type: "wedge", size: [20, 20, 10] }, at: [cx - 10, cy - 10, 0] },
    { label: "Tube", kind: { type: "tube", outerRadius: 10, innerRadius: 6, height: 20, segments: 64 }, at: [cx, cy, 0] },
    { label: "Text", kind: { type: "text", text: "Shim", size: 10, height: 2, font: "sans", align: "center" }, at: [cx, cy, 0] },
  ];
</script>

<section class="card add" aria-label="Add to the plate">
  <div class="seg" role="tablist" aria-label="What to add">
    {#each tabs as [id, label] (id)}
      <button type="button" role="tab" aria-selected={tab === id} onclick={() => (picked = id)}>{label}</button>
    {/each}
  </div>

  {#if tab === "shapes"}
    <div class="tiles four">
      {#each PRIMITIVES as p (p.label)}
        <button type="button" class="tile" title="Add a {p.label.toLowerCase()}" onclick={() => void docStore.add(p.kind, p.at)}>
          <span class="pic"><ShapePicture name={p.kind.type} /></span>{p.label}
        </button>
      {/each}
      <button type="button" class="tile" title="Screw hole on top of the selected shape (M3 to start with)" onclick={() => void docStore.addHole(holeFor(SCREWS[2], "plain", settings.value.fit))}>
        <span class="pic"><ShapePicture name="hole" /></span>Hole
      </button>
    </div>
  {:else if tab === "templates"}
    <div class="tiles two">
      {#each TEMPLATES as t (t.name)}
        <button type="button" class="tile" title={t.hint} onclick={() => void addTemplate(t)}>
          <span class="pic"><ShapePicture name={t.name} /></span>{t.label}
        </button>
      {/each}
    </div>
  {:else}
    <div class="hardware">
      <p class="muted small">Adds a pocket that fits, on top of the selected shape.</p>
      {#each HARDWARE_GROUPS as g (g)}
        <h3 class="label">{g}</h3>
        <div class="chips">
          {#each HARDWARE.filter((h) => h.group === g) as h (h.name)}
            <button type="button" class="btn small" onclick={() => void docStore.addHole(h.kind(settings.value.fit), h.name)}>{h.name}</button>
          {/each}
        </div>
      {/each}
    </div>
  {/if}
</section>

<style>
  .add {
    flex: none;
    padding: 10px;
  }
  .tiles {
    display: grid;
    gap: 4px;
    margin-top: 8px;
  }
  .four {
    grid-template-columns: repeat(4, minmax(0, 1fr));
  }
  .two {
    grid-template-columns: repeat(2, minmax(0, 1fr));
    max-height: min(42vh, 380px);
    overflow-y: auto;
  }
  .tile {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 5px;
    min-width: 0;
    padding: 9px 2px 7px;
    border: 0;
    border-radius: 14px;
    background: none;
    font-weight: 700;
    font-size: var(--fs-xs);
    transition: background var(--dur) var(--ease);
  }
  .tile:hover {
    background: var(--sunk);
  }
  .tile:active {
    background: var(--accent-soft);
  }
  .pic {
    width: 36px;
    height: 34px;
    transition: transform var(--dur) var(--ease);
  }
  .two .pic {
    width: 58px;
    height: 46px;
  }
  .tile:hover .pic {
    transform: translateY(-2px);
  }
  .hardware {
    margin-top: 8px;
    padding: 4px;
    max-height: min(42vh, 380px);
    overflow-y: auto;
  }
  p,
  h3 {
    margin: 0 0 6px;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
    margin-bottom: 14px;
  }
</style>
