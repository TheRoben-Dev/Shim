<script lang="ts">
  import LinuxRendering from "./LinuxRendering.svelte";
  import { settings, UI_SCALE_STEPS, PIXEL_RATIO_STEPS, SNAP_STEPS } from "../stores/settings.svelte";
  import { FITS } from "../holes";
  import { ui } from "../stores/ui.svelte";
  import { updates } from "../stores/updates.svelte";

  const THEMES = [["auto", "Match system"], ["light", "Light"], ["dark", "Dark"]] as const;
  const theme = $derived(settings.value.theme === "light" || settings.value.theme === "dark" ? settings.value.theme : "auto");
  const s = $derived(settings.value);
  const info = $derived(ui.info);
</script>

<div class="settings">
  <div class="col">
    <section class="card">
      <h2>Look</h2>
      <div class="rows">
        <div class="row">
          <span class="what">Theme</span>
          <div class="seg" role="radiogroup" aria-label="Theme">
            {#each THEMES as [id, label] (id)}
              <button type="button" role="radio" aria-checked={theme === id} onclick={() => void settings.update({ theme: id })}>{label}</button>
            {/each}
          </div>
        </div>
        <div class="row">
          <span class="what">Interface scale</span>
          <div class="seg" role="radiogroup" aria-label="Interface scale">
            {#each UI_SCALE_STEPS as v (v)}
              <button type="button" role="radio" aria-checked={s.uiScale === v} onclick={() => void settings.update({ uiScale: v })}>{v}%</button>
            {/each}
          </div>
        </div>
        <label class="toggle">
          <span class="what">Reduce motion</span>
          <input type="checkbox" checked={s.reduceEffects} onchange={(e) => void settings.update({ reduceEffects: e.currentTarget.checked })} />
        </label>
      </div>
    </section>

    <section class="card">
      <h2>Modelling</h2>
      <div class="rows">
        <div class="row">
          <span class="what">New documents open in</span>
          <div class="seg" role="radiogroup" aria-label="Default mode">
            {#each ["simple", "advanced"] as const as m (m)}
              <button type="button" role="radio" aria-checked={s.defaultMode === m} onclick={() => void settings.update({ defaultMode: m })}>{m === "simple" ? "Simple" : "Advanced"}</button>
            {/each}
          </div>
        </div>
        <div class="row">
          <span class="what">Snap while dragging</span>
          <div class="seg" role="radiogroup" aria-label="Snap while dragging step">
            {#each SNAP_STEPS as v (v)}
              <button type="button" role="radio" aria-checked={s.snapStep === v} onclick={() => void settings.update({ snapStep: v })}>{v === 0 ? "Off" : `${v} mm`}</button>
            {/each}
          </div>
        </div>
        <p class="muted small">Drag a selected part to slide it across the plate. Hold Shift for no snapping.</p>
        <div class="row">
          <span class="what">Print fit</span>
          <div class="seg" role="radiogroup" aria-label="Print fit">
            {#each FITS as fit (fit.id)}
              <button type="button" role="radio" title={fit.hint} aria-checked={s.fit === fit.id} onclick={() => void settings.update({ fit: fit.id })}>{fit.label}</button>
            {/each}
          </div>
        </div>
        <p class="muted small">How much room screw holes and lids get. Print a test piece and change it if parts are too tight or too loose.</p>
      </div>
    </section>

    <section class="card">
      <h2>3D view</h2>
      <div class="rows">
        <div class="row">
          <span class="what">Resolution</span>
          <div class="seg" role="radiogroup" aria-label="Viewport resolution">
            {#each PIXEL_RATIO_STEPS as v (v)}
              <button type="button" role="radio" aria-checked={s.pixelRatio === v} onclick={() => void settings.update({ pixelRatio: v })}>{v === 0 ? "Display" : `${v}×`}</button>
            {/each}
          </div>
        </div>
        <p class="muted small">Lower is faster on HiDPI screens with a weak GPU. Display matches the screen ({typeof window === "undefined" ? 1 : window.devicePixelRatio}×).</p>
        <label class="toggle">
          <span class="what">Smooth edges</span>
          <input type="checkbox" checked={s.antialias} onchange={(e) => void settings.update({ antialias: e.currentTarget.checked })} />
        </label>
        <label class="toggle">
          <span class="what">Show speed readout</span>
          <input type="checkbox" checked={s.showFps} onchange={(e) => void settings.update({ showFps: e.currentTarget.checked })} />
        </label>
        <p class="muted small">The readout redraws every frame while on, which uses more power than the normal redraw-on-change.</p>
        <div class="row">
          <span class="what">Speed test</span>
          <button type="button" class="btn small" onclick={() => (ui.view = "perf")}>Open speed test</button>
        </div>
      </div>
    </section>
  </div>

  <div class="col">
    {#if info?.render.supported}
      <LinuxRendering render={info.render} />
    {/if}
    <section class="card">
      <h2>Updates</h2>
      <div class="rows">
        <label class="toggle">
          <span class="what">Install test builds automatically</span>
          <input type="checkbox" checked={s.autoUpdate} onchange={(e) => void settings.update({ autoUpdate: e.currentTarget.checked })} />
        </label>
        <div class="row">
          <span class="small">
            {#if updates.installed}
              {updates.installed} is installed; restart to use it.
            {:else if updates.status?.kind === "available"}
              {updates.status.version} is available.
            {:else if updates.status?.kind === "upToDate"}
              Up to date ({updates.status.current}).
            {:else if updates.status?.kind === "notSupported"}
              {updates.status.reason}
            {:else}
              Not checked yet.
            {/if}
          </span>
          {#if updates.installed}
            <button type="button" class="btn primary small" onclick={() => void updates.restart()}>Restart</button>
          {:else}
            <button type="button" class="btn small" disabled={updates.busy} onclick={() => void updates.check()}>{updates.busy ? "Checking…" : "Check now"}</button>
          {/if}
        </div>
        {#if updates.error}<p class="error small">{updates.error}</p>{/if}
        <p class="muted small">New builds come from Shim's GitHub releases. Each push to main publishes one.</p>
      </div>
    </section>

    <section class="card">
      <h2>About</h2>
      {#if info}
        <dl>
          <dt>Version</dt><dd>{info.version}</dd>
          <dt>System</dt><dd>{[info.osName, info.arch].filter(Boolean).join(" · ")}</dd>
          {#if info.desktop}<dt>Desktop</dt><dd>{info.desktop}{info.sessionType ? ` · ${info.sessionType}` : ""}</dd>{/if}
          {#if info.webkit}<dt>WebKitGTK</dt><dd>{info.webkit}</dd>{/if}
          {#if info.gpus.length}<dt>GPU</dt><dd>{info.gpus.join("; ")}</dd>{/if}
          {#if info.glRenderer}<dt>OpenGL</dt><dd>{info.glRenderer}</dd>{/if}
          {#if info.dataDir}<dt>Data</dt><dd class="path">{info.dataDir}</dd>{/if}
          <dt>Licence</dt><dd>MIT</dd>
        </dl>
      {/if}
      {#if settings.error}<p class="error small">{settings.error}</p>{/if}
    </section>
  </div>
</div>

<style>
  .settings {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 420px), 1fr));
    gap: var(--edge);
    align-items: start;
    max-width: 1120px;
    max-height: 100%;
    margin: 0 auto;
    padding: 18px var(--edge) var(--edge);
    overflow: auto;
  }
  .col {
    display: flex;
    flex-direction: column;
    gap: var(--edge);
    min-width: 0;
  }
  .settings :global(section) {
    padding: 18px 20px 20px;
  }
  .settings :global(h2) {
    margin: 0 0 12px;
    font-size: var(--fs-lg);
    font-weight: 800;
  }
  .rows {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px 16px;
    flex-wrap: wrap;
  }
  .what {
    font-weight: 600;
  }
  p {
    margin: -6px 0 0;
  }
  dl {
    display: grid;
    grid-template-columns: 100px minmax(0, 1fr);
    gap: 6px 12px;
    margin: 0;
  }
  dt {
    color: var(--ink-2);
  }
  dd {
    margin: 0;
    overflow-wrap: anywhere;
  }
</style>
