<script lang="ts">
  import { updates } from "../stores/updates.svelte";

  const s = $derived(updates.status);
</script>

{#if !updates.dismissed}
  {#if updates.installed}
    <div class="banner card" role="status">
      <span>Shim <b>{updates.installed}</b> is installed.</span>
      <button type="button" class="btn primary small" onclick={() => void updates.restart()}>Restart now</button>
      <button type="button" class="btn small" onclick={() => (updates.dismissed = true)}>Later</button>
    </div>
  {:else if s?.kind === "available"}
    <div class="banner card" role="status">
      <span>Shim <b>{s.version}</b> is available{updates.busy ? ", downloading…" : "."}</span>
      {#if !updates.busy}
        <button type="button" class="btn primary small" onclick={() => void updates.install()}>Install</button>
        <button type="button" class="btn small" onclick={() => (updates.dismissed = true)}>Later</button>
      {/if}
      {#if updates.error}<span class="error small">{updates.error}</span>{/if}
    </div>
  {/if}
{/if}

<style>
  .banner {
    position: relative;
    z-index: 9;
    display: flex;
    align-items: center;
    align-self: center;
    gap: 10px;
    max-width: calc(100% - 28px);
    margin-top: 10px;
    padding: 8px 8px 8px 18px;
    font-weight: 600;
  }
  .banner span:first-child {
    margin-right: 8px;
  }
</style>
