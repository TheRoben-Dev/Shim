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
  <div class="amount card" bind:this={box} role="group" aria-label={op.title}>
    <span class="title">{op.title}</span>
    {#each op.amounts as a, i (a.label)}
      <MmField label={a.label} value={a.value} unit={a.unit} min={a.min} step={a.step} onInput={(v) => edit.setAmount(i, v)} onEnd={() => edit.finishAmount()} layout="inline" />
    {/each}
    {#if op.round !== null}
      <div class="seg" role="radiogroup" aria-label="Bevel form">
        <button type="button" role="radio" aria-checked={op.round > 1} onclick={() => edit.setRound(6)}>Round</button>
        <button type="button" role="radio" aria-checked={op.round === 1} onclick={() => edit.setRound(1)}>Flat</button>
      </div>
    {/if}
  </div>
{/if}

<style>
  .amount {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: center;
    gap: 6px 14px;
    max-width: 100%;
    padding: 9px 12px 9px 16px;
  }
  .title {
    font-weight: 800;
  }
</style>
