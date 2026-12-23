<script lang="ts">
  // The numbers behind the last drag. They stay editable until something else is done, so a drag
  // can be rough and the size still exact.
  import MmField from "./MmField.svelte";
  import { edit } from "../stores/edit.svelte";

  const op = $derived(edit.live);
  let box = $state<HTMLElement>();
  let seen = edit.focusAmount;

  // A tool started from the keyboard puts the cursor in the first field: E, 5, Enter.
  $effect(() => {
    if (edit.focusAmount === seen || !box) return;
    seen = edit.focusAmount;
    const input = box.querySelector("input");
    input?.focus();
    input?.select();
  });
</script>

{#if op}
  <div class="amount" bind:this={box} role="group" aria-label={op.title}>
    <span class="title">{op.title}</span>
    {#each op.amounts as a, i (a.label)}
      <MmField label={a.label} value={a.value} unit={a.unit} min={a.min} step={a.step} onInput={(v) => edit.setAmount(i, v)} onEnd={() => edit.finishAmount()} compact />
    {/each}
    {#if op.round !== null}
      <div class="tabstrip choice sm" role="radiogroup" aria-label="Bevel form">
        <button type="button" role="radio" aria-checked={op.round > 1} onclick={() => edit.setRound(6)}>ROUND</button>
        <button type="button" role="radio" aria-checked={op.round === 1} onclick={() => edit.setRound(1)}>FLAT</button>
      </div>
    {/if}
  </div>
{/if}

<style>
  .amount {
    position: absolute;
    left: 50%;
    bottom: 12px;
    transform: translateX(-50%);
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: center;
    gap: var(--sp-3) var(--sp-6);
    max-width: calc(100% - 24px);
    padding: var(--sp-3) var(--sp-6);
    background: var(--bg-1);
    border: 1px solid var(--line);
  }
  .title {
    font-family: var(--font-display);
    font-weight: 700;
    font-size: var(--fs-sm);
    letter-spacing: 0.06em;
    color: var(--magenta);
  }
</style>
