/** App settings, after Nightgrid's stores/settings.svelte.ts (trimmed to what Shim has). */
import { api, DEFAULT_SETTINGS, errorText, type AppSettings } from "../api";
import { applyTheme, isThemeId, THEMES, type ThemeId } from "../theme/themes";

export const UI_SCALE_STEPS = [90, 100, 110, 120, 130, 140, 150] as const;
export const PIXEL_RATIO_STEPS = [0, 1, 1.5, 2] as const;
export const SNAP_STEPS = [0, 0.5, 1, 5, 10] as const;

class SettingsStore {
  value = $state<AppSettings>({ ...DEFAULT_SETTINGS });
  loaded = $state(false);
  error = $state<string | null>(null);
  osReducedMotion = $state(false);

  get themeId(): ThemeId {
    return isThemeId(this.value.theme) ? this.value.theme : "shim";
  }

  get effects(): boolean {
    return THEMES[this.themeId].effects && !this.value.reduceEffects && !this.osReducedMotion;
  }

  async load() {
    try {
      this.value = { ...DEFAULT_SETTINGS, ...(await api.settingsGet()) };
      this.error = null;
    } catch (e) {
      this.error = errorText(e);
    } finally {
      this.loaded = true;
    }
  }

  async update(patch: Partial<AppSettings>) {
    const prev = this.value;
    this.value = { ...prev, ...patch };
    try {
      this.value = await api.settingsSet(this.value);
      this.error = null;
    } catch (e) {
      this.value = prev;
      this.error = errorText(e);
    }
  }

  /** Push current settings onto the document root. */
  apply(root: HTMLElement = document.documentElement) {
    applyTheme(root, this.themeId);
    root.dataset.effects = this.effects ? "on" : "off";
    root.style.setProperty("--ui-scale", String(this.value.uiScale / 100));
  }

  watchReducedMotion() {
    if (typeof matchMedia === "undefined") return () => {};
    const mq = matchMedia("(prefers-reduced-motion: reduce)");
    const set = () => (this.osReducedMotion = mq.matches);
    set();
    mq.addEventListener("change", set);
    return () => mq.removeEventListener("change", set);
  }
}

export const settings = new SettingsStore();
