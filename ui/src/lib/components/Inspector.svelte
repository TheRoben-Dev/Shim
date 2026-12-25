<script lang="ts">
  import ShapePicture from "./ShapePicture.svelte";
  import MmField from "./MmField.svelte";
  import { docStore } from "../stores/doc.svelte";
  import { settings } from "../stores/settings.svelte";
  import { SCREWS, holeFor, headFor, screwOf, type HeadType } from "../holes";
  import { fieldValue, specOf, withField } from "../templates";
  import type { Edit, Feature, FeatureKind, HoleHead, Op, Pattern, Vec3 } from "../api";

  const f = $derived(docStore.selectedFeature);
  const advanced = $derived(docStore.mode === "advanced");
  const end = () => docStore.seal();

  function setKind(f: Feature, label: string, kind: FeatureKind, key: string) {
    void docStore.apply(`${label} of ${f.name}`, [{ type: "setKind", id: f.id, kind }], `${f.id}:${key}`);
  }

  function setVec(f: Feature, which: "position" | "rotation", axis: number, v: number) {
    const t = { ...f.transform, position: [...f.transform.position] as Vec3, rotation: [...f.transform.rotation] as Vec3 };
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

  const HEADS: { id: HeadType; label: string; hint: string }[] = [
    { id: "plain", label: "Plain", hint: "Straight hole" },
    { id: "countersink", label: "Sunk", hint: "Countersink for flat-head screws" },
    { id: "counterbore", label: "Bored", hint: "Counterbore for socket-head screws" },
    { id: "nutTrap", label: "Nut", hint: "Hex pocket for a captive nut" },
  ];

  type HoleKind = Extract<FeatureKind, { type: "hole" }>;

  function setHead(f: Feature, k: HoleKind, type: HeadType) {
    const s = screwOf(k, settings.value.fit) ?? SCREWS[2];
    setKind(f, "Hole head", { ...k, head: headFor(s, type, settings.value.fit) }, "head");
    end();
  }

  function setHeadNum(f: Feature, k: HoleKind, field: string, v: number) {
    setKind(f, "Hole head", { ...k, head: { ...k.head, [field]: v } as HoleHead }, `head:${field}`);
  }

  const SIMPLE_OPS: { id: Op; label: string }[] = [
    { id: "join", label: "Solid" },
    { id: "cut", label: "Hole" },
  ];
  const OPS: { id: Op; label: string }[] = [
    { id: "join", label: "Solid" },
    { id: "cut", label: "Hole" },
    { id: "intersect", label: "Overlap" },
    { id: "new", label: "Separate" },
  ];
</script>

{#if f}
<section class="card inspector" aria-label="Settings of {f.name}">
  <header>
    <span class="pic"><ShapePicture name={f.kind.type === "template" ? f.kind.part.name : f.kind.type} cut={f.op === "cut" && f.kind.type !== "hole"} /></span>
    <h2 class="clip">{f.name}</h2>
  </header>
  <div class="body">
    <div class="group">
      <div class="seg" role="radiogroup" aria-label="Combine">
        {#each advanced ? OPS : SIMPLE_OPS as o (o.id)}
          <button type="button" role="radio" aria-checked={f.op === o.id} onclick={() => void docStore.apply(`Make ${f.name} ${o.label.toLowerCase()}`, [{ type: "setOp", id: f.id, op: o.id }])}>{o.label}</button>
        {/each}
      </div>
      {#if f.op === "cut"}<p class="muted small">Cuts through everything before it in the list.</p>{/if}
      {#if f.op === "intersect"}<p class="muted small">Keeps only where it overlaps the shape before it.</p>{/if}
      {#if f.op === "new"}<p class="muted small">A part of its own; shapes after it join it.</p>{/if}
    </div>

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
      {:else if f.kind.type === "mesh"}
        {@const k = f.kind}
        <MmField label="Scale" unit="%" digits={1} min={1} max={10000} value={k.scale * 100} onInput={(v) => setKind(f, "Scale", { ...k, scale: v / 100 }, "scale")} onEnd={end} />
        <p class="muted small">Imported from {k.source}. Move, rotate and scale it, or add holes and shapes to it.</p>
      {:else if f.kind.type === "shape"}
        <p class="muted small">Edited directly. Double-click it in the viewport to change its faces, edges and corners; Scale (S) changes its size.</p>
      {:else if f.kind.type === "extrude"}
        {@const k = f.kind}
        <MmField
          label="Distance"
          value={k.distance}
          onInput={(v) => {
            if (Math.abs(v) < 0.01) return;
            const edits: Edit[] = [{ type: "setKind", id: f.id, kind: { ...k, distance: v } }];
            const op: Op = v < 0 ? "cut" : f.op === "cut" ? "join" : f.op;
            if (op !== f.op) edits.push({ type: "setOp", id: f.id, op });
            void docStore.apply(`Distance of ${f.name}`, edits, `${f.id}:dist`);
          }}
          onEnd={end}
        />
        <p class="muted small">Positive pulls the face out, negative pushes it in. The outline is the face as it was when you picked it.</p>
      {:else if f.kind.type === "template"}
        {@const k = f.kind}
        {@const spec = specOf(k.part)}
        {#each spec.fields.filter((x) => advanced || !("advanced" in x && x.advanced)) as field (field.label)}
          {@const v = fieldValue(k.part, field)}
          {#if field.type === "bool"}
            <label class="toggle">
              <span>{field.label}</span>
              <input type="checkbox" checked={v as boolean} onchange={(e) => { setKind(f, field.label, { type: "template", part: withField(k.part, field, e.currentTarget.checked) }, field.label); end(); }} />
            </label>
          {:else if field.type === "choice"}
            <div class="seg" role="radiogroup" aria-label={field.label}>
              {#each field.options as o (o)}
                <button type="button" role="radio" aria-checked={v === o} onclick={() => { setKind(f, field.label, { type: "template", part: withField(k.part, field, o) }, field.label); end(); }}>{o}</button>
              {/each}
            </div>
          {:else}
            <MmField
              label={field.label}
              value={v as number}
              unit={field.type === "int" ? "" : field.type === "deg" ? "°" : "mm"}
              digits={field.type === "int" ? 0 : undefined}
              min={"min" in field ? field.min : 0.1}
              max={"max" in field ? field.max : undefined}
              onInput={(n) => setKind(f, field.label, { type: "template", part: withField(k.part, field, field.type === "int" ? Math.round(n) : n) }, field.label)}
              onEnd={end}
            />
          {/if}
        {/each}
        <p class="muted small">{spec.hint}.</p>
      {:else if f.kind.type === "text"}
        {@const k = f.kind}
        <textarea
          class="input text"
          rows="2"
          maxlength="200"
          spellcheck="false"
          value={k.text}
          oninput={(e) => e.currentTarget.value.trim() && setKind(f, "Text", { ...k, text: e.currentTarget.value }, "text")}
          onblur={end}
        ></textarea>
        <MmField label="Letter height" value={k.size} min={0.5} onInput={(v) => setKind(f, "Letter height", { ...k, size: v }, "size")} onEnd={end} />
        <MmField label="Height" value={k.height} min={0.1} onInput={(v) => setKind(f, "Height", { ...k, height: v }, "h")} onEnd={end} />
        <div class="seg" role="radiogroup" aria-label="Font">
          {#each [["sans", "Sans"], ["mono", "Mono"]] as const as [id, label] (id)}
            <button type="button" role="radio" aria-checked={k.font === id} onclick={() => k.font !== id && (setKind(f, "Font", { ...k, font: id }, "font"), end())}>{label}</button>
          {/each}
        </div>
        <div class="seg" role="radiogroup" aria-label="Alignment">
          {#each [["left", "Left"], ["center", "Center"], ["right", "Right"]] as const as [id, label] (id)}
            <button type="button" role="radio" aria-checked={k.align === id} onclick={() => k.align !== id && (setKind(f, "Align", { ...k, align: id }, "align"), end())}>{label}</button>
          {/each}
        </div>
        <p class="muted small">Letters 5 mm or taller print cleanly on a 0.4 mm nozzle. Switch it to Hole to engrave.</p>
      {:else if f.kind.type === "hole"}
        {@const k = f.kind}
        {@const screw = screwOf(k, settings.value.fit)}
        <label class="pair">
          <span>Screw</span>
          <select
            class="input"
            value={screw?.name ?? ""}
            onchange={(e) => {
              const s = SCREWS.find((x) => x.name === e.currentTarget.value);
              if (s) {
                setKind(f, `Size ${s.name}`, holeFor(s, k.head.type, settings.value.fit, k), "screw");
                end();
              }
            }}
          >
            <option value="">Custom</option>
            <optgroup label="Metric">
              {#each SCREWS.filter((s) => s.name.startsWith("M")) as s (s.name)}<option value={s.name}>{s.name}</option>{/each}
            </optgroup>
            <optgroup label="Imperial">
              {#each SCREWS.filter((s) => !s.name.startsWith("M")) as s (s.name)}<option value={s.name}>{s.name}</option>{/each}
            </optgroup>
          </select>
        </label>
        <MmField label="Diameter" value={k.diameter} min={0.1} onInput={(v) => setKind(f, "Diameter", { ...k, diameter: v }, "d")} onEnd={end} />
        <label class="toggle">
          <span>Through everything</span>
          <input type="checkbox" checked={k.through} onchange={(e) => { setKind(f, "Through", { ...k, through: e.currentTarget.checked }, "thru"); end(); }} />
        </label>
        {#if !k.through}
          <MmField label="Depth" value={k.depth} min={0.1} onInput={(v) => setKind(f, "Depth", { ...k, depth: v }, "depth")} onEnd={end} />
        {/if}
        <h3 class="label">Head</h3>
        <div class="seg" role="radiogroup" aria-label="Hole head">
          {#each HEADS as h (h.id)}
            <button type="button" role="radio" title={h.hint} aria-checked={k.head.type === h.id} onclick={() => k.head.type !== h.id && setHead(f, k, h.id)}>{h.label}</button>
          {/each}
        </div>
        {#if k.head.type === "countersink"}
          <MmField label="Head ⌀" value={k.head.diameter} min={0.1} onInput={(v) => setHeadNum(f, k, "diameter", v)} onEnd={end} />
          {#if advanced}
            <MmField label="Angle" unit="°" digits={0} value={k.head.angle} min={30} max={150} onInput={(v) => setHeadNum(f, k, "angle", v)} onEnd={end} />
          {/if}
        {:else if k.head.type === "counterbore"}
          <MmField label="Head ⌀" value={k.head.diameter} min={0.1} onInput={(v) => setHeadNum(f, k, "diameter", v)} onEnd={end} />
          <MmField label="Head depth" value={k.head.depth} min={0.1} onInput={(v) => setHeadNum(f, k, "depth", v)} onEnd={end} />
        {:else if k.head.type === "nutTrap"}
          <MmField label="Nut width" value={k.head.acrossFlats} min={0.1} onInput={(v) => setHeadNum(f, k, "acrossFlats", v)} onEnd={end} />
          <MmField label="Nut depth" value={k.head.depth} min={0.1} onInput={(v) => setHeadNum(f, k, "depth", v)} onEnd={end} />
        {/if}
        <p class="muted small">Drills down from its position. Screw presets include the {settings.value.fit} print fit (Settings); insert pockets are sized to melt in.</p>
      {/if}
    </div>

    <div class="group">
      <h3 class="label">Position</h3>
      <div class="xyz">
        {#each ["X", "Y", "Z"] as name, i (name)}
          <MmField layout="axis" unit="" label={name} value={f.transform.position[i]} onInput={(v) => setVec(f, "position", i, v)} onEnd={end} />
        {/each}
      </div>
    </div>

    {#if advanced}
      <div class="group">
        <h3 class="label">Rotation</h3>
        <div class="xyz">
        {#each ["X", "Y", "Z"] as name, i (name)}
          <MmField layout="axis" label={name} unit="°" step={5} min={-360} max={360} value={f.transform.rotation[i]} onInput={(v) => setVec(f, "rotation", i, v)} onEnd={end} />
        {/each}
        </div>
      </div>
    {/if}

    <div class="group">
      <h3 class="label">Arrange</h3>
      <div class="buttons">
        <button type="button" class="btn small" title="Lower it until it touches the plate" onclick={() => void docStore.arrange(f.id, "drop")}>Set on plate</button>
        <button type="button" class="btn small" title="Center on the plate in X and Y" onclick={() => void docStore.arrange(f.id, "center")}>Center</button>
      </div>
      <div class="buttons">
        {#each ["X", "Y", "Z"] as a, i (a)}
          <button type="button" class="btn small" aria-pressed={!!f.transform.mirror?.[i]} onclick={() => void docStore.mirror(f.id, i as 0 | 1 | 2)}>Flip {a}</button>
        {/each}
      </div>
    </div>

    <div class="group">
      <h3 class="label">Repeat</h3>
      <div class="seg" role="radiogroup" aria-label="Repeat">
        <button type="button" role="radio" aria-checked={!f.pattern} onclick={() => f.pattern && setPattern(f, null)}>None</button>
        <button type="button" role="radio" aria-checked={f.pattern?.type === "linear"} onclick={() => f.pattern?.type !== "linear" && setPattern(f, defaultPattern(f, "linear"))}>In a row</button>
        <button type="button" role="radio" aria-checked={f.pattern?.type === "circular"} onclick={() => f.pattern?.type !== "circular" && setPattern(f, defaultPattern(f, "circular"))}>In a circle</button>
      </div>
      {#if f.pattern?.type === "linear"}
        {@const p = f.pattern}
        <MmField label="Copies" unit="" digits={0} value={p.count} min={1} max={200} onInput={(v) => setPattern(f, { ...p, count: Math.round(v) }, "n")} onEnd={end} />
        <span class="muted">Distance between copies</span>
        <div class="xyz">
        {#each ["X", "Y", "Z"] as name, i (name)}
          <MmField
            layout="axis"
            unit=""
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
        </div>
      {:else if f.pattern?.type === "circular"}
        {@const p = f.pattern}
        <MmField label="Copies" unit="" digits={0} value={p.count} min={1} max={200} onInput={(v) => setPattern(f, { ...p, count: Math.round(v) }, "n")} onEnd={end} />
        <MmField label="Center X" value={p.center[0]} onInput={(v) => setPattern(f, { ...p, center: [v, p.center[1]] }, "cx")} onEnd={end} />
        <MmField label="Center Y" value={p.center[1]} onInput={(v) => setPattern(f, { ...p, center: [p.center[0], v] }, "cy")} onEnd={end} />
        <MmField label="Angle" unit="°" step={15} min={-360} max={360} value={p.angle} onInput={(v) => setPattern(f, { ...p, angle: v }, "a")} onEnd={end} />
      {/if}
    </div>
  </div>
</section>
{/if}

<style>
  .inspector {
    display: flex;
    flex-direction: column;
    max-height: 100%;
    overflow: hidden;
  }
  header {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 14px 16px 10px;
  }
  .pic {
    flex: none;
    width: 34px;
    height: 32px;
  }
  h2 {
    margin: 0;
    font-size: var(--fs-lg);
    font-weight: 800;
  }
  .body {
    display: flex;
    flex-direction: column;
    gap: 20px;
    min-height: 0;
    padding: 2px 16px 18px;
    overflow-y: auto;
  }
  .group {
    display: flex;
    flex-direction: column;
    flex: none;
    gap: 7px;
  }
  h3 {
    margin: 0;
  }
  p {
    margin: 2px 0 0;
  }
  textarea.text {
    width: 100%;
    resize: vertical;
  }
  .pair {
    display: grid;
    grid-template-columns: minmax(0, 1fr) calc(116px * var(--ui-scale));
    align-items: center;
    color: var(--ink-2);
    font-weight: 600;
  }
  .toggle > span {
    color: var(--ink-2);
  }
  .xyz {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 6px;
  }
  .buttons {
    display: flex;
    gap: 6px;
  }
  .buttons .btn {
    flex: 1;
    padding: 0 4px;
  }
  /* Four choices need all the width there is. */
  .seg > button {
    padding: 0 6px;
  }
</style>
