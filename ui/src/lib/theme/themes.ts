/**
 * Shim's two looks. This file is the source of truth; `styles/tokens.css`
 * repeats the values for the first paint (a test keeps them in step).
 *
 * The idea is a tidy craft table: a soft green backdrop, white cards with
 * round corners, and the part itself in sunny filament as the brightest thing
 * on screen. Dark is the same table in the evening, not a black one.
 */

export type ThemeId = "light" | "dark";
/** What the setting stores; `auto` follows the system. */
export type ThemeChoice = "auto" | ThemeId;

export interface ThemeTokens {
  /** Behind everything: the viewport's backdrop. */
  ground: string;
  /** Floating cards and menus. */
  card: string;
  /** Fields and the tracks of segmented controls, set into a card. */
  sunk: string;
  /** The picked segment, lifted out of its track. */
  raised: string;
  /** Dividers. */
  line: string;
  /** Text. */
  ink: string;
  /** Quieter text. */
  "ink-2": string;
  /** Main buttons, focus, what is switched on. */
  accent: string;
  /** Text on accent fills. */
  "on-accent": string;
  /** Tint behind picked tools and rows. */
  "accent-soft": string;
  /** Shapes that cut a hole. */
  cut: string;
  danger: string;
  ok: string;
  warn: string;
  /** The model, in the viewport and on the shape tiles. */
  part: string;
  /** Lines along the model's edges. */
  "part-edge": string;
  /** What is picked in the viewport. */
  pick: string;
  /** The build plate. */
  plate: string;
  /** Plate grid, every 10 mm. */
  "plate-line": string;
  /** Plate grid, every 50 mm, and the printable area's outline. */
  "plate-major": string;
  /** X, Y and Z: the arrows in the viewport and the letters in the fields. */
  "axis-x": string;
  "axis-y": string;
  "axis-z": string;
}

export interface Theme {
  id: ThemeId;
  label: string;
  tokens: ThemeTokens;
}

export const THEMES: Record<ThemeId, Theme> = {
  light: {
    id: "light",
    label: "Light",
    tokens: {
      ground: "#DCEFE8",
      card: "#FFFFFF",
      sunk: "#F0F5F3",
      raised: "#FFFFFF",
      line: "#DDE7E3",
      ink: "#17302B",
      "ink-2": "#4F6A64",
      accent: "#0B7A6B",
      "on-accent": "#FFFFFF",
      "accent-soft": "#D3F0E9",
      cut: "#C23A4B",
      danger: "#C62F3B",
      ok: "#1B7F4B",
      warn: "#935600",
      part: "#FFC247",
      "part-edge": "#8A5200",
      pick: "#12B39A",
      plate: "#FFFFFF",
      "plate-line": "#DCE9E4",
      "plate-major": "#B4D0C7",
      "axis-x": "#CC3D50",
      "axis-y": "#3A7F2C",
      "axis-z": "#2B68CC",
    },
  },
  dark: {
    id: "dark",
    label: "Dark",
    tokens: {
      ground: "#14231F",
      card: "#20332E",
      sunk: "#182823",
      raised: "#38554C",
      line: "#344A43",
      ink: "#EDF6F2",
      "ink-2": "#A9C0B8",
      accent: "#4FD8BE",
      "on-accent": "#06251F",
      "accent-soft": "#24504A",
      cut: "#FF938E",
      danger: "#FF8F8A",
      ok: "#6FDB9B",
      warn: "#FFC56B",
      part: "#FFC247",
      "part-edge": "#6B4100",
      pick: "#2FD6B9",
      plate: "#2B423B",
      "plate-line": "#375149",
      "plate-major": "#4E6F66",
      "axis-x": "#FF8F8F",
      "axis-y": "#92DB80",
      "axis-z": "#93BCFF",
    },
  },
};

export const THEME_IDS = Object.keys(THEMES) as ThemeId[];
export const TOKEN_KEYS = Object.keys(THEMES.light.tokens) as (keyof ThemeTokens)[];

/** The theme to show. Anything unknown (settings from older builds) follows the system. */
export function resolveTheme(choice: string, systemDark: boolean): ThemeId {
  if (choice === "light" || choice === "dark") return choice;
  return systemDark ? "dark" : "light";
}

/** Writes a theme's tokens onto an element (normally `document.documentElement`). */
export function applyTheme(el: HTMLElement, id: ThemeId): void {
  for (const [k, v] of Object.entries(THEMES[id].tokens)) {
    el.style.setProperty(`--${k}`, v);
  }
  // Native bits (select lists, scrollbars, text carets) follow along.
  el.style.colorScheme = id;
  el.dataset.theme = id;
}
