<script module lang="ts">
  export interface MenuItem {
    label: string;
    /** Shortcut or a short note, on the right. */
    hint?: string;
    run: () => void;
    /** Starts a new group. */
    divide?: boolean;
  }
</script>

<script lang="ts">
  // A button with a drop-down list of actions. Drawn here because native lists look
  // different on every system and can't show shortcuts.
  import Icon, { type IconName } from "./Icon.svelte";

  interface Props {
    label: string;
    items: MenuItem[];
    icon?: IconName;
    primary?: boolean;
    align?: "left" | "right";
  }
  let { label, items, icon, primary = false, align = "left" }: Props = $props();

  let open = $state(false);
  let root = $state<HTMLElement>();
  let list = $state<HTMLElement>();
  let button = $state<HTMLButtonElement>();

  $effect(() => {
    if (open) list?.querySelector("button")?.focus();
  });

  function pick(item: MenuItem) {
    open = false;
    item.run();
  }

  function keydown(e: KeyboardEvent) {
    if (!open) return;
    // The menu has the keyboard: tool keys and Delete must not reach the model behind it.
    e.stopPropagation();
    if (e.key === "Escape") {
      open = false;
      button?.focus();
    } else if (e.key === "Tab") {
      open = false;
    } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const all = [...(list?.querySelectorAll("button") ?? [])];
      const at = all.indexOf(document.activeElement as HTMLButtonElement);
      all[(at + (e.key === "ArrowDown" ? 1 : -1) + all.length) % all.length]?.focus();
    }
  }
</script>

<svelte:window onpointerdowncapture={(e) => open && !root?.contains(e.target as Node) && (open = false)} />

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="menu" bind:this={root} onkeydown={keydown}>
  <button type="button" class="btn" class:primary class:plain={!primary} aria-haspopup="menu" aria-expanded={open} bind:this={button} onclick={() => (open = !open)}>
    {#if icon}<Icon name={icon} />{/if}
    {label}
    <Icon name="down" size={14} />
  </button>
  {#if open}
    <div class="list {align}" role="menu" aria-label={label} bind:this={list}>
      {#each items as item (item.label)}
        {#if item.divide}<hr />{/if}
        <button type="button" role="menuitem" onclick={() => pick(item)}>
          <span>{item.label}</span>
          {#if item.hint}<span class="hint">{item.hint}</span>{/if}
        </button>
      {/each}
    </div>
  {/if}
</div>

<style>
  .menu {
    position: relative;
  }
  .list {
    position: absolute;
    top: calc(100% + 8px);
    z-index: 30;
    min-width: 230px;
    padding: 6px;
    border-radius: 16px;
    background: var(--card);
    box-shadow: var(--shadow-pop);
  }
  .left {
    left: 0;
  }
  .right {
    right: 0;
  }
  .list button {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-7);
    width: 100%;
    min-height: var(--ctl-h);
    padding: 0 12px;
    border: 0;
    border-radius: 11px;
    background: none;
    font-weight: 600;
    text-align: left;
    white-space: nowrap;
  }
  .list button:hover,
  .list button:focus-visible {
    background: var(--accent-soft);
    outline: none;
  }
  .hint {
    color: var(--ink-2);
    font-size: var(--fs-xs);
  }
  hr {
    margin: 6px 12px;
    border: 0;
    border-top: 1px solid var(--line);
  }
</style>
