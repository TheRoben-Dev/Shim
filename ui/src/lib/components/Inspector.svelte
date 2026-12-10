<script lang="ts">
  import Panel from "./Panel.svelte";
  import MmField from "./MmField.svelte";
  import { docStore } from "../stores/doc.svelte";
  import type { Feature, FeatureKind, Op, Pattern, Vec3 } from "../api";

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

  function setPattern(f: Feature, pattern: Pattern | null, key?: string) {
    void docStore.apply(pattern ? `Pattern ${f.name}` : `Remove pattern from ${f.name}`, [{ type: "setPattern", id: f.id, pattern }], key ? `${f.id}:pat:${key}` : undefined);
  }

  function defaultPattern(f: Feature, type: "linear" | "circular"): Pattern {
    return type === "linear"
      ? { type: "linear", count: 3, spacing: [25, 0, 0] }
      : { type: "circular", count: 6, center: [f.transform.position[0] + 20, f.transform.position[1]], angle: 360 };
  }

  const SIMPLE_OPS: { id: Op; label: string }[] = [
    { id: "join", label: "SOLID" },
    { id: "cut", label: "HOLE" },
  ];
  const OPS: { id: Op; label: string }[] = [
    { id: "join", label: "JOIN" },
    { id: "cut", label: "HOLE" },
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
      {:else if f.kind.type === "cone"}
        {@const k = f.kind}
        <MmField label="Bottom ⌀" value={k.radiusBottom * 2} min={0.02} onInput={(v) => setKind(f, "Bottom diameter", { ...k, radiusBottom: v / 2 }, "rb")} onEnd={end} />
        <MmField label="Top ⌀" value={k.radiusTop * 2} min={0} onInput={(v) => setKind(f, "Top diameter", { ...k, radiusTop: v / 2 }, "rt")} onEnd={end} />
        <MmField label="Height" value={k.height} min={0.01} onInput={(v) => setKind(f, "Height", { ...k, height: v }, "h")} onEnd={end} />
        {#if advanced}
          <MmField label="Segments" unit="" digits={0} value={k.segments} min={3} max={512} onInput={(v) => setKind(f, "Segments", { ...k, segments: Math.round(v) }, "seg")} onEnd={end} />
        {/if}
      {:else if f.kind.type === "wedge"}
        {@const k = f.kind}
        {#each ["Length", "Depth", "Height"] as name, i (name)}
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
      {:else if f.kind.type === "tube"}
        {@const k = f.kind}
        <MmField label="Outer ⌀" value={k.outerRadius * 2} min={0.04} onInput={(v) => setKind(f, "Outer diameter", { ...k, outerRadius: v / 2 }, "ro")} onEnd={end} />
        <MmField label="Inner ⌀" value={k.innerRadius * 2} min={0.02} onInput={(v) => setKind(f, "Inner diameter", { ...k, innerRadius: v / 2 }, "ri")} onEnd={end} />
        <MmField label="Height" value={k.height} min={0.01} onInput={(v) => setKind(f, "Height", { ...k, height: v }, "h")} onEnd={end} />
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
    {/if}

    <div class="group">
      <h3 class="label">Arrange</h3>
      <div class="buttons">
        <button type="button" class="btn ghost tiny" title="Lower it until it touches the plate" onclick={() => void docStore.arrange(f.id, "drop")}>ON PLATE</button>
        <button type="button" class="btn ghost tiny" title="Center on the plate in X and Y" onclick={() => void docStore.arrange(f.id, "center")}>CENTER</button>
      </div>
      <div class="buttons">
        {#each ["X", "Y", "Z"] as a, i (a)}
          <button type="button" class="btn ghost tiny" class:on={f.transform.mirror?.[i]} aria-pressed={!!f.transform.mirror?.[i]} onclick={() => void docStore.mirror(f.id, i as 0 | 1 | 2)}>MIRROR {a}</button>
        {/each}
      </div>
    </div>

    <div class="group">
      <h3 class="label">Pattern</h3>
      <div class="tabstrip choice sm" role="radiogroup" aria-label="Pattern">
        <button type="button" role="radio" aria-checked={!f.pattern} onclick={() => f.pattern && setPattern(f, null)}>NONE</button>
        <button type="button" role="radio" aria-checked={f.pattern?.type === "linear"} onclick={() => f.pattern?.type !== "linear" && setPattern(f, defaultPattern(f, "linear"))}>LINEAR</button>
        <button type="button" role="radio" aria-checked={f.pattern?.type === "circular"} onclick={() => f.pattern?.type !== "circular" && setPattern(f, defaultPattern(f, "circular"))}>CIRCULAR</button>
      </div>
      {#if f.pattern?.type === "linear"}
        {@const p = f.pattern}
        <MmField label="Copies" unit="" digits={0} value={p.count} min={1} max={200} onInput={(v) => setPattern(f, { ...p, count: Math.round(v) }, "n")} onEnd={end} />
        {#each ["Step X", "Step Y", "Step Z"] as name, i (name)}
          <MmField
            label={name}
            value={p.spacing[i]}
            onInput={(v) => {
              const spacing = [...p.spacing] as Vec3;
              spacing[i] = v;
              setPattern(f, { ...p, spacing }, `s${i}`);
            }}
            onEnd={end}
          />
        {/each}
      {:else if f.pattern?.type === "circular"}
        {@const p = f.pattern}
        <MmField label="Copies" unit="" digits={0} value={p.count} min={1} max={200} onInput={(v) => setPattern(f, { ...p, count: Math.round(v) }, "n")} onEnd={end} />
        <MmField label="Center X" value={p.center[0]} onInput={(v) => setPattern(f, { ...p, center: [v, p.center[1]] }, "cx")} onEnd={end} />
        <MmField label="Center Y" value={p.center[1]} onInput={(v) => setPattern(f, { ...p, center: [p.center[0], v] }, "cy")} onEnd={end} />
        <MmField label="Angle" unit="°" step={15} min={-360} max={360} value={p.angle} onInput={(v) => setPattern(f, { ...p, angle: v }, "a")} onEnd={end} />
      {/if}
    </div>

    <div class="group">
      <h3 class="label">Combine</h3>
      <div class="tabstrip choice sm" role="radiogroup" aria-label="Combine">
        {#each advanced ? OPS : SIMPLE_OPS as o (o.id)}
          <button type="button" role="radio" aria-checked={f.op === o.id} onclick={() => void docStore.apply(`Make ${f.name} ${o.label.toLowerCase()}`, [{ type: "setOp", id: f.id, op: o.id }])}>{o.label}</button>
        {/each}
      </div>
      {#if f.op === "cut"}<p class="muted small">Cuts through everything before it in the list.</p>{/if}
      {#if f.op === "intersect"}<p class="muted small">Keeps only where it overlaps the body before it.</p>{/if}
      {#if f.op === "new"}<p class="muted small">A separate body; features after it join it.</p>{/if}
    </div>
  {/if}
</Panel>

<style>
  .group {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    margin-bottom: var(--sp-7);
  }
  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-3);
  }
  .buttons .on {
    color: var(--magenta);
    box-shadow: inset 0 0 0 1px var(--magenta);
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
