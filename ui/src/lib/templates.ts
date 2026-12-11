/**
 * Template parts: defaults and the fields the inspector shows for each. The shapes themselves are
 * built in Rust (core/src/templates.rs); keep field names in step with it.
 */
import type { FeatureKind } from "./api";
import { FIT_ALLOWANCE, type Fit } from "./holes";

export type TemplatePart =
  | { name: "boxLid"; size: [number, number, number]; wall: number; floor: number; corner: number; lid: number; lip: number; clearance: number }
  | { name: "gridfinityBin"; unitsX: number; unitsY: number; heightUnits: number; wall: number; stackingLip: boolean }
  | { name: "gridfinityBaseplate"; unitsX: number; unitsY: number }
  | { name: "bracket"; width: number; legA: number; legB: number; thickness: number; hole: number; gusset: boolean }
  | { name: "wallHook"; width: number; back: number; reach: number; tip: number; thickness: number; hole: number }
  | { name: "cableClip"; cable: number; width: number; thickness: number; hole: number }
  | { name: "fanMount"; fan: number; thickness: number; hole: number }
  | { name: "stand"; width: number; depth: number; angle: number; device: number; thickness: number; lip: number };

export type FieldSpec =
  | { key: string; label: string; type: "mm"; min?: number; advanced?: boolean; index?: number }
  | { key: string; label: string; type: "int"; min: number; max: number }
  | { key: string; label: string; type: "deg"; min: number; max: number }
  | { key: string; label: string; type: "bool" }
  | { key: string; label: string; type: "choice"; options: number[]; unit: string };

export interface TemplateSpec {
  name: TemplatePart["name"];
  label: string;
  hint: string;
  make: (fit: Fit) => TemplatePart;
  fields: FieldSpec[];
}

/** Lid clearance per side for each fit. */
const lidGap = (fit: Fit) => Math.round((FIT_ALLOWANCE[fit] + 0.05) * 100) / 100;

