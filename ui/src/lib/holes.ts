/**
 * Screw sizes and print fits for the hole tool. Numbers are what gets printed: a nominal size plus
 * the fit's allowance, because FDM holes come out undersized.
 */
import type { FeatureKind, HoleHead } from "./api";

export type Fit = "tight" | "normal" | "loose";
export type HeadType = HoleHead["type"];

export const FITS: { id: Fit; label: string; hint: string }[] = [
  { id: "tight", label: "TIGHT", hint: "Press fit, may need a drill" },
  { id: "normal", label: "NORMAL", hint: "Slides in by hand" },
  { id: "loose", label: "LOOSE", hint: "Clear play, for worn or wide nozzles" },
];

/** Added to every diameter (and nut width), mm. */
export const FIT_ALLOWANCE: Record<Fit, number> = { tight: 0.15, normal: 0.3, loose: 0.5 };

export interface Screw {
  name: string;
  /** Thread diameter. */
  d: number;
  /** Socket head diameter and height (ISO 4762). */
  headD: number;
  headH: number;
  /** Flat head diameter (ISO 10642). */
  sinkD: number;
  /** Hex nut across flats and height (ISO 4032). */
  nutAF: number;
  nutH: number;
}

export const SCREWS: Screw[] = [
  { name: "M2", d: 2, headD: 3.8, headH: 2, sinkD: 4.4, nutAF: 4, nutH: 1.6 },
  { name: "M2.5", d: 2.5, headD: 4.5, headH: 2.5, sinkD: 5.5, nutAF: 5, nutH: 2 },
  { name: "M3", d: 3, headD: 5.5, headH: 3, sinkD: 6.3, nutAF: 5.5, nutH: 2.4 },
  { name: "M4", d: 4, headD: 7, headH: 4, sinkD: 9.4, nutAF: 7, nutH: 3.2 },
  { name: "M5", d: 5, headD: 8.5, headH: 5, sinkD: 10.4, nutAF: 8, nutH: 4.7 },
  { name: "M6", d: 6, headD: 10, headH: 6, sinkD: 12.6, nutAF: 10, nutH: 5.2 },
  { name: "M8", d: 8, headD: 13, headH: 8, sinkD: 17.3, nutAF: 13, nutH: 6.8 },
  { name: "M10", d: 10, headD: 16, headH: 10, sinkD: 20, nutAF: 16, nutH: 8.4 },
  { name: "M12", d: 12, headD: 18, headH: 12, sinkD: 24, nutAF: 18, nutH: 10.8 },
  // Imperial (UNC), converted to mm.
  { name: "#4-40", d: 2.84, headD: 5.5, headH: 2.84, sinkD: 5.7, nutAF: 6.35, nutH: 2.4 },
  { name: "#6-32", d: 3.51, headD: 6.86, headH: 3.51, sinkD: 7, nutAF: 7.94, nutH: 2.8 },
  { name: "#8-32", d: 4.17, headD: 7.92, headH: 4.17, sinkD: 8.4, nutAF: 8.73, nutH: 3.2 },
  { name: "#10-24", d: 4.83, headD: 9.14, headH: 4.83, sinkD: 9.8, nutAF: 9.53, nutH: 3.2 },
  { name: '1/4"-20', d: 6.35, headD: 9.53, headH: 6.35, sinkD: 12.9, nutAF: 11.11, nutH: 5.6 },
  { name: '5/16"-18', d: 7.94, headD: 11.91, headH: 7.94, sinkD: 16, nutAF: 12.7, nutH: 6.9 },
  { name: '3/8"-16', d: 9.53, headD: 14.29, headH: 9.53, sinkD: 19.3, nutAF: 14.29, nutH: 8.3 },
];

const r2 = (v: number) => Math.round(v * 100) / 100;

export function headFor(s: Screw, type: HeadType, fit: Fit): HoleHead {
  const a = FIT_ALLOWANCE[fit];
  switch (type) {
    case "plain":
      return { type: "plain" };
    case "countersink":
      return { type: "countersink", diameter: r2(s.sinkD + 2 * a), angle: 90 };
    case "counterbore":
      return { type: "counterbore", diameter: r2(s.headD + 2 * a), depth: r2(s.headH + 0.2) };
    case "nutTrap":
      return { type: "nutTrap", acrossFlats: r2(s.nutAF + a), depth: r2(s.nutH + 0.2) };
  }
}

