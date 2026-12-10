<script lang="ts">
  import Panel from "./Panel.svelte";
  import { api, errorText, type PrintCheck } from "../api";
  import { docStore } from "../stores/doc.svelte";

  let checks = $state<PrintCheck[]>([]);
  let failed = $state<string | null>(null);

  // Re-run a moment after the part stops changing (checks evaluate the part again).
  $effect(() => {
    void docStore.state?.revision;
    const t = setTimeout(async () => {
      try {
        checks = await api.docChecks();
        failed = null;
      } catch (e) {
        failed = errorText(e);
      }
    }, 400);
    return () => clearTimeout(t);
  });

  const MARK = { ok: "✓", info: "i", warn: "!", error: "✕" } as const;
  const problems = $derived(checks.filter((c) => c.level === "warn" || c.level === "error").length);
</script>

<Panel title="PRINT CHECK" count={problems || undefined}>
  {#if failed}
    <p class="muted small">{failed}</p>
  {:else}
    <ul class="checks">
      {#each checks as c, i (i)}
        <li class={c.level}>
          <span class="mark mono" aria-hidden="true">{MARK[c.level]}</span>
          <div>
            {#if c.feature !== null}
              <button type="button" class="link" onclick={() => (docStore.selected = c.feature)}>{c.title}</button>
            {:else}
              <span class="title">{c.title}</span>
            {/if}
            <p class="small muted">{c.detail}</p>
          </div>
        </li>
      {/each}
    </ul>
  {/if}
</Panel>

<style>
  .checks {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    max-height: 220px;
    overflow-y: auto;
  }
  li {
    display: grid;
    grid-template-columns: 16px 1fr;
    gap: var(--sp-3);
  }
  .mark {
    font-weight: 700;
  }
  .ok .mark {
    color: var(--ok);
  }
  .warn .mark {
    color: var(--warn);
  }
  .error .mark {
    color: var(--danger);
  }
  .title,
  .link {
    font-size: var(--fs-sm);
    color: var(--text-0);
  }
  .link {
    background: none;
    border: 0;
    padding: 0;
    cursor: pointer;
    text-decoration: underline;
    text-underline-offset: 3px;
    font: inherit;
  }
  p {
    margin: 2px 0 0;
  }
</style>