export const TEMPLATES: TemplateSpec[] = [
  {
    name: "boxLid",
    label: "Box with lid",
    hint: "Open box and a lip-fit lid, printed side by side",
    make: (fit) => ({ name: "boxLid", size: [60, 40, 30], wall: 2, floor: 2, corner: 4, lid: 2, lip: 4, clearance: lidGap(fit) }),
    fields: [
      { key: "size", index: 0, label: "Width", type: "mm" },
      { key: "size", index: 1, label: "Depth", type: "mm" },
      { key: "size", index: 2, label: "Height", type: "mm" },
      { key: "wall", label: "Wall", type: "mm", min: 0.4 },
      { key: "floor", label: "Floor", type: "mm", min: 0.4 },
      { key: "corner", label: "Corner radius", type: "mm", min: 0 },
      { key: "lid", label: "Lid thickness", type: "mm", min: 0.4, advanced: true },
      { key: "lip", label: "Lid lip", type: "mm", min: 0.4, advanced: true },
      { key: "clearance", label: "Lid gap", type: "mm", min: 0 },
    ],
  },
  {
    name: "gridfinityBin",
    label: "Gridfinity bin",
    hint: "42 mm grid bin with standard feet",
    make: () => ({ name: "gridfinityBin", unitsX: 2, unitsY: 1, heightUnits: 3, wall: 1.2, stackingLip: true }),
    fields: [
      { key: "unitsX", label: "Units X", type: "int", min: 1, max: 10 },
      { key: "unitsY", label: "Units Y", type: "int", min: 1, max: 10 },
      { key: "heightUnits", label: "Height (7 mm)", type: "int", min: 2, max: 20 },
      { key: "wall", label: "Wall", type: "mm", min: 0.4 },
      { key: "stackingLip", label: "Stacking lip", type: "bool" },
    ],
  },
  {
    name: "gridfinityBaseplate",
    label: "Gridfinity baseplate",
    hint: "Grid the bins sit in (A1 mini fits 4 × 4)",
    make: () => ({ name: "gridfinityBaseplate", unitsX: 3, unitsY: 3 }),
    fields: [
      { key: "unitsX", label: "Units X", type: "int", min: 1, max: 10 },
      { key: "unitsY", label: "Units Y", type: "int", min: 1, max: 10 },
    ],
  },
  {
    name: "bracket",
    label: "L bracket",
    hint: "Corner bracket with a screw hole in each leg",
    make: (fit) => ({ name: "bracket", width: 20, legA: 40, legB: 40, thickness: 4, hole: 4 + 2 * FIT_ALLOWANCE[fit], gusset: true }),
    fields: [
      { key: "width", label: "Width", type: "mm" },
      { key: "legA", label: "Leg A", type: "mm" },
      { key: "legB", label: "Leg B", type: "mm" },
      { key: "thickness", label: "Thickness", type: "mm", min: 0.4 },
      { key: "hole", label: "Hole ⌀", type: "mm" },
      { key: "gusset", label: "Gusset", type: "bool" },
    ],
  },
  {
    name: "wallHook",
    label: "Wall hook",
    hint: "J hook with a countersunk screw hole; prints on its side",
    make: (fit) => ({ name: "wallHook", width: 20, back: 40, reach: 30, tip: 12, thickness: 5, hole: 4 + 2 * FIT_ALLOWANCE[fit] }),
    fields: [
      { key: "width", label: "Width", type: "mm" },
      { key: "back", label: "Back height", type: "mm" },
      { key: "reach", label: "Reach", type: "mm" },
      { key: "tip", label: "Tip height", type: "mm" },
      { key: "thickness", label: "Thickness", type: "mm", min: 0.4 },
      { key: "hole", label: "Hole ⌀", type: "mm" },
    ],
  },
  {
    name: "cableClip",
    label: "Cable clip",
    hint: "Snap-in clip with a screw tab",
    make: (fit) => ({ name: "cableClip", cable: 6, width: 10, thickness: 2, hole: 3 + 2 * FIT_ALLOWANCE[fit] }),
    fields: [
      { key: "cable", label: "Cable ⌀", type: "mm" },
      { key: "width", label: "Width", type: "mm" },
      { key: "thickness", label: "Thickness", type: "mm", min: 0.4 },
      { key: "hole", label: "Hole ⌀", type: "mm" },
    ],
  },
  {
    name: "fanMount",
    label: "Fan mount",
    hint: "Plate with a fan's screw pattern and air opening",
    make: (fit) => ({ name: "fanMount", fan: 40, thickness: 3, hole: 3 + 2 * FIT_ALLOWANCE[fit] }),
    fields: [
      { key: "fan", label: "Fan", type: "choice", options: [30, 40, 50, 60, 80, 120], unit: "mm" },
      { key: "thickness", label: "Thickness", type: "mm", min: 0.4 },
      { key: "hole", label: "Hole ⌀", type: "mm" },
    ],
  },
  {
    name: "stand",
    label: "Phone stand",
    hint: "Leaning stand with a front lip",
    make: () => ({ name: "stand", width: 70, depth: 80, angle: 65, device: 12, thickness: 5, lip: 8 }),
    fields: [
      { key: "width", label: "Width", type: "mm" },
      { key: "depth", label: "Depth", type: "mm" },
      { key: "angle", label: "Angle", type: "deg", min: 30, max: 85 },
      { key: "device", label: "Device thickness", type: "mm" },
      { key: "thickness", label: "Thickness", type: "mm", min: 0.4 },
      { key: "lip", label: "Lip height", type: "mm" },
    ],
  },
];

export const templateKind = (spec: TemplateSpec, fit: Fit): FeatureKind => ({ type: "template", part: spec.make(fit) });

export const specOf = (part: TemplatePart) => TEMPLATES.find((t) => t.name === part.name)!;

/** Reads a field's value from a part. */
export function fieldValue(part: TemplatePart, f: FieldSpec): number | boolean {
  const v = (part as unknown as Record<string, unknown>)[f.key];
  if (Array.isArray(v) && "index" in f && f.index !== undefined) return v[f.index] as number;
  return v as number | boolean;
}

/** A copy of `part` with one field changed. */
export function withField(part: TemplatePart, f: FieldSpec, value: number | boolean): TemplatePart {
  const next = { ...part } as unknown as Record<string, unknown>;
  if ("index" in f && f.index !== undefined) {
    const arr = [...(next[f.key] as number[])];
    arr[f.index] = value as number;
    next[f.key] = arr;
  } else {
    next[f.key] = value;
  }
  return next as unknown as TemplatePart;
}
