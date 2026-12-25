<script lang="ts">
  import Icon from "./Icon.svelte";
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

  const MARK = { ok: "check", info: "info", warn: "warn", error: "cross" } as const;
</script>

{#if failed || checks.length}
  <section class="card checks" aria-label="Print check">
    {#if failed}
      <p class="muted small">{failed}</p>
    {:else}
      <ul>
        {#each checks as c, i (i)}
          <li>
            <span class="mark {c.level}"><Icon name={MARK[c.level]} size={16} /></span>
            <div>
              {#if c.feature !== null}
                <button type="button" class="title link" title="Select it" onclick={() => (docStore.selected = c.feature)}>{c.title}</button>
              {:else}
                <span class="title">{c.title}</span>
              {/if}
              <p class="small muted">{c.detail}</p>
            </div>
          </li>
        {/each}
      </ul>
    {/if}
  </section>
{/if}

<style>
  .checks {
    flex: none;
    max-height: 210px;
    padding: 14px;
    overflow-y: auto;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  li {
    display: flex;
    gap: 10px;
  }
  li > div {
    min-width: 0;
  }
  .mark {
    --c: var(--ink-2);
    display: grid;
    place-items: center;
    flex: none;
    width: 28px;
    height: 28px;
    border-radius: 50%;
    background: color-mix(in srgb, var(--c) 16%, var(--card));
    color: var(--c);
  }
  .ok {
    --c: var(--ok);
  }
  .warn {
    --c: var(--warn);
  }
  .error {
    --c: var(--danger);
  }
  .title {
    font-weight: 800;
  }
  .link {
    padding: 0;
    border: 0;
    background: none;
    text-align: left;
    text-decoration: underline;
    text-decoration-color: var(--line);
    text-decoration-thickness: 2px;
    text-underline-offset: 3px;
  }
  .link:hover {
    text-decoration-color: currentColor;
  }
  p {
    margin: 1px 0 0;
  }
</style>
