/**
 * Theme definitions, carried over from Nightgrid's lib/theme/themes.ts with
 * the same token slots, plus two the viewport reads (`part`, `grid`) and the
 * text colour on accent fills. This file is the source of truth;
 * `styles/tokens.css` repeats the SHIM values for the first paint (a test
 * keeps the two in sync).
 *
 * SHIM is the Nightgrid design language in black, graphite and red: neutral
 * surfaces, one signal red for fills and selection, no cyan.
 */

export type ThemeId = "shim" | "nightgrid";

export interface ThemeTokens {
  "bg-0": string;
  "bg-1": string;
  "bg-2": string;
  line: string;
  "text-0": string;
  "text-1": string;
  /** Primary buttons, focus. */
  accent: string;
  /** Text on accent fills. */
  "on-accent": string;
  /** Links, info. */
  cyan: string;
  /** Selected items, active tab (readable as text on bg). */
  magenta: string;
  danger: string;
  ok: string;
  warn: string;
  /** Completed / neutral highlight. */
  mint: string;
  /** Model colour in the viewport. */
  part: string;
  /** Bed grid lines. */
  grid: string;
}

export interface Theme {
  id: ThemeId;
  label: string;
  /** Glow and motion; the reduce-effects setting turns them off anyway. */
  effects: boolean;
  tokens: ThemeTokens;
}

export const THEMES: Record<ThemeId, Theme> = {
  shim: {
    id: "shim",
    label: "SHIM",
    effects: true,
    tokens: {
      "bg-0": "#0A0A0B",
      "bg-1": "#111113",
      "bg-2": "#1A1A1D",
      line: "#2C2C31",
      "text-0": "#ECECEE",
      "text-1": "#9C9CA4",
      accent: "#D91E2A",
      "on-accent": "#FFFFFF",
      cyan: "#A9B4C2",
      magenta: "#FF4D57",
      danger: "#FF3347",
      ok: "#7FD99A",
      warn: "#F2A541",
      mint: "#D9D9DE",
      part: "#B9BBC2",
      grid: "#232327",
    },
  },
  nightgrid: {
    id: "nightgrid",
    label: "NIGHTGRID",
    effects: true,
    tokens: {
      "bg-0": "#07080B",
      "bg-1": "#0D0F14",
      "bg-2": "#141821",
      line: "#1F2633",
      "text-0": "#E6EDF3",
      "text-1": "#8B98A9",
      accent: "#F3E600",
      "on-accent": "#07080B",
      cyan: "#00E5FF",
      magenta: "#FF2A6D",
      danger: "#FF003C",
      ok: "#2BFF88",
      warn: "#FF9F1C",
      mint: "#BDF5EC",
      part: "#AEB8C6",
      grid: "#161B25",
    },
  },
};

export const THEME_IDS = Object.keys(THEMES) as ThemeId[];
export const TOKEN_KEYS = Object.keys(THEMES.shim.tokens) as (keyof ThemeTokens)[];

export function isThemeId(v: unknown): v is ThemeId {
  return typeof v === "string" && v in THEMES;
}

/** Writes a theme's tokens onto an element (normally `document.documentElement`). */
export function applyTheme(el: HTMLElement, id: ThemeId): void {
  const theme = THEMES[id];
  for (const [k, v] of Object.entries(theme.tokens)) {
    el.style.setProperty(`--${k}`, v);
  }
  el.dataset.theme = id;
}
