<script lang="ts">
  import Panel from "./Panel.svelte";
  import MmField from "./MmField.svelte";
  import { docStore } from "../stores/doc.svelte";
  import type { Feature, FeatureKind, Op, Vec3 } from "../api";

  const f = $derived(docStore.selectedFeature);
  const advanced = $derived(docStore.mode === "advanced");
  const end = () => docStore.seal();

  function setKind(f: Feature, label: string, kind: FeatureKind, key: string) {
    void docStore.apply(`${label} of ${f.name}`, [{ type: "setKind", id: f.id, kind }], `${f.id}:${key}`);
  }

  function setVec(f: Feature, which: "position" | "rotation", axis: number, v: number) {
    const t = { position: [...f.transform.position] as Vec3, rotation: [...f.transform.rotation] as Vec3 };
    t[which][axis] = v;
    const label = which === "position" ? "Move" : "Rotate";
    void docStore.apply(`${label} ${f.name}`, [{ type: "setTransform", id: f.id, transform: t }], `${f.id}:${which}${axis}`);
  }

  const OPS: { id: Op; label: string }[] = [
    { id: "join", label: "JOIN" },
    { id: "cut", label: "CUT" },
    { id: "intersect", label: "INTERSECT" },
    { id: "new", label: "NEW BODY" },
  ];
</script>

<Panel title={f ? f.name.toUpperCase() : "INSPECTOR"} prefix=">" fill>
  {#if !f}
    <p class="muted small">Select a feature in the list or click it in the viewport.</p>
    <p class="muted small">Drag a field's label to scrub its value; arrow keys step by 1 (Shift 10, Alt 0.1).</p>
  {:else}
    <div class="group">
      <h3 class="label">Size</h3>
      {#if f.kind.type === "box"}
        {@const k = f.kind}
        {#each ["Width", "Depth", "Height"] as name, i (name)}
          <MmField
            label={name}
            value={k.size[i]}
            min={0.01}
            onInput={(v) => {
              const size = [...k.size] as Vec3;
              size[i] = v;
              setKind(f, name, { ...k, size }, `size${i}`);
            }}
            onEnd={end}
          />
        {/each}
      {:else if f.kind.type === "cylinder"}
        {@const k = f.kind}
        <MmField label="Diameter" value={k.radius * 2} min={0.02} onInput={(v) => setKind(f, "Diameter", { ...k, radius: v / 2 }, "r")} onEnd={end} />
        <MmField label="Height" value={k.height} min={0.01} onInput={(v) => setKind(f, "Height", { ...k, height: v }, "h")} onEnd={end} />
        {#if advanced}
          <MmField label="Segments" unit="" digits={0} value={k.segments} min={3} max={512} onInput={(v) => setKind(f, "Segments", { ...k, segments: Math.round(v) }, "seg")} onEnd={end} />
        {/if}
      {:else if f.kind.type === "sphere"}
        {@const k = f.kind}
        <MmField label="Diameter" value={k.radius * 2} min={0.02} onInput={(v) => setKind(f, "Diameter", { ...k, radius: v / 2 }, "r")} onEnd={end} />
        {#if advanced}
          <MmField label="Segments" unit="" digits={0} value={k.segments} min={3} max={512} onInput={(v) => setKind(f, "Segments", { ...k, segments: Math.round(v) }, "seg")} onEnd={end} />
        {/if}
      {/if}
    </div>

    <div class="group">
      <h3 class="label">Position</h3>
      {#each ["X", "Y", "Z"] as name, i (name)}
        <MmField label={name} value={f.transform.position[i]} onInput={(v) => setVec(f, "position", i, v)} onEnd={end} />
      {/each}
    </div>

    {#if advanced}
      <div class="group">
        <h3 class="label">Rotation</h3>
        {#each ["About X", "About Y", "About Z"] as name, i (name)}
          <MmField label={name} unit="°" step={5} min={-360} max={360} value={f.transform.rotation[i]} onInput={(v) => setVec(f, "rotation", i, v)} onEnd={end} />
        {/each}
      </div>
      <div class="group">
        <h3 class="label">Combine</h3>
        <div class="tabstrip choice sm" role="radiogroup" aria-label="Combine">
          {#each OPS as o (o.id)}
            <button
              type="button"
              role="radio"
              aria-checked={f.op === o.id}
              onclick={() => void docStore.apply(`${o.label.toLowerCase()} ${f.name}`, [{ type: "setOp", id: f.id, op: o.id }])}>{o.label}</button
            >
          {/each}
        </div>
        <p class="muted small">Booleans are applied once Manifold lands (week 2); until then every feature shows as its own body.</p>
      </div>
    {/if}
  {/if}
</Panel>

<style>
  .group {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    margin-bottom: var(--sp-7);
  }
  h3 {
    margin: 0 0 var(--sp-1);
    font-size: var(--fs-xs);
  }
  p {
    margin: 0 0 var(--sp-4);
    line-height: 1.5;
  }
</style>
