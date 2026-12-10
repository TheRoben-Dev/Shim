<script lang="ts">
  // Settings → LINUX RENDERING, ported from Nightgrid (its D-211): how
  // WebKitGTK draws the window, read before the webview starts, so a change
  // applies on restart. For Shim this is also the main lever on WebGL speed.
  import Panel from "./Panel.svelte";
  import { api, errorText, type RenderInfo, type RenderMode } from "../api";

  interface Props {
    render: RenderInfo;
  }
  let { render: initial }: Props = $props();
  let render = $state<RenderInfo | null>(null);
  const r = $derived(render ?? initial);
  let error = $state<string | null>(null);

  const MODES: { id: RenderMode; label: string; hint: string }[] = [
    { id: "auto", label: "AUTO", hint: "GPU, except Compatible on NVIDIA drivers older than 555 with the closed kernel module." },
    {
      id: "gpu",
      label: "GPU",
      hint: "WebKitGTK's fast DMA-BUF path. Fastest for the viewport when it works; on NVIDIA under Wayland Shim also turns the driver's explicit sync off, which fixes blank windows on most setups.",
    },
    {
      id: "compat",
      label: "COMPATIBLE",
      hint: "DMA-BUF off. Works on every driver, but each frame is copied through the CPU, which costs frame rate on a large viewport.",
    },
    { id: "software", label: "SOFTWARE", hint: "No GPU compositing at all. Last resort if the other two flicker or stay blank; WebGL will be slow." },
  ];

  const selected = $derived(r.pending ?? r.chosen);
  const label = (m: RenderMode) => MODES.find((x) => x.id === m)?.label ?? m;

  async function pick(mode: RenderMode) {
    error = null;
    try {
      render = await api.renderModeSet(mode);
    } catch (e) {
      error = errorText(e);
    }
  }
</script>

<Panel title="LINUX RENDERING">
  <div class="tabstrip sm" role="radiogroup" aria-label="Linux rendering">
    {#each MODES as m (m.id)}
      <button type="button" role="radio" aria-checked={selected === m.id} onclick={() => void pick(m.id)}>{m.label}</button>
    {/each}
  </div>
  <p class="muted small">{MODES.find((m) => m.id === selected)?.hint}</p>
  <p class="small">
    Running: <b>{label(r.applied)}</b>{r.chosen === "auto" ? " (auto)" : ""} · {r.nvidia ? "NVIDIA driver" : "no NVIDIA driver"} · {r.wayland ? "Wayland" : "X11"}{r.slow ? " · CPU copy path" : ""}
  </p>
  {#if r.envOverride}
    <p class="muted small">{r.envOverride} is set in the environment, so it decides instead of this setting.</p>
  {/if}
  {#if r.pending}
    <p class="muted small">{label(r.pending)} applies when Shim restarts.</p>
  {/if}
  <p class="muted small">To try a mode once without saving it: <code>shim --render gpu</code> (or <code>SHIM_RENDER=gpu</code>).</p>
  {#if error}<p class="error small" role="alert">{error}</p>{/if}
</Panel>

<style>
  p {
    margin: 8px 0 0;
    line-height: 1.5;
  }
</style>