/** A hole sized for `s` at `fit`, keeping depth and through from `base` when given. */
export function holeFor(s: Screw, type: HeadType, fit: Fit, base?: Extract<FeatureKind, { type: "hole" }>): FeatureKind {
  return {
    type: "hole",
    diameter: r2(s.d + 2 * FIT_ALLOWANCE[fit]),
    depth: base?.depth ?? 10,
    through: base?.through ?? true,
    head: headFor(s, type, fit),
    segments: base?.segments ?? 48,
  };
}

/** The screw a hole was sized for at `fit`, if its diameter still matches one. */
export function screwOf(k: Extract<FeatureKind, { type: "hole" }>, fit: Fit): Screw | null {
  return SCREWS.find((s) => Math.abs(r2(s.d + 2 * FIT_ALLOWANCE[fit]) - k.diameter) < 1e-6) ?? null;
}

/**
 * Hardware that sits in a pocket: heat-set inserts, magnets, bearings, captive nuts. Each makes an
 * ordinary blind hole (or nut trap), so it can be edited like any hole afterwards.
 */
export interface Hardware {
  group: "Heat-set insert" | "Magnet" | "Bearing" | "Hex nut";
  name: string;
  /** The feature as it is added, at `fit`. */
  kind: (fit: Fit) => FeatureKind;
}

/**
 * Heat-set pockets are deliberately undersized (the insert melts in) so the fit allowance is not
 * added; sizes follow the common "short" brass inserts (OD ≈ hole + 0.5).
 */
/** size, pocket diameter, common lengths (short → long). Starting points: check the maker's sheet. */
export const INSERTS: [string, number, number[]][] = [
  ["M2", 3.2, [3, 4]],
  ["M2.5", 3.5, [4, 5.7]],
  ["M3", 4.0, [3, 4, 5.7]],
  ["M4", 5.6, [4, 8.1]],
  ["M5", 6.4, [5.8, 9.5]],
  ["M6", 8.0, [6.4, 12.7]],
  ["M8", 10.0, [8, 12.7]],
  ["M10", 12.0, [10, 12.7]],
  ["#4-40", 4.0, [3.2, 4.8]],
  ["#6-32", 4.6, [3.8, 4.8]],
  ["#8-32", 5.3, [4.8, 5.6]],
  ["#10-24", 5.9, [5.6, 6.4]],
  ['1/4"-20', 8.0, [6.4, 9.5, 12.7]],
];

/** Room below the insert for the plastic it pushes down as it melts in, mm. */
export const INSERT_MELT_ROOM = 1;
const MAGNETS: [number, number][] = [
  [6, 2],
  [6, 3],
  [8, 3],
  [10, 2],
  [10, 3],
  [12, 3],
];
const BEARINGS: [string, number, number][] = [
  ["623", 10, 4],
  ["625", 16, 5],
  ["688", 16, 5],
  ["608", 22, 7],
];

const pocket = (diameter: number, depth: number): FeatureKind => ({
  type: "hole",
  diameter: r2(diameter),
  depth: r2(depth),
  through: false,
  head: { type: "plain" },
  segments: 64,
});

export const HARDWARE: Hardware[] = [
  ...INSERTS.flatMap(([size, d, lengths]) =>
    lengths.map((len): Hardware => ({ group: "Heat-set insert", name: `Insert ${size} × ${len}`, kind: () => pocket(d, len + INSERT_MELT_ROOM) })),
  ),
  ...MAGNETS.map(([d, h]): Hardware => ({
    group: "Magnet",
    name: `Magnet ${d} × ${h}`,
    kind: (fit) => pocket(d + 2 * FIT_ALLOWANCE[fit], h + 0.2),
  })),
  ...BEARINGS.map(([name, od, w]): Hardware => ({
    group: "Bearing",
    name: `Bearing ${name}`,
    kind: (fit) => pocket(od + 2 * FIT_ALLOWANCE[fit], w + 0.2),
  })),
  ...SCREWS.map(
    (s): Hardware => ({
      group: "Hex nut",
      name: `Nut ${s.name}`,
      kind: (fit) => ({ ...(holeFor(s, "nutTrap", fit) as Extract<FeatureKind, { type: "hole" }>), through: true }),
    }),
  ),
];

export const HARDWARE_GROUPS = [...new Set(HARDWARE.map((h) => h.group))];
