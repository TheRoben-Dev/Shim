//! Ready-made parametric parts. Each is one feature whose fields stay editable; the shapes are
//! built for printing on their back or side with no supports.

use manifold_csg::{CrossSection, JoinType, Manifold};
use serde::{Deserialize, Serialize};

use crate::{Error, Result};

const SEG: i32 = 64;

/// What a template feature makes. Sizes in mm; every part has a corner at the origin.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "name", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Template {
    /// Open box with a lip-fit lid, the lid printed beside it. `clearance` is the gap per side
    /// between lip and box wall.
    BoxLid { size: [f64; 3], wall: f64, floor: f64, corner: f64, lid: f64, lip: f64, clearance: f64 },
    /// Gridfinity bin (42 mm grid, 7 mm height units) with the standard stepped feet.
    GridfinityBin { units_x: u32, units_y: u32, height_units: u32, wall: f64, stacking_lip: bool },
    /// Gridfinity baseplate (thin, no magnets).
    GridfinityBaseplate { units_x: u32, units_y: u32 },
    /// L bracket with screw holes in each leg and an optional gusset.
    Bracket { width: f64, leg_a: f64, leg_b: f64, thickness: f64, hole: f64, gusset: bool },
    /// J hook: back plate with a screw hole, an arm and an upturned tip. Printed on its side.
    WallHook { width: f64, back: f64, reach: f64, tip: f64, thickness: f64, hole: f64 },
    /// Snap-in cable clip with a screw tab. Printed on its side.
    CableClip { cable: f64, width: f64, thickness: f64, hole: f64 },
    /// Square fan mounting plate with the fan's hole pattern and air opening.
    FanMount { fan: u32, thickness: f64, hole: f64 },
    /// Phone or tablet stand: base, leaning back and a front lip for the device.
    Stand { width: f64, depth: f64, angle: f64, device: f64, thickness: f64, lip: f64 },
}

/// Fan size → screw spacing (mm, centre to centre).
pub const FANS: [(u32, f64); 6] = [(30, 24.0), (40, 32.0), (50, 40.0), (60, 50.0), (80, 71.5), (120, 105.0)];

