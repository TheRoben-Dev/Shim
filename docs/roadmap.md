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
