<script lang="ts">
  // Nightgrid's Panel (hairline frame, `//` label, corner brackets on focus),
  // without the title scramble and hex id.
  import type { Snippet } from "svelte";

  interface Props {
    title: string;
    prefix?: "//" | ">";
    count?: number;
    children: Snippet;
    actions?: Snippet;
    /** Let the body scroll and fill the remaining height. */
    fill?: boolean;
  }

  let { title, prefix = "//", count, children, actions, fill = false }: Props = $props();
</script>

<section class="panel" class:fill>
  <span class="bracket tl" aria-hidden="true"></span>
  <span class="bracket br" aria-hidden="true"></span>
  <header>
    <h2 class="label">
      <span class="prefix" aria-hidden="true">{prefix}</span>
      <span>{title}</span>
      {#if count !== undefined}<span class="count">[{count}]</span>{/if}
    </h2>
    {#if actions}<div class="right">{@render actions()}</div>{/if}
  </header>
  <div class="body">
    {@render children()}
  </div>
</section>

<style>
  .panel {
    position: relative;
    background: color-mix(in srgb, var(--bg-1) 92%, transparent);
    border: 1px solid var(--line);
    min-width: 0;
    display: flex;
    flex-direction: column;
    transition: border-color var(--dur) var(--ease);
  }
  .panel.fill {
    flex: 1;
    min-height: 0;
  }
  .panel.fill .body {
    overflow: auto;
  }
  .panel:focus-within {
    border-color: color-mix(in srgb, var(--mint) 35%, var(--line));
  }
  .bracket {
    position: absolute;
    width: 10px;
    height: 10px;
    border-color: var(--accent);
    border-style: solid;
    opacity: 0;
    transition: opacity var(--dur) var(--ease);
    pointer-events: none;
  }
  .bracket.tl {
    top: -3px;
    left: -3px;
    border-width: 2px 0 0 2px;
  }
  .bracket.br {
    bottom: -3px;
    right: -3px;
    border-width: 0 2px 2px 0;
  }
  .panel:focus-within .bracket {
    opacity: 1;
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--gap);
    min-height: 34px;
    padding: 6px 10px 5px 12px;
    border-bottom: 1px solid var(--line);
    background-image: linear-gradient(90deg, color-mix(in srgb, var(--accent) 7%, transparent), transparent 60%);
  }
  h2 {
    margin: 0;
    display: flex;
    gap: 6px;
    color: var(--text-0);
  }
  .prefix {
    color: var(--magenta);
  }
  .count {
    color: var(--text-1);
  }
  .right {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
  }
  .body {
    padding: 10px 12px 12px;
    min-height: 0;
  }
</style>
