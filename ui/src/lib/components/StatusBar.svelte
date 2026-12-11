<script lang="ts">
  import { docStore } from "../stores/doc.svelte";
  import { ui } from "../stores/ui.svelte";

  const tris = $derived(docStore.parts.reduce((n, p) => n + p.triangles, 0));
  const r = $derived(ui.info?.render);
</script>

<footer class="status">
  <span>{docStore.doc?.features.length ?? 0} features</span>
  <span>{tris.toLocaleString("en")} triangles</span>
  <span title="Evaluate + IPC + decode for the last change">mesh {docStore.meshMs.toFixed(1)} ms</span>
  {#if ui.fps !== null}<span>{ui.fps.toFixed(0)} fps</span>{/if}
  <span class="spacer"></span>
  {#if docStore.state?.undoLabel}<span class="muted">last: {docStore.state.undoLabel}</span>{/if}
  {#if r?.supported}<span title="Linux webview render mode">render {r.applied}{r.slow ? " (CPU copy)" : ""}</span>{/if}
  <span>A1 mini · 180 mm</span>
  <span class="muted">{ui.info?.version ?? ""}</span>
</footer>

<style>
  .status {
    display: flex;
    align-items: center;
    gap: var(--sp-7);
    height: var(--strip-h);
    flex: 0 0 auto;
    overflow: hidden;
    white-space: nowrap;
    padding: 0 var(--sp-6);
    border-top: 1px solid var(--line);
    background: var(--bg-1);
    color: var(--text-1);
    font-size: var(--fs-xs);
    white-space: nowrap;
    overflow: hidden;
  }
  .spacer {
    flex: 1;
  }
</style>
