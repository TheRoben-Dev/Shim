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
    /** In a row with others: only as wide as it needs to be. */
    compact?: boolean;
    onInput: (v: number) => void;
    onEnd: () => void;
  }

  let { label, value, unit = "mm", min = -10000, max = 10000, step = 1, digits = 2, compact = false, onInput, onEnd }: Props = $props();

  let text = $state("");
  let focused = $state(false);
  let invalid = $state(false);
  let scrub: { x: number; v: number } | null = null;

  const fmt = (v: number) => String(Math.round(v * 10 ** digits) / 10 ** digits);
  $effect(() => {
    if (!focused) text = fmt(value);
  });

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

<label class="mm" class:compact>
  <span class="name" role="presentation" title="Drag to change (Shift: fine)" onpointerdown={down} onpointermove={move} onpointerup={up} onpointercancel={up}>{label}</span>
  <input
    class="input"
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
  <span class="unit">{unit}</span>
</label>

<style>
  .mm {
    display: grid;
    grid-template-columns: 78px 1fr 28px;
    align-items: center;
    gap: var(--sp-3);
  }
  .mm.compact {
    grid-template-columns: auto 58px auto;
    gap: var(--sp-2);
  }
  .name {
    font-family: var(--font-display);
    font-weight: 600;
    font-size: var(--fs-xs);
    letter-spacing: var(--tracking-label);
    text-transform: uppercase;
    color: var(--text-1);
    cursor: ew-resize;
    user-select: none;
    touch-action: none;
  }
  .name:hover {
    color: var(--text-0);
  }
  .input {
    width: 100%;
    min-width: 0;
    text-align: right;
  }
  .unit {
    color: var(--text-1);
    font-size: var(--fs-xs);
  }
</style>
