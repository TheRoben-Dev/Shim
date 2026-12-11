<script lang="ts">
  import { onMount } from "svelte";
  import { Viewport, paletteFromCss } from "../viewport/viewport";
  import { docStore } from "../stores/doc.svelte";
  import { settings } from "../stores/settings.svelte";
  import { ui } from "../stores/ui.svelte";

  let canvas = $state<HTMLCanvasElement>();
  let vp = $state<Viewport | null>(null);
  let fps = $state(0);

  // The renderer's antialias is fixed at creation: a change makes a new one.
  $effect(() => {
    const aa = settings.value.antialias;
    if (!canvas || !settings.loaded) return;
    const v = new Viewport(canvas, { antialias: aa, pixelRatio: settings.value.pixelRatio });
    v.onPick((id) => (docStore.selected = id));
    v.onPush((p) => docStore.pushPull(p.phase, p.body, p.tri, p.distance, p.free ? 0 : settings.value.snapStep));
    v.onDrag((d) => docStore.dragMove(d.id, d.dx, d.dy, d.free ? 0 : settings.value.snapStep, d.done));
    vp = v;
    ui.viewport = v;
    return () => {
      ui.viewport = null;
      v.dispose();
      vp = null;
    };
  });

  $effect(() => {
    vp?.setPixelRatio(settings.value.pixelRatio);
  });

  $effect(() => {
    if (vp) vp.pushMode = ui.pushMode;
  });

  $effect(() => {
    void settings.themeId;
    // Wait a frame so the theme's CSS variables are on the root.
    const v = vp;
    if (v) requestAnimationFrame(() => v.setPalette(paletteFromCss()));
  });

  // Parts keep the selection the viewport already has (set by the effect below).
  $effect(() => {
    vp?.setParts(docStore.parts);
  });

  $effect(() => {
    vp?.setSelected(docStore.selected);
  });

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

<div class="model">
  <canvas bind:this={canvas}></canvas>
  <div class="overlay">
    <button
      type="button"
      class="btn ghost tiny"
      class:on={ui.pushMode}
      aria-pressed={ui.pushMode}
      title="Push/pull (P): drag a flat face to move it in or out"
      onclick={() => (ui.pushMode = !ui.pushMode)}>PUSH/PULL</button
    >
    <button type="button" class="btn ghost tiny" title="Frame everything (F)" onclick={() => vp?.frameAll()}>FIT</button>
  </div>
  {#if docStore.error}
    <div class="toast error" role="alert">{docStore.error}</div>
  {/if}
  {#if settings.value.showFps}
    <div class="fps mono">{fps.toFixed(0)} fps</div>
  {/if}
</div>

<style>
  .model {
    position: relative;
    min-width: 0;
    min-height: 0;
    overflow: hidden;
    border: 1px solid var(--line);
    background: var(--bg-0);
  }
  canvas {
    display: block;
    width: 100%;
    height: 100%;
    outline: none;
  }
  .overlay {
    position: absolute;
    top: 8px;
    right: 8px;
    display: flex;
    gap: var(--sp-3);
  }
  .overlay .btn {
    background: color-mix(in srgb, var(--bg-1) 85%, transparent);
  }
  .toast {
    position: absolute;
    left: 50%;
    bottom: 12px;
    transform: translateX(-50%);
    padding: 6px 12px;
    background: var(--bg-1);
    border: 1px solid var(--danger);
    font-size: var(--fs-sm);
  }
  .fps {
    position: absolute;
    left: 10px;
    bottom: 8px;
    color: var(--text-1);
    font-size: var(--fs-xs);
  }
</style>
