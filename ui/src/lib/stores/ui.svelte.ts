/** Cross-view UI state that doesn't belong to the document or settings. */
import type { AppInfo } from "../api";
import type { Viewport } from "../viewport/viewport";

export type View = "model" | "perf" | "settings";

class UiStore {
  view = $state<View>("model");
  info = $state<AppInfo | null>(null);
  fps = $state<number | null>(null);
  /** Viewport push/pull mode (P). */
  pushMode = $state(false);
  viewport: Viewport | null = null;
}

export const ui = new UiStore();
