<script lang="ts">
  import { updates } from "../stores/updates.svelte";

  const s = $derived(updates.status);
</script>

{#if !updates.dismissed}
  {#if updates.installed}
    <div class="banner" role="status">
      <span>Shim <b>{updates.installed}</b> is installed.</span>
      <button type="button" class="btn primary tiny" onclick={() => void updates.restart()}>RESTART NOW</button>
      <button type="button" class="btn ghost tiny" onclick={() => (updates.dismissed = true)}>LATER</button>
    </div>
  {:else if s?.kind === "available"}
    <div class="banner" role="status">
      <span>Shim <b>{s.version}</b> is available{updates.busy ? ", downloading…" : "."}</span>
      {#if !updates.busy}
        <button type="button" class="btn primary tiny" onclick={() => void updates.install()}>INSTALL</button>
        <button type="button" class="btn ghost tiny" onclick={() => (updates.dismissed = true)}>LATER</button>
      {/if}
      {#if updates.error}<span class="error small">{updates.error}</span>{/if}
    </div>
  {/if}
{/if}

<style>
  .banner {
    display: flex;
    align-items: center;
    gap: var(--sp-5);
    padding: 4px var(--sp-6);
    border-bottom: 1px solid var(--accent);
    background: color-mix(in srgb, var(--accent) 14%, var(--bg-1));
    font-size: var(--fs-sm);
  }
  .banner span:first-child {
    flex: 1;
  }
</style>
