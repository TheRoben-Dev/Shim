<script lang="ts">
  // A number field in mm (or degrees). Typing and the arrow keys edit live;
  // dragging the label scrubs the value (Shift for fine steps). One drag or
  // one typing burst is one undo step: `onEnd` seals it.
  interface Props {
    label: string;
    value: number;
    unit?: string;
    min?: number;
    max?: number;
    step?: number;
    /** Decimals shown. */
    digits?: number;
    /** `row`: label left, box right. `inline`: as narrow as it can be. `axis`: the label sits in the box, for X, Y and Z side by side. */
    layout?: "row" | "inline" | "axis";
    onInput: (v: number) => void;
    onEnd: () => void;
  }

  let { label, value, unit = "mm", min = -10000, max = 10000, step = 1, digits = 2, layout = "row", onInput, onEnd }: Props = $props();

  let text = $state("");
  let focused = $state(false);
  let invalid = $state(false);
  let scrub: { x: number; v: number } | null = null;

  const fmt = (v: number) => String(Math.round(v * 10 ** digits) / 10 ** digits);
  $effect(() => {
    if (!focused) text = fmt(value);
  });

  /** X, Y and Z carry the colours of the arrows in the viewport. */
  const axis = $derived(/^[XYZ]$/.test(label) ? label.toLowerCase() : "");

  function clamp(v: number) {
    return Math.min(max, Math.max(min, v));
  }

  function typed() {
    const v = Number(text.replace(",", "."));
    invalid = text.trim() === "" || !Number.isFinite(v) || v < min || v > max;
    if (!invalid && v !== value) onInput(v);
  }

  function down(e: PointerEvent) {
    scrub = { x: e.clientX, v: value };
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  }
  function move(e: PointerEvent) {
    if (!scrub) return;
    const per = e.shiftKey ? step / 10 : step;
    const v = clamp(Math.round((scrub.v + Math.round((e.clientX - scrub.x) / 4) * per) * 1000) / 1000);
    if (v !== value) onInput(v);
  }
  function up() {
    if (!scrub) return;
    scrub = null;
    onEnd();
  }
</script>

<label class="mm {layout}">
  <span class="name {axis}" role="presentation" title="Drag to change (Shift: fine)" onpointerdown={down} onpointermove={move} onpointerup={up} onpointercancel={up}>{label}</span>
  <span class="box" class:invalid>
    <input
      type="text"
      inputmode="decimal"
      spellcheck="false"
      aria-invalid={invalid}
      bind:value={text}
      oninput={typed}
      onfocus={() => (focused = true)}
      onblur={() => {
        focused = false;
        invalid = false;
        text = fmt(value);
        onEnd();
      }}
      onkeydown={(e) => {
        if (e.key === "ArrowUp" || e.key === "ArrowDown") {
          e.preventDefault();
          const per = e.shiftKey ? step * 10 : e.altKey ? step / 10 : step;
          const v = clamp(Math.round((value + (e.key === "ArrowUp" ? per : -per)) * 1000) / 1000);
          text = fmt(v);
          onInput(v);
        } else if (e.key === "Enter") {
          (e.currentTarget as HTMLInputElement).blur();
        } else if (e.key === "Escape") {
          text = fmt(value);
          (e.currentTarget as HTMLInputElement).blur();
        }
      }}
    />
    {#if unit}<span class="unit">{unit}</span>{/if}
  </span>
</label>

<style>
  .mm {
    display: grid;
    grid-template-columns: minmax(0, 1fr) calc(116px * var(--ui-scale));
    align-items: center;
    gap: var(--sp-4);
  }
  .inline {
    grid-template-columns: auto calc(84px * var(--ui-scale));
  }
  .name {
    font-weight: 600;
    color: var(--ink-2);
    cursor: ew-resize;
    user-select: none;
    -webkit-user-select: none;
    touch-action: none;
  }
  .name:hover {
    color: var(--ink);
  }
  .x,
  .y,
  .z {
    font-weight: 800;
  }
  .x {
    color: var(--axis-x);
  }
  .y {
    color: var(--axis-y);
  }
  .z {
    color: var(--axis-z);
  }
  .box {
    display: flex;
    align-items: center;
    min-width: 0;
    height: var(--ctl-h-sm);
    padding-right: 10px;
    border: 1.5px solid transparent;
    border-radius: var(--r-in);
    background: var(--sunk);
  }
  .box:hover {
    border-color: var(--line);
  }
  .box:focus-within {
    border-color: var(--accent);
    background: var(--card);
  }
  .box.invalid {
    border-color: var(--danger);
  }
  input {
    flex: 1;
    width: 0;
    min-width: 0;
    height: 100%;
    padding: 0 4px 0 8px;
    border: 0;
    background: none;
    outline: none;
    font-weight: 700;
    text-align: right;
  }
  .unit {
    color: var(--ink-2);
    font-size: var(--fs-xs);
  }
  .mm.axis {
    position: relative;
    display: block;
  }
  .axis .name {
    position: absolute;
    left: 0;
    top: 0;
    bottom: 0;
    display: grid;
    place-items: center;
    width: 24px;
  }
  .axis .box {
    padding-right: 4px;
  }
  .axis input {
    padding-left: 22px;
  }
</style>
