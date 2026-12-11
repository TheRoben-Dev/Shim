<script lang="ts">
  import Panel from "./Panel.svelte";
  import LinuxRendering from "./LinuxRendering.svelte";
  import { settings, UI_SCALE_STEPS, PIXEL_RATIO_STEPS, SNAP_STEPS } from "../stores/settings.svelte";
  import { FITS } from "../holes";
  import { ui } from "../stores/ui.svelte";
  import { updates } from "../stores/updates.svelte";
  import { THEMES, THEME_IDS } from "../theme/themes";

  const s = $derived(settings.value);
  const info = $derived(ui.info);
</script>

<div class="settings">
  <div class="col">
    <Panel title="APPEARANCE">
      <div class="rows">
        <div class="row">
          <span class="label">Theme</span>
          <div class="tabstrip sm" role="radiogroup" aria-label="Theme">
            {#each THEME_IDS as id (id)}
              <button type="button" role="radio" aria-checked={settings.themeId === id} onclick={() => void settings.update({ theme: id })}>
                <span class="sw" style:background={THEMES[id].tokens.accent}></span>{THEMES[id].label}
              </button>
            {/each}
          </div>
        </div>
        <div class="row">
          <span class="label">Interface scale</span>
          <div class="tabstrip sm" role="radiogroup" aria-label="Interface scale">
            {#each UI_SCALE_STEPS as v (v)}
              <button type="button" role="radio" aria-checked={s.uiScale === v} onclick={() => void settings.update({ uiScale: v })}>{v}%</button>
            {/each}
          </div>
        </div>
        <label class="row check">
          <span class="label">Reduce effects</span>
          <input type="checkbox" checked={s.reduceEffects} onchange={(e) => void settings.update({ reduceEffects: e.currentTarget.checked })} />
        </label>
      </div>
    </Panel>

    <Panel title="MODELLING">
      <div class="rows">
        <div class="row">
          <span class="label">New documents open in</span>
          <div class="tabstrip sm" role="radiogroup" aria-label="Default mode">
            {#each ["simple", "advanced"] as const as m (m)}
              <button type="button" role="radio" aria-checked={s.defaultMode === m} onclick={() => void settings.update({ defaultMode: m })}>{m.toUpperCase()}</button>
            {/each}
          </div>
        </div>
        <div class="row">
          <span class="label">Drag snap</span>
          <div class="tabstrip sm" role="radiogroup" aria-label="Drag snap step">
            {#each SNAP_STEPS as v (v)}
              <button type="button" role="radio" aria-checked={s.snapStep === v} onclick={() => void settings.update({ snapStep: v })}>{v === 0 ? "OFF" : `${v} MM`}</button>
            {/each}
          </div>
        </div>
        <p class="muted small">Drag a selected part to slide it across the plate. Hold Shift for no snapping.</p>
        <div class="row">
          <span class="label">Print fit</span>
          <div class="tabstrip sm" role="radiogroup" aria-label="Print fit">
            {#each FITS as fit (fit.id)}
              <button type="button" role="radio" title={fit.hint} aria-checked={s.fit === fit.id} onclick={() => void settings.update({ fit: fit.id })}>{fit.label}</button>
            {/each}
          </div>
        </div>
        <p class="muted small">How much room screw holes and lids get. Print a test piece and change it if parts are too tight or too loose.</p>
      </div>
    </Panel>

    <Panel title="VIEWPORT">
      <div class="rows">
        <div class="row">
          <span class="label">Resolution</span>
          <div class="tabstrip sm" role="radiogroup" aria-label="Viewport resolution">
            {#each PIXEL_RATIO_STEPS as v (v)}
              <button type="button" role="radio" aria-checked={s.pixelRatio === v} onclick={() => void settings.update({ pixelRatio: v })}>{v === 0 ? "DISPLAY" : `${v}×`}</button>
            {/each}
          </div>
        </div>
        <p class="muted small">Lower is faster on HiDPI screens with a weak GPU. DISPLAY matches the screen ({typeof window === "undefined" ? 1 : window.devicePixelRatio}×).</p>
        <label class="row check">
          <span class="label">Antialiasing</span>
          <input type="checkbox" checked={s.antialias} onchange={(e) => void settings.update({ antialias: e.currentTarget.checked })} />
        </label>
        <label class="row check">
          <span class="label">Frame rate readout</span>
          <input type="checkbox" checked={s.showFps} onchange={(e) => void settings.update({ showFps: e.currentTarget.checked })} />
        </label>
        <p class="muted small">The readout redraws every frame while on, which uses more power than the normal redraw-on-change.</p>
      </div>
    </Panel>
  </div>

  <div class="col">
    {#if info?.render.supported}
      <LinuxRendering render={info.render} />
    {/if}
    <Panel title="UPDATES">
      <div class="rows">
        <label class="row check">
          <span class="label">Install test builds automatically</span>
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
            <button type="button" class="btn primary tiny" onclick={() => void updates.restart()}>RESTART</button>
          {:else}
            <button type="button" class="btn ghost tiny" disabled={updates.busy} onclick={() => void updates.check()}>{updates.busy ? "CHECKING…" : "CHECK NOW"}</button>
          {/if}
        </div>
        {#if updates.error}<p class="error small">{updates.error}</p>{/if}
        <p class="muted small">New builds come from Shim's GitHub releases. Each push to main publishes one.</p>
      </div>
    </Panel>

    <Panel title="ABOUT">
      {#if info}
        <dl>
          <dt>Version</dt><dd>{info.version}</dd>
          <dt>System</dt><dd>{[info.osName, info.arch].filter(Boolean).join(" · ")}</dd>
          {#if info.desktop}<dt>Desktop</dt><dd>{info.desktop}{info.sessionType ? ` · ${info.sessionType}` : ""}</dd>{/if}
          {#if info.webkit}<dt>WebKitGTK</dt><dd>{info.webkit}</dd>{/if}
          {#if info.gpus.length}<dt>GPU</dt><dd>{info.gpus.join("; ")}</dd>{/if}
          {#if info.glRenderer}<dt>OpenGL</dt><dd>{info.glRenderer}</dd>{/if}
          {#if info.dataDir}<dt>Data</dt><dd class="verbatim">{info.dataDir}</dd>{/if}
          <dt>Licence</dt><dd>MIT</dd>
        </dl>
      {/if}
      {#if settings.error}<p class="error small">{settings.error}</p>{/if}
    </Panel>
  </div>
</div>

<style>
  .settings {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    gap: var(--sp-6);
    padding: var(--sp-6);
    overflow: auto;
    align-items: start;
    max-width: 1200px;
  }
  .col {
    display: flex;
    flex-direction: column;
    gap: var(--sp-6);
  }
  .rows {
    display: flex;
    flex-direction: column;
    gap: var(--sp-5);
  }
  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-6);
    flex-wrap: wrap;
  }
  .check input {
    accent-color: var(--accent);
    width: 16px;
    height: 16px;
  }
  .sw {
    display: inline-block;
    width: 8px;
    height: 8px;
    margin-right: 4px;
  }
  p {
    margin: 0;
    line-height: 1.5;
  }
  dl {
    display: grid;
    grid-template-columns: 100px 1fr;
    gap: 6px 12px;
    margin: 0;
    font-size: var(--fs-sm);
  }
  dt {
    color: var(--text-1);
  }
  dd {
    margin: 0;
    overflow-wrap: anywhere;
  }
</style>
