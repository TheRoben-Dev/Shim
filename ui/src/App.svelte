<script lang="ts">
  import { files } from "./lib/stores/files.svelte";
  import { onMount } from "svelte";
  import TopBar from "./lib/components/TopBar.svelte";
  import AddPanel from "./lib/components/AddPanel.svelte";
  import FeatureList from "./lib/components/FeatureList.svelte";
  import PrintChecks from "./lib/components/PrintChecks.svelte";
  import Inspector from "./lib/components/Inspector.svelte";
  import ModelView from "./lib/components/ModelView.svelte";
  import PerfView from "./lib/components/PerfView.svelte";
  import SettingsView from "./lib/components/SettingsView.svelte";
  import UpdateBanner from "./lib/components/UpdateBanner.svelte";
  import { updates } from "./lib/stores/updates.svelte";
  import { api, errorText, type PerfConfig } from "./lib/api";
  import { docStore } from "./lib/stores/doc.svelte";
  import { settings } from "./lib/stores/settings.svelte";
  import { ui } from "./lib/stores/ui.svelte";
  import { edit, type Tool } from "./lib/stores/edit.svelte";
  import type { Filter } from "./lib/viewport/editor";

  /** Blender's keys where it has one. */
  const TOOL_KEYS: Record<string, Tool> = { g: "move", r: "rotate", s: "scale", e: "extrude", p: "extrude", i: "inset", b: "bevel", c: "cut" };
  const FILTER_KEYS: Record<string, Filter> = { "0": "any", "1": "corner", "2": "edge", "3": "face" };

  let autorun = $state<PerfConfig | null>(null);
  let ready = $state(false);
  let fatal = $state<string | null>(null);

  $effect(() => {
    // Re-apply whenever theme, scale or effects change.
    void settings.value;
    void settings.osReducedMotion;
    void settings.themeId;
    // Not before the settings are read: a wrong theme would flash by.
    if (settings.loaded) settings.apply();
  });

  let stopUpdates = () => {};

  onMount(() => {
    const stopSystem = settings.watchSystem();
    const stop = () => {
      stopSystem();
      stopUpdates();
    };
    void (async () => {
      try {
        await settings.load();
        const [info, run] = await Promise.all([api.appInfo(), api.perfAutorun()]);
        ui.info = info;
        if (run) {
          autorun = run;
          ui.view = "perf";
        } else {
          if (await api.openedAtStart()) await docStore.load();
          else await docStore.newDoc(settings.value.defaultMode);
          void files.init();
          stopUpdates = updates.start();
        }
      } catch (e) {
        fatal = errorText(e);
      } finally {
        ready = true;
      }
    })();
    return stop;
  });

  function typing(t: EventTarget | null) {
    return t instanceof HTMLInputElement || t instanceof HTMLTextAreaElement || t instanceof HTMLSelectElement;
  }

  /** A clicked button gives the keyboard back to the viewport's shortcuts; one reached by Tab keeps it, and so does an open menu. */
  function clicked(e: MouseEvent) {
    const b = document.activeElement;
    if (e.detail > 0 && b instanceof HTMLButtonElement && !b.closest("[role=menu]")) b.blur();
  }

  function keydown(e: KeyboardEvent) {
    if (ui.view !== "model") return;
    const mod = e.ctrlKey || e.metaKey;
    const k = e.key.toLowerCase();
    if (mod && k === "s") {
      e.preventDefault();
      void files.save(e.shiftKey);
    } else if (mod && k === "o") {
      e.preventDefault();
      void files.open();
    } else if (mod && k === "i") {
      e.preventDefault();
      void files.importMesh();
    } else if (mod && k === "n") {
      e.preventDefault();
      void files.newDoc();
    } else if (mod && k === "e") {
      e.preventDefault();
      void files.exportAs("stl");
    } else if (mod && k === "z" && !typing(e.target)) {
      e.preventDefault();
      void edit.undo(e.shiftKey);
    } else if (mod && k === "y" && !typing(e.target)) {
      e.preventDefault();
      void edit.undo(true);
    } else if (typing(e.target) || mod) {
      return;
    } else if (e.key === "Delete" || e.key === "Backspace" || k === "x") {
      e.preventDefault();
      void edit.remove();
    } else if (e.key === "Escape") {
      edit.back();
    } else if (e.key === "Tab" && !e.shiftKey && !e.altKey && document.activeElement === document.body) {
      // Only when no control has the focus, so the keyboard can still walk the interface.
      e.preventDefault();
      void edit.setMode(edit.mode === "edit" ? "shape" : "edit");
    } else if (k === "f") {
      if (edit.mode === "edit" && docStore.selected !== null) void edit.frame();
      else ui.viewport?.frameAll();
    } else if (k === "d" && e.shiftKey && docStore.selected !== null) {
      void docStore.duplicate(docStore.selected);
    } else if (!e.altKey && !e.repeat && TOOL_KEYS[k]) {
      e.preventDefault();
      void edit.setTool(TOOL_KEYS[k], true);
    } else if (edit.mode === "edit" && FILTER_KEYS[k]) {
      edit.setFilter(FILTER_KEYS[k]);
    }
  }

  /** WebView2's page menu (Back, Reload, Print…) makes no sense in an app; text keeps its Copy/Paste menu. */
  function contextmenu(e: MouseEvent) {
    if (ui.info?.os === "windows" && !typing(e.target) && !getSelection()?.toString()) e.preventDefault();
  }
