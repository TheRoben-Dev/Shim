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