impl Template {
    pub fn default_name(&self) -> &'static str {
        match self {
            Self::BoxLid { .. } => "Box with lid",
            Self::GridfinityBin { .. } => "Gridfinity bin",
            Self::GridfinityBaseplate { .. } => "Gridfinity baseplate",
            Self::Bracket { .. } => "Bracket",
            Self::WallHook { .. } => "Wall hook",
            Self::CableClip { .. } => "Cable clip",
            Self::FanMount { .. } => "Fan mount",
            Self::Stand { .. } => "Stand",
        }
    }

    pub fn validate(&self) -> Result<()> {
        let pos = |what: &str, v: f64| {
            if v.is_finite() && v > 0.0 && v <= crate::document::MAX_MM {
                Ok(())
            } else {
                Err(Error::Invalid(format!("{what} must be more than 0 mm")))
            }
        };
        let units = |v: u32| {
            if (1..=10).contains(&v) {
                Ok(())
            } else {
                Err(Error::Invalid("Gridfinity sizes are 1 to 10 units".into()))
            }
        };
        match *self {
            Self::BoxLid { size, wall, floor, corner, lid, lip, clearance } => {
                for (w, v) in [("Width", size[0]), ("Depth", size[1]), ("Height", size[2]), ("Wall", wall)] {
                    pos(w, v)?;
                }
                pos("Floor", floor)?;
                pos("Lid", lid)?;
                pos("Lip", lip)?;
                if !(0.0..=2.0).contains(&clearance) || !(0.0..=50.0).contains(&corner) {
                    return Err(Error::Invalid("clearance must be 0–2 mm and corner 0–50 mm".into()));
                }
                if 2.0 * (2.0 * wall + clearance) >= size[0].min(size[1]) || floor >= size[2] {
                    return Err(Error::Invalid("walls leave no room inside".into()));
                }
                Ok(())
            }
            Self::GridfinityBin { units_x, units_y, height_units, wall, .. } => {
                units(units_x)?;
                units(units_y)?;
                if !(2..=20).contains(&height_units) {
                    return Err(Error::Invalid("height must be 2 to 20 units".into()));
                }
                if !(0.4..=5.0).contains(&wall) {
                    return Err(Error::Invalid("wall must be 0.4–5 mm".into()));
                }
                Ok(())
            }
            Self::GridfinityBaseplate { units_x, units_y } => {
                units(units_x)?;
                units(units_y)
            }
            Self::Bracket { width, leg_a, leg_b, thickness, hole, .. } => {
                pos("Width", width)?;
                pos("Thickness", thickness)?;
                pos("Hole", hole)?;
                if leg_a <= thickness || leg_b <= thickness || hole >= width {
                    return Err(Error::Invalid(
                        "legs must be longer than thick, holes narrower than the bracket".into(),
                    ));
                }
                Ok(())
            }
            Self::WallHook { width, back, reach, tip, thickness, hole } => {
                for (w, v) in
                    [("Width", width), ("Back", back), ("Reach", reach), ("Tip", tip), ("Thickness", thickness)]
                {
                    pos(w, v)?;
                }
                pos("Hole", hole)?;
                if hole >= width || back < 2.0 * thickness + hole {
                    return Err(Error::Invalid("the back plate is too small for the hole".into()));
                }
                Ok(())
            }
            Self::CableClip { cable, width, thickness, hole } => {
                pos("Cable", cable)?;
                pos("Width", width)?;
                pos("Thickness", thickness)?;
                pos("Hole", hole)?;
                if hole >= width {
                    return Err(Error::Invalid("the hole must be narrower than the clip".into()));
                }
                Ok(())
            }
            Self::FanMount { fan, thickness, hole } => {
                if !FANS.iter().any(|(f, _)| *f == fan) {
                    return Err(Error::Invalid("fan size must be 30, 40, 50, 60, 80 or 120 mm".into()));
                }
                pos("Thickness", thickness)?;
                pos("Hole", hole)
            }
            Self::Stand { width, depth, angle, device, thickness, lip } => {
                for (w, v) in
                    [("Width", width), ("Depth", depth), ("Device", device), ("Thickness", thickness), ("Lip", lip)]
                {
                    pos(w, v)?;
                }
                if !(30.0..=85.0).contains(&angle) {
                    return Err(Error::Invalid("angle must be 30–85°".into()));
                }
                Ok(())
            }
        }
    }

    pub fn solid(&self) -> Manifold {
        match *self {
            Self::BoxLid { size, wall, floor, corner, lid, lip, clearance } => {
                box_lid(size, wall, floor, corner, lid, lip, clearance)
            }
            Self::GridfinityBin { units_x, units_y, height_units, wall, stacking_lip } => {
                gridfinity_bin(units_x, units_y, height_units, wall, stacking_lip)
            }
            Self::GridfinityBaseplate { units_x, units_y } => gridfinity_baseplate(units_x, units_y),
            Self::Bracket { width, leg_a, leg_b, thickness, hole, gusset } => {
                bracket(width, leg_a, leg_b, thickness, hole, gusset)
            }
            Self::WallHook { width, back, reach, tip, thickness, hole } => {
                wall_hook(width, back, reach, tip, thickness, hole)
            }
            Self::CableClip { cable, width, thickness, hole } => cable_clip(cable, width, thickness, hole),
            Self::FanMount { fan, thickness, hole } => fan_mount(fan, thickness, hole),
            Self::Stand { width, depth, angle, device, thickness, lip } => {
                stand(width, depth, angle, device, thickness, lip)
            }
        }
    }
}

/// Rectangle `w` × `d` with corner radius `r`, corner at the origin.
fn rounded(w: f64, d: f64, r: f64) -> CrossSection {
    let r = r.clamp(0.0, w.min(d) / 2.0 - 1e-3);
    if r <= 1e-6 {
        return CrossSection::square(w, d, false);
    }
    CrossSection::square(w - 2.0 * r, d - 2.0 * r, false).translate(r, r).offset(r, JoinType::Round, 2.0, SEG)
}

/// Rounded rectangle centred at (cx, cy).
fn rounded_at(cx: f64, cy: f64, w: f64, d: f64, r: f64) -> CrossSection {
    rounded(w, d, r).translate(cx - w / 2.0, cy - d / 2.0)
}

/// Vertical cylinder through everything, for screw holes.
fn bore(x: f64, y: f64, d: f64, z0: f64, h: f64) -> Manifold {
    Manifold::cylinder(h, d / 2.0, d / 2.0, SEG, false).translate(x, y, z0)
}

