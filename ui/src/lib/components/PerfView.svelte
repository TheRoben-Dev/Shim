<script lang="ts">
  // The week-1 risk check: does WebGL in this webview keep up with a 200k
  // triangle part? Runs here on demand, or on start with `shim --perf-test`
  // (then it saves the report, prints it and quits).
  import { onMount } from "svelte";
  import Panel from "./Panel.svelte";
  import { api, errorText, inApp, type PerfConfig } from "../api";
  import { Viewport, paletteFromCss } from "../viewport/viewport";
  import { runPerf, type PerfReport, type Progress } from "../perf/runner";
  import { toMarkdown } from "../perf/report";
  import { settings } from "../stores/settings.svelte";
  import { ui } from "../stores/ui.svelte";

  interface Props {
    autorun?: PerfConfig | null;
  }
  let { autorun = null }: Props = $props();

  const SIZES = [100_000, 200_000, 500_000, 1_000_000];
  let triangles = $state(200_000);
  let seconds = $state(8);
  let stress = $state(true);

  let canvas = $state<HTMLCanvasElement>();
  let vp: Viewport | null = null;
  let running = $state(false);
  let progress = $state<Progress | null>(null);
  let report = $state<PerfReport | null>(null);
  let markdown = $state("");
  let saved = $state<string[]>([]);
  let error = $state<string | null>(null);
  let copied = $state(false);
  let ctrl: AbortController | null = null;

  onMount(() => {
    if (!canvas) return;
    vp = new Viewport(canvas, { antialias: settings.value.antialias, pixelRatio: settings.value.pixelRatio });
    vp.setPalette(paletteFromCss());
    if (autorun) {
      triangles = autorun.triangles;
      seconds = autorun.seconds;
      // Let the window settle (size, fonts) before timing anything.
      setTimeout(() => void run(true), 1500);
    }
    return () => {
      ctrl?.abort();
      vp?.dispose();
      vp = null;
    };
  });

  async function run(fromCli = false) {
    if (!vp || running) return;
    running = true;
    error = null;
    report = null;
    saved = [];
    copied = false;
    ctrl = new AbortController();
    try {
      const info = ui.info ?? (await api.appInfo());
      const r = await runPerf(vp, info, { triangles, seconds, stress, antialias: settings.value.antialias, signal: ctrl.signal, onProgress: (p) => (progress = p) });
      report = r;
      markdown = toMarkdown(r);
      saved = (await api.perfReportSave(r.stamp, markdown, JSON.stringify(r, null, 2))).paths;
      if (fromCli) await api.appExit(r.verdict === "fail" ? 2 : 0);
    } catch (e) {
      if ((e as DOMException)?.name !== "AbortError") error = errorText(e);
      if (fromCli) {
        console.error(error);
        await api.appExit(1);
      }
    } finally {
      running = false;
      progress = null;
    }
  }

  async function copy() {
    try {
      await navigator.clipboard.writeText(markdown);
    } catch {
      const t = document.createElement("textarea");
      t.value = markdown;
      document.body.append(t);
      t.select();
      document.execCommand("copy");
      t.remove();
    }
    copied = true;
    setTimeout(() => (copied = false), 2000);
  }

  const f1 = (n: number) => n.toFixed(1);
</script>

