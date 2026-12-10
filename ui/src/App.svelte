<script lang="ts">
  import { files } from "./lib/stores/files.svelte";
  import { onMount } from "svelte";
  import TopBar from "./lib/components/TopBar.svelte";
  import FeatureList from "./lib/components/FeatureList.svelte";
  import PrintChecks from "./lib/components/PrintChecks.svelte";
  import Inspector from "./lib/components/Inspector.svelte";
  import ModelView from "./lib/components/ModelView.svelte";
  import PerfView from "./lib/components/PerfView.svelte";
  import SettingsView from "./lib/components/SettingsView.svelte";
  import StatusBar from "./lib/components/StatusBar.svelte";
  import UpdateBanner from "./lib/components/UpdateBanner.svelte";
  import { updates } from "./lib/stores/updates.svelte";
  import { api, errorText, type PerfConfig } from "./lib/api";
  import { docStore } from "./lib/stores/doc.svelte";
  import { settings } from "./lib/stores/settings.svelte";
  import { ui } from "./lib/stores/ui.svelte";

  let autorun = $state<PerfConfig | null>(null);
  let ready = $state(false);
  let fatal = $state<string | null>(null);

  $effect(() => {
    // Re-apply whenever theme, scale or effects change.
    void settings.value;
    void settings.osReducedMotion;
    settings.apply();
  });

  let stopUpdates = () => {};

  onMount(() => {
    const stopMotion = settings.watchReducedMotion();
    const stop = () => {
      stopMotion();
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
      void (e.shiftKey ? docStore.redo() : docStore.undo());
    } else if (mod && k === "y" && !typing(e.target)) {
      e.preventDefault();
      void docStore.redo();
    } else if (typing(e.target) || mod) {
      return;
    } else if ((e.key === "Delete" || e.key === "Backspace") && docStore.selected !== null) {
      e.preventDefault();
      void docStore.remove(docStore.selected);
    } else if (e.key === "Escape") {
      if (ui.pushMode) ui.pushMode = false;
      else docStore.selected = null;
    } else if (k === "f") {
      ui.viewport?.frameAll();
    } else if (k === "p") {
      ui.pushMode = !ui.pushMode;
    }
  }
</script>

<svelte:window onkeydown={keydown} />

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
        <div class="left"><FeatureList /><PrintChecks /></div>
        <ModelView />
        <div class="right"><Inspector /></div>
      </div>
    {:else if ui.view === "perf"}
      <PerfView {autorun} />
    {:else}
      <SettingsView />
    {/if}
  </main>
  <StatusBar />
</div>

<style>
  .shell {
    display: grid;
    grid-template-rows: var(--topbar-h) auto minmax(0, 1fr) var(--strip-h);
    height: 100%;
  }
  main {
    min-height: 0;
    overflow: hidden;
  }
  .model {
    display: grid;
    grid-template-columns: var(--side-w) minmax(0, 1fr) var(--inspector-w);
    gap: var(--sp-4);
    padding: var(--sp-4);
    height: 100%;
  }
  .left,
  .right {
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .pad {
    padding: var(--sp-7);
  }
</style>