fn box_lid(size: [f64; 3], wall: f64, floor: f64, corner: f64, lid: f64, lip: f64, clearance: f64) -> Manifold {
    let [w, d, h] = size;
    let outer = Manifold::extrude(&rounded(w, d, corner), h);
    let inner = Manifold::extrude(&rounded(w - 2.0 * wall, d - 2.0 * wall, (corner - wall).max(0.0)), h)
        .translate(wall, wall, floor);
    let body = outer.difference(&inner);
    // Lid: a plate the box's size, upside-down lip that drops inside the walls with `clearance`.
    let plate = Manifold::extrude(&rounded(w, d, corner), lid);
    let inset = wall + clearance;
    let ring_out = rounded(w - 2.0 * inset, d - 2.0 * inset, (corner - inset).max(0.0)).translate(inset, inset);
    let ring_in = rounded(w - 2.0 * (inset + wall), d - 2.0 * (inset + wall), (corner - inset - wall).max(0.0))
        .translate(inset + wall, inset + wall);
    let ring = Manifold::extrude(&ring_out.difference(&ring_in), lip).translate(0.0, 0.0, lid);
    let lid = plate.union(&ring).translate(w + 10.0, 0.0, 0.0);
    body.union(&lid)
}

const GF_PITCH: f64 = 42.0;
const GF_UNIT_H: f64 = 7.0;
/// Bin outline is 0.5 mm smaller than the grid; foot profile 0.8 + 1.8 + 2.15 = 4.75 mm.
const GF_GAP: f64 = 0.5;
const GF_FOOT: f64 = 4.75;

/// One stepped Gridfinity foot (or, grown, the baseplate's pocket), centred at (cx, cy).
fn gf_foot(cx: f64, cy: f64, size: f64, grow: f64) -> Manifold {
    let slab = |z: f64, inset: f64, r: f64| {
        Manifold::extrude(
            &rounded_at(cx, cy, size - 2.0 * inset + 2.0 * grow, size - 2.0 * inset + 2.0 * grow, r + grow),
            0.01,
        )
        .translate(0.0, 0.0, z)
    };
    // Bottom 0.8 at 45°, 1.8 straight, 2.15 at 45°; outer radius 3.75 at the top.
    Manifold::batch_hull(&[
        slab(0.0, 2.95, 0.8),
        slab(0.8, 2.15, 1.6),
        slab(2.6, 2.15, 1.6),
        slab(GF_FOOT - 0.01, 0.0, 3.75),
    ])
}

fn gridfinity_bin(ux: u32, uy: u32, hu: u32, wall: f64, stacking_lip: bool) -> Manifold {
    let (w, d) = (f64::from(ux) * GF_PITCH - GF_GAP, f64::from(uy) * GF_PITCH - GF_GAP);
    let h = f64::from(hu) * GF_UNIT_H;
    let mut feet = Vec::new();
    for i in 0..ux {
        for j in 0..uy {
            let c = |k: u32| f64::from(k) * GF_PITCH + GF_PITCH / 2.0 - GF_GAP / 2.0;
            feet.push(gf_foot(c(i), c(j), GF_PITCH - GF_GAP, 0.0));
        }
    }
    let base = Manifold::batch_union(&feet);
    let body = Manifold::extrude(&rounded(w, d, 3.75), h - GF_FOOT).translate(0.0, 0.0, GF_FOOT);
    let floor = GF_FOOT + 1.2;
    let cavity = Manifold::extrude(&rounded(w - 2.0 * wall, d - 2.0 * wall, (3.75 - wall).max(0.5)), h)
        .translate(wall, wall, floor);
    let mut bin = base.union(&body).difference(&cavity);
    if stacking_lip {
        // Simplified lip: a 45° ledge 2.6 mm in from the outside, so a bin above sits on it.
        let top = h;
        let ledge = Manifold::batch_hull(&[
            Manifold::extrude(&rounded(w, d, 3.75), 0.01).translate(0.0, 0.0, top),
            Manifold::extrude(&rounded(w, d, 3.75), 0.01).translate(0.0, 0.0, top + 4.4),
        ]);
        let cut = Manifold::batch_hull(&[
            Manifold::extrude(&rounded_at(w / 2.0, d / 2.0, w - 2.0 * wall, d - 2.0 * wall, 3.0), 0.01).translate(
                0.0,
                0.0,
                top - 2.6,
            ),
            Manifold::extrude(&rounded_at(w / 2.0, d / 2.0, w - 1.6, d - 1.6, 3.0), 0.01).translate(
                0.0,
                0.0,
                top + 4.41,
            ),
        ]);
        bin = bin.union(&ledge.difference(&cut));
    }
    bin
}

