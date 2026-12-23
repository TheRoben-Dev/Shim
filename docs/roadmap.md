# Roadmap notes

Requests that change the pitch's plan, with where they landed.

## Hardware pockets (Roben, 2026-12-10)

Place hardware and get a correctly sized pocket.

- Done (MVP, Advanced mode, "+ Hardware…"): heat-set inserts M2–M10 and #4-40 to 1/4"-20, each in
  its common lengths (pocket = insert length + 1 mm melt room, diameter not widened by the fit);
  magnets 6–12 mm; bearings 623/625/688/608; captive hex nuts for every screw size. Each becomes an
  ordinary hole, so diameter and depth stay editable for custom hardware.
- Screw holes cover M2–M12 and #4-40 to 3/8"-16, with countersink, counterbore and nut trap.
- Sizes live in `ui/src/lib/holes.ts` tables; adding a size is one line.
- Print check (week 6): warn when the wall or floor left around a pocket is thinner than ~1.2 mm
  (three perimeters at 0.4 mm).
- Later: per-printer/profile hole compensation (with the calibration coupon in v1), a user-editable
  hardware library.

## Direct modelling (Roben, 2026-12-23)

Drag faces, edges and vertices, with Blender's essential tools in a simpler form. Brought forward from v1.

- Done: move, rotate, scale, extrude, inset, bevel, loop cut, dissolve, subtract, duplicate, merge
  (keys and rules in the README). Edits are made per feature: numbers change where they can,
  otherwise the feature becomes an editable `shape` (`core/src/poly.rs`, `core/src/reshape.rs`).
- An edited shape is limited to 8,000 corners. Large imported meshes are better cut with other shapes.
- Later, only if a print needs it: knife, bridge, sculpting, subdivision.
- Still v1: sketches with constraints, OpenCascade fillets and STEP.
