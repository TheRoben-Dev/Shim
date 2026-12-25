<script lang="ts">
  import { onMount } from "svelte";
  import { Viewport, paletteFromCss } from "../viewport/viewport";
  import { docStore } from "../stores/doc.svelte";
  import { settings } from "../stores/settings.svelte";
  import { files } from "../stores/files.svelte";
  import { ui } from "../stores/ui.svelte";
  import { edit } from "../stores/edit.svelte";
  import ToolBar from "./ToolBar.svelte";
  import Icon from "./Icon.svelte";

  let canvas = $state<HTMLCanvasElement>();
  let stage = $state<HTMLElement>();
  /** The hint above the model and the tools below it, px. */
  const [HINT, DOCK] = [40, 84];
  let vp = $state<Viewport | null>(null);
  let fps = $state(0);

  // The renderer's antialias is fixed at creation: a change makes a new one.
  $effect(() => {
    const aa = settings.value.antialias;
    if (!canvas || !settings.loaded) return;
    const v = new Viewport(canvas, { antialias: aa, pixelRatio: settings.value.pixelRatio });
    v.onPick((id) => (docStore.selected = id));
    v.onDrag((d) => docStore.dragMove(d.id, d.dx, d.dy, d.free ? 0 : settings.value.snapStep, d.done));
    const detach = edit.attach(v);
    vp = v;
    ui.viewport = v;
    return () => {
      detach();
      ui.viewport = null;
      v.dispose();
      vp = null;
    };
  });

  $effect(() => {
    vp?.setPixelRatio(settings.value.pixelRatio);
  });

  $effect(() => {
    void settings.themeId;
    // Wait a frame so the theme's CSS variables are on the root.
    const v = vp;
    if (!v) return;
    requestAnimationFrame(() => {
      v.setPalette(paletteFromCss());
      edit.syncEditor();
    });
  });

  // Parts keep the selection the viewport already has (set by the effect below).
  $effect(() => {
    vp?.setParts(docStore.parts);
  });

  $effect(() => {
    vp?.setSelected(docStore.selected);
  });

  // After the two above: the editor draws on top of the current meshes.
  $effect(() => {
    void docStore.parts;
    if (vp) edit.syncEditor();
  });

  $effect(() => {
    void docStore.parts;
    if (vp) void edit.syncGizmo();
  });

  // The model fills the window behind the cards; what is centred goes in the space between them.
  $effect(() => {
    const v = vp;
    const c = canvas;
    const el = stage;
    if (!v || !c || !el) return;
    const scale = settings.value.uiScale / 100;
    const place = () => {
      const [a, b] = [c.getBoundingClientRect(), el.getBoundingClientRect()];
      v.setInsets({ left: b.left - a.left, top: b.top - a.top + HINT * scale, right: a.right - b.right, bottom: a.bottom - b.bottom + DOCK * scale });
    };
    const ro = new ResizeObserver(place);
    ro.observe(el);
    ro.observe(c);
    place();
    return () => ro.disconnect();
  });

  const triangles = $derived(docStore.parts.reduce((n, p) => n + p.triangles, 0));

  // FPS readout: renders continuously while on, like a game overlay.
  $effect(() => {
    const v = vp;
    if (!v || !settings.value.showFps) return;
    let frames = 0;
    let since = performance.now();
    v.startLoop((t) => {
      frames++;
      if (t - since >= 500) {
        fps = (frames * 1000) / (t - since);
        ui.fps = fps;
        frames = 0;
        since = t;
      }
    });
    return () => {
      v.stopLoop();
      ui.fps = null;
    };
  });

  onMount(() => () => (ui.viewport = null));
</script>

<div class="scene"><canvas bind:this={canvas}></canvas></div>
<div class="stage" bind:this={stage}>
  <ToolBar />
  <button type="button" class="btn icon fit" aria-label="Show everything" title="Show everything (F)" onclick={() => vp?.frameAll()}><Icon name="fit" /></button>
  {#if docStore.error}
    <div class="toast card error" role="alert">{docStore.error}</div>
  {:else if files.note}
    <div class="toast card" role="status">{files.note}</div>
  {/if}
  {#if settings.value.showFps}
    <div class="stats card">{fps.toFixed(0)} fps · {triangles.toLocaleString("en")} triangles · last change {docStore.meshMs.toFixed(0)} ms</div>
  {/if}
</div>

<style>
  .scene {
    position: absolute;
    inset: 0;
  }
  canvas {
    display: block;
    width: 100%;
    height: 100%;
    outline: none;
  }
  .stage {
    position: relative;
    grid-area: view;
    min-width: 0;
    min-height: 0;
    pointer-events: none;
  }
  .stage > :global(*) {
    pointer-events: auto;
  }
  .stage > :global(.dock) {
    pointer-events: none;
  }
  .fit {
    position: absolute;
    top: 44px;
    right: 0;
    background: var(--card);
    box-shadow: var(--shadow-card);
  }
  .toast {
    position: absolute;
    left: 50%;
    top: 46px;
    transform: translateX(-50%);
    width: max-content;
    max-width: 90%;
    padding: 10px 18px;
    font-weight: 700;
  }
  .stats {
    position: absolute;
    top: 46px;
    left: 0;
    padding: 6px 12px;
    border-radius: 12px;
    color: var(--ink-2);
    font-size: var(--fs-xs);
    font-variant-numeric: tabular-nums;
  }
</style>