fn gridfinity_baseplate(ux: u32, uy: u32) -> Manifold {
    let (w, d) = (f64::from(ux) * GF_PITCH, f64::from(uy) * GF_PITCH);
    let plate = Manifold::extrude(&rounded(w, d, 4.0), GF_FOOT);
    let mut pockets = Vec::new();
    for i in 0..ux {
        for j in 0..uy {
            let c = |k: u32| f64::from(k) * GF_PITCH + GF_PITCH / 2.0;
            // The pocket is the foot grown to the full grid cell, open through the bottom.
            pockets.push(gf_foot(c(i), c(j), GF_PITCH - GF_GAP, GF_GAP / 2.0).translate(0.0, 0.0, 0.0));
            pockets.push(Manifold::extrude(&rounded_at(c(i), c(j), 36.1, 36.1, 1.0), 1.0).translate(0.0, 0.0, -0.5));
        }
    }
    plate.difference(&Manifold::batch_union(&pockets).translate(0.0, 0.0, 0.01))
}

fn bracket(width: f64, a: f64, b: f64, t: f64, hole: f64, gusset: bool) -> Manifold {
    // Leg A lies on the plate along X; leg B stands up along Z. Width runs along Y.
    let mut m = Manifold::cube(a, width, t, false).union(&Manifold::cube(t, width, b, false));
    if gusset {
        let g = (a.min(b) - t) * 0.6;
        let tri = CrossSection::from_simple_polygon(&[[t, t], [t + g, t], [t, t + g]]);
        let gw = t.min(width / 3.0);
        m = m.union(&Manifold::extrude(&tri, gw).rotate(90.0, 0.0, 0.0).translate(0.0, (width + gw) / 2.0, 0.0));
    }
    let hx = t + (a - t) / 2.0 + if gusset { (a - t) * 0.15 } else { 0.0 };
    let hz = t + (b - t) / 2.0 + if gusset { (b - t) * 0.15 } else { 0.0 };
    let down = bore(hx.min(a - hole), width / 2.0, hole, -1.0, t + 2.0);
    let across = Manifold::cylinder(t + 2.0, hole / 2.0, hole / 2.0, SEG, false).rotate(0.0, 90.0, 0.0).translate(
        -1.0,
        width / 2.0,
        hz.min(b - hole),
    );
    m.difference(&down).difference(&across)
}

/// Profile in XY, extruded `width` up Z: the part prints on its side for strength.
fn wall_hook(width: f64, back: f64, reach: f64, tip: f64, t: f64, hole: f64) -> Manifold {
    let r = reach / 2.0;
    let profile = CrossSection::batch_union(&[
        // Back plate (against the wall, x = 0..t), arm along the bottom, tip up at the end.
        CrossSection::square(t, back, false),
        CrossSection::square(reach, t, false),
        CrossSection::square(t, tip, false).translate(reach - t, 0.0),
    ]);
    // Round the inside corner so the arm doesn't snap off.
    let fillet = CrossSection::square(r.min(6.0), r.min(6.0), false)
        .translate(t, t)
        .difference(&CrossSection::circle(r.min(6.0), SEG).translate(t + r.min(6.0), t + r.min(6.0)));
    let m = Manifold::extrude(&profile.union(&fillet), width);
    let screw = Manifold::cylinder(t + 2.0, hole / 2.0, hole / 2.0, SEG, false).rotate(0.0, 90.0, 0.0).translate(
        -1.0,
        back - hole - t,
        width / 2.0,
    );
    let head = Manifold::cylinder(hole, hole / 2.0, hole, SEG, false).rotate(0.0, 90.0, 0.0).translate(
        t - hole + 0.01,
        back - hole - t,
        width / 2.0,
    );
    m.difference(&screw).difference(&head)
}

fn cable_clip(cable: f64, width: f64, t: f64, hole: f64) -> Manifold {
    let r = cable / 2.0;
    let cx = r + t;
    let cy = r + t;
    let ring = CrossSection::circle(r + t, SEG).difference(&CrossSection::circle(r, SEG)).translate(cx, cy);
    // Opening at the top, 80 % of the cable so it snaps in.
    let gap = CrossSection::square(cable * 0.8, r + t + 1.0, false).translate(cx - cable * 0.4, cy);
    let tab_len = hole * 2.5 + t;
    let tab = CrossSection::square(tab_len + cx, t, false).translate(cx, 0.0);
    let profile = ring.difference(&gap).union(&tab);
    let m = Manifold::extrude(&profile, width);
    let screw = Manifold::cylinder(t + 2.0, hole / 2.0, hole / 2.0, SEG, false).rotate(-90.0, 0.0, 0.0).translate(
        2.0 * cx + tab_len - hole * 1.25 - t / 2.0,
        -1.0,
        width / 2.0,
    );
    m.difference(&screw)
}