</script>

<svelte:window onkeydown={keydown} onclick={clicked} oncontextmenu={contextmenu} />

{#if settings.loaded}
  <div class="shell">
    <TopBar />
    <UpdateBanner />
    <main>
      {#if fatal}
        <p class="error pad">Shim couldn't start: {fatal}</p>
      {:else if !ready}
        <span></span>
      {:else if ui.view === "model"}
        <div class="model">
          <ModelView />
          <div class="left"><AddPanel /><FeatureList /><PrintChecks /></div>
          <div class="right"><Inspector /></div>
        </div>
      {:else if ui.view === "perf"}
        <PerfView {autorun} />
      {:else}
        <SettingsView />
      {/if}
    </main>
  </div>
{/if}

<style>
  /* The model fills the whole window; the cards float over it in a grid. */
  .shell {
    position: relative;
    display: flex;
    flex-direction: column;
    height: 100%;
  }
  main {
    flex: 1 1 auto;
    min-height: 0;
  }
  .model {
    display: grid;
    grid-template-columns: var(--side-w) minmax(0, 1fr) var(--inspector-w);
    grid-template-rows: minmax(0, 1fr);
    grid-template-areas: "left view right";
    gap: var(--edge);
    padding: 10px var(--edge) var(--edge);
    height: 100%;
    pointer-events: none;
  }
  .model > :global(.scene) {
    pointer-events: auto;
  }
  .left,
  .right {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
    min-height: 0;
  }
  .left {
    grid-area: left;
    /* Short windows: the column scrolls once the list is at its smallest. */
    overflow-y: auto;
    /* Room for the cards' shadows, which scrolling would clip. */
    margin: -8px -14px -14px;
    padding: 8px 14px 14px;
    scrollbar-width: none;
  }
  .right {
    grid-area: right;
  }
  .left > :global(*),
  .right > :global(*) {
    pointer-events: auto;
  }
  /* Narrower windows (tiled, portrait): the model on top, cards side by side below. */
  @media (max-width: 1180px) {
    .model {
      grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
      grid-template-rows: minmax(260px, 1.5fr) minmax(220px, 1fr);
      grid-template-areas:
        "view view"
        "left right";
    }
    .left > :global(.list) {
      flex: none;
    }
  }
  .pad {
    padding: 24px;
  }
</style>