<div class="perf">
  <div class="stage">
    <canvas bind:this={canvas}></canvas>
    {#if progress}
      <div class="progress">
        <span class="label">{progress.step}</span>
        <span class="bar"><span style:width="{Math.round(progress.fraction * 100)}%"></span></span>
      </div>
    {/if}
  </div>

  <aside class="side">
    <Panel title="VIEWPORT PERFORMANCE">
      <p class="muted small">
        Orbits a test part with a fixed triangle count and times every frame, then judges it against your display's refresh rate. Leave the window alone while it runs (about {seconds * (stress ? 3 : 2) + 8} s).
      </p>
      <div class="opts">
        <span class="label">Triangles</span>
        <div class="tabstrip sm" role="radiogroup" aria-label="Triangles">
          {#each SIZES as n (n)}
            <button type="button" role="radio" aria-checked={triangles === n} disabled={running} onclick={() => (triangles = n)}>{n >= 1e6 ? `${n / 1e6}M` : `${n / 1e3}k`}</button>
          {/each}
        </div>
        <span class="label">Seconds per scene</span>
        <div class="tabstrip sm" role="radiogroup" aria-label="Seconds">
          {#each [4, 8, 15] as n (n)}
            <button type="button" role="radio" aria-checked={seconds === n} disabled={running} onclick={() => (seconds = n)}>{n}</button>
          {/each}
        </div>
        <label class="check"><input type="checkbox" bind:checked={stress} disabled={running} /> <span>Stress scene ({((triangles * 5) / 1e6).toFixed(1)}M triangles)</span></label>
      </div>
      <div class="actions">
        {#if running}
          <button type="button" class="btn ghost" onclick={() => ctrl?.abort()}>STOP</button>
        {:else}
          <button type="button" class="btn primary" onclick={() => void run()}>RUN TEST</button>
        {/if}
      </div>
      {#if !inApp}
        <p class="warn small">Browser preview: this measures this browser, not Shim's webview. Useful as a baseline.</p>
      {/if}
      {#if error}<p class="error small" role="alert">{error}</p>{/if}
    </Panel>

    {#if report}
      <Panel title="RESULT">
        <div class="verdict {report.verdict}">{report.verdict.toUpperCase()}</div>
        <table>
          <thead><tr><th>Scene</th><th>fps</th><th>p95</th><th>stutter</th></tr></thead>
          <tbody>
            {#each report.scenes as s (s.id)}
              <tr>
                <td>{s.label}<br /><span class="muted">{s.triangles.toLocaleString("en")} tris</span></td>
                <td class:bad={s.verdict === "fail"} class:meh={s.verdict === "warn"}>{f1(s.fps)}</td>
                <td>{f1(s.p95)} ms</td>
                <td>{s.jank}</td>
              </tr>
            {/each}
          </tbody>
        </table>
        <p class="muted small">
          {report.gl.renderer}<br />
          {report.refreshHz} Hz display · IPC {f1(report.ipc.ms)} ms for {(report.ipc.bytes / 1e6).toFixed(1)} MB · pick {f1(report.raycast.avgMs)} ms
        </p>
        {#each report.notes as n (n)}<p class="warn small">{n}</p>{/each}
        <div class="actions">
          <button type="button" class="btn primary" onclick={() => void copy()}>{copied ? "COPIED" : "COPY REPORT"}</button>
        </div>
        {#if saved.length}
          <p class="muted small">Saved to <span class="verbatim">{saved[0]}</span></p>
        {/if}
        <p class="muted small">Paste the report into the Shim project thread.</p>
      </Panel>
    {/if}
  </aside>
</div>

<style>
  .perf {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 360px;
    gap: var(--sp-4);
    padding: var(--sp-4);
    min-height: 0;
    height: 100%;
  }
  .stage {
    position: relative;
    min-width: 0;
    min-height: 0;
    border: 1px solid var(--line);
    overflow: hidden;
  }
  canvas {
    display: block;
    width: 100%;
    height: 100%;
  }
  .progress {
    position: absolute;
    left: 12px;
    right: 12px;
    bottom: 12px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .bar {
    height: 3px;
    background: var(--line);
  }
  .bar span {
    display: block;
    height: 100%;
    background: var(--accent);
  }
  .side {
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
    overflow: auto;
    min-height: 0;
  }
  p {
    margin: 0 0 var(--sp-4);
    line-height: 1.5;
  }
  .opts {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    margin-bottom: var(--sp-6);
  }
  .check {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: var(--fs-sm);
    margin-top: var(--sp-3);
  }
  .check input {
    accent-color: var(--accent);
  }
  .actions {
    display: flex;
    gap: var(--sp-4);
    margin-bottom: var(--sp-4);
  }
  .warn {
    color: var(--warn);
  }
  .verdict {
    font-family: var(--font-display);
    font-weight: 700;
    font-size: var(--fs-xl);
    letter-spacing: 0.2em;
    margin-bottom: var(--sp-5);
  }
  .verdict.pass {
    color: var(--ok);
  }
  .verdict.warn {
    color: var(--warn);
  }
  .verdict.fail {
    color: var(--danger);
  }
  table {
    width: 100%;
    border-collapse: collapse;
    font-size: var(--fs-sm);
    margin-bottom: var(--sp-5);
  }
  th {
    text-align: left;
    font-family: var(--font-display);
    font-size: var(--fs-xs);
    letter-spacing: var(--tracking-label);
    color: var(--text-1);
    font-weight: 600;
    padding-bottom: 4px;
  }
  td {
    padding: 4px 4px 4px 0;
    border-top: 1px solid var(--line);
    vertical-align: top;
  }
  td.bad {
    color: var(--danger);
  }
  td.meh {
    color: var(--warn);
  }
</style>