fn fan_mount(fan: u32, t: f64, hole: f64) -> Manifold {
    let s = f64::from(fan);
    let spacing = FANS.iter().find(|(f, _)| *f == fan).map_or(s * 0.8, |(_, sp)| *sp);
    let plate = Manifold::extrude(&rounded(s, s, s * 0.08), t);
    let c = s / 2.0;
    let mut cuts = vec![bore(c, c, s - 2.0, -1.0, t + 2.0)];
    for (dx, dy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        cuts.push(bore(c + dx * spacing / 2.0, c + dy * spacing / 2.0, hole, -1.0, t + 2.0));
    }
    plate.difference(&Manifold::batch_union(&cuts))
}

/// Side profile in XZ, extruded along Y by `width`.
fn stand(width: f64, depth: f64, angle: f64, device: f64, t: f64, lip: f64) -> Manifold {
    let a = angle.to_radians();
    // Back support: a slab from the base at x = slot leaning back at `angle` from horizontal.
    let slot = t + device + 1.0;
    let len = depth * 0.9 / a.cos().max(0.2);
    let back = CrossSection::square(len, t, false).rotate(angle).translate(slot + t * a.sin(), 0.0);
    let profile = CrossSection::batch_union(&[
        CrossSection::square(depth, t, false),
        // Front lip that stops the device sliding off.
        CrossSection::square(t, t + lip, false),
        back,
        // Rear post under the back support so it can't fold over.
        CrossSection::square(t, ((depth - t - slot) * a.tan()).max(t), false).translate(depth - t, 0.0),
    ])
    .intersection(&CrossSection::square(depth, depth * 2.0, false));
    Manifold::extrude(&profile, width).rotate(90.0, 0.0, 0.0).translate(0.0, width, 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> Vec<Template> {
        vec![
            Template::BoxLid {
                size: [60.0, 40.0, 30.0],
                wall: 2.0,
                floor: 2.0,
                corner: 4.0,
                lid: 2.0,
                lip: 4.0,
                clearance: 0.3,
            },
            Template::GridfinityBin { units_x: 2, units_y: 1, height_units: 3, wall: 1.2, stacking_lip: true },
            Template::GridfinityBaseplate { units_x: 2, units_y: 2 },
            Template::Bracket { width: 20.0, leg_a: 40.0, leg_b: 40.0, thickness: 4.0, hole: 4.5, gusset: true },
            Template::WallHook { width: 20.0, back: 40.0, reach: 30.0, tip: 12.0, thickness: 5.0, hole: 4.5 },
            Template::CableClip { cable: 6.0, width: 10.0, thickness: 2.0, hole: 3.6 },
            Template::FanMount { fan: 40, thickness: 3.0, hole: 3.4 },
            Template::Stand { width: 70.0, depth: 80.0, angle: 65.0, device: 12.0, thickness: 5.0, lip: 8.0 },
        ]
    }

    #[test]
    fn every_template_builds_a_valid_solid_on_the_plate() {
        for t in all() {
            t.validate().unwrap_or_else(|e| panic!("{t:?}: {e}"));
            let m = t.solid();
            assert!(!m.is_empty(), "{t:?} is empty");
            assert!(m.volume() > 100.0, "{t:?} volume {}", m.volume());
            let b = m.bounding_box().unwrap();
            assert!(b.min()[2] > -1e-6 && b.min()[2] < 1e-6, "{t:?} sits at z {}", b.min()[2]);
        }
    }

    #[test]
    fn gridfinity_sizes() {
        let m =
            Template::GridfinityBin { units_x: 2, units_y: 1, height_units: 3, wall: 1.2, stacking_lip: false }.solid();
        let b = m.bounding_box().unwrap();
        let (lo, hi) = (b.min(), b.max());
        assert!(((hi[0] - lo[0]) - 83.5).abs() < 1e-6 && ((hi[1] - lo[1]) - 41.5).abs() < 1e-6);
        assert!((hi[2] - 21.0).abs() < 1e-6);
    }

    #[test]
    fn lid_fits_inside_the_box() {
        let t = Template::BoxLid {
            size: [60.0, 40.0, 30.0],
            wall: 2.0,
            floor: 2.0,
            corner: 4.0,
            lid: 2.0,
            lip: 4.0,
            clearance: 0.3,
        };
        let m = t.solid();
        let b = m.bounding_box().unwrap();
        assert!((b.max()[0] - 130.0).abs() < 1e-6, "lid sits 10 mm beside the box");
        assert!(t.validate().is_ok());
        let bad = Template::BoxLid {
            size: [10.0, 10.0, 10.0],
            wall: 3.0,
            floor: 2.0,
            corner: 0.0,
            lid: 2.0,
            lip: 4.0,
            clearance: 0.3,
        };
        assert!(bad.validate().is_err());
    }
}
