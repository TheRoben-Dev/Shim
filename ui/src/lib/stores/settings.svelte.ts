/** App settings, and what of them shows on the page: theme, scale, motion. */
import { api, DEFAULT_SETTINGS, errorText, type AppSettings } from "../api";
import { applyTheme, resolveTheme, type ThemeId } from "../theme/themes";

export const UI_SCALE_STEPS = [90, 100, 110, 120, 130, 140, 150] as const;
export const PIXEL_RATIO_STEPS = [0, 1, 1.5, 2] as const;
export const SNAP_STEPS = [0, 0.5, 1, 5, 10] as const;

class SettingsStore {
  value = $state<AppSettings>({ ...DEFAULT_SETTINGS });
  loaded = $state(false);
  error = $state<string | null>(null);
  osReducedMotion = $state(false);
  osDark = $state(false);

  get themeId(): ThemeId {
    return resolveTheme(this.value.theme, this.osDark);
  }

  get effects(): boolean {
    return !this.value.reduceEffects && !this.osReducedMotion;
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

  /** Follows the desktop's dark mode and reduced-motion settings while Shim is open. */
  watchSystem() {
    if (typeof matchMedia === "undefined") return () => {};
    const motion = matchMedia("(prefers-reduced-motion: reduce)");
    const dark = matchMedia("(prefers-color-scheme: dark)");
    const set = () => {
      this.osReducedMotion = motion.matches;
      this.osDark = dark.matches;
    };
    set();
    motion.addEventListener("change", set);
    dark.addEventListener("change", set);
    return () => {
      motion.removeEventListener("change", set);
      dark.removeEventListener("change", set);
    };
  }
}

export const settings = new SettingsStore();
