//! Print checks for the A1 mini: does the part fit, sit on the plate, print without supports,
//! and leave enough plastic around pockets? Advice, not errors: nothing here blocks export.

use serde::Serialize;

use crate::document::{Document, FeatureId, FeatureKind, HoleHead, Op};
use crate::eval::{evaluate, Evaluated};

/// A1 mini build volume, mm.
pub const BED: [f64; 3] = [180.0, 180.0, 180.0];
/// Thinnest wall or floor worth printing: three 0.4 mm perimeters.
pub const MIN_WALL: f64 = 1.2;
/// Downward faces steeper than this from vertical need support.
pub const OVERHANG_DEG: f64 = 45.0;
/// Smallest letters that stay readable with a 0.4 mm nozzle.
pub const MIN_TEXT: f64 = 4.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Level {
    Ok,
    Info,
    Warn,
    Error,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    pub level: Level,
    pub title: String,
    pub detail: String,
    /// The feature it's about, when there is one.
    pub feature: Option<FeatureId>,
}

fn check(level: Level, title: impl Into<String>, detail: impl Into<String>, feature: Option<FeatureId>) -> Check {
    Check { level, title: title.into(), detail: detail.into(), feature }
}

type V = [f64; 3];

fn tris(ev: &Evaluated) -> impl Iterator<Item = [V; 3]> + '_ {
    ev.bodies.iter().flat_map(|b| {
        b.mesh.positions.chunks_exact(9).map(|t| {
            let p = |i: usize| [f64::from(t[i]), f64::from(t[i + 1]), f64::from(t[i + 2])];
            [p(0), p(3), p(6)]
        })
    })
}

fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Nearest hit along a ray (Möller–Trumbore), ignoring hits closer than 1 µm.
fn ray(ev: &Evaluated, o: V, d: V) -> Option<f64> {
    let mut best: Option<f64> = None;
    for [a, b, c] in tris(ev) {
        let (e1, e2) = (sub(b, a), sub(c, a));
        let p = cross(d, e2);
        let det = dot(e1, p);
        if det.abs() < 1e-12 {
            continue;
        }
        let s = sub(o, a);
        let u = dot(s, p) / det;
        if !(0.0..=1.0).contains(&u) {
            continue;
        }
        let q = cross(s, e1);
        let v = dot(d, q) / det;
        if v < 0.0 || u + v > 1.0 {
            continue;
        }
        let t = dot(e2, q) / det;
        if t > 1e-3 && best.map_or(true, |b| t < b) {
            best = Some(t);
        }
    }
    best
}

/// Rotates `v` by Euler degrees, X then Y then Z (the transform's order).
fn rotate(v: V, deg: V) -> V {
    let [x, y, z] = deg.map(f64::to_radians);
    let v = [v[0], v[1] * x.cos() - v[2] * x.sin(), v[1] * x.sin() + v[2] * x.cos()];
    let v = [v[0] * y.cos() + v[2] * y.sin(), v[1], -v[0] * y.sin() + v[2] * y.cos()];
    [v[0] * z.cos() - v[1] * z.sin(), v[0] * z.sin() + v[1] * z.cos(), v[2]]
}

pub fn run(doc: &Document) -> Vec<Check> {
    let ev = evaluate(doc);
    let mut out = Vec::new();
    if ev.bodies.is_empty() {
        out.push(check(Level::Info, "Nothing to print yet", "Add a shape or a template.", None));
        return out;
    }

    // Size and placement.
    let mut lo = [f64::MAX; 3];
    let mut hi = [f64::MIN; 3];
    for t in tris(&ev) {
        for p in t {
            for i in 0..3 {
                lo[i] = lo[i].min(p[i]);
                hi[i] = hi[i].max(p[i]);
            }
        }
    }
    let size = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
    let dims = format!("{:.1} × {:.1} × {:.1} mm", size[0], size[1], size[2]);
    if size.iter().zip(BED).any(|(s, b)| *s > b + 1e-6) {
        out.push(check(
            Level::Error,
            "Too big for the A1 mini",
            format!("The part is {dims}; the plate takes 180 × 180 × 180 mm."),
            None,
        ));
    } else if lo[0] < -1e-6 || lo[1] < -1e-6 || hi[0] > BED[0] + 1e-6 || hi[1] > BED[1] + 1e-6 {
        out.push(check(
            Level::Warn,
            "Off the plate",
            format!("It fits ({dims}) but hangs over the edge. Use Center to bring it back."),
            None,
        ));
    }
    if lo[2] < -0.01 {
        out.push(check(
            Level::Error,
            "Below the plate",
            format!("The lowest point is {:.2} mm under the plate. Use Set on plate.", -lo[2]),
            None,
        ));
    } else if lo[2] > 0.01 {
        out.push(check(
            Level::Error,
            "Floating",
            format!("The lowest point is {:.2} mm above the plate. Use Set on plate.", lo[2]),
            None,
        ));
    }

    // Overhangs: downward faces steeper than 45° from vertical, not resting on the plate.
    let limit = (90.0 - OVERHANG_DEG).to_radians().sin();
    let mut area = 0.0;
    for [a, b, c] in tris(&ev) {
        let n = cross(sub(b, a), sub(c, a));
        let len = dot(n, n).sqrt();
        if len < 1e-12 {
            continue;
        }
        let nz = n[2] / len;
        let low = a[2].min(b[2]).min(c[2]);
        if nz < -limit && low > lo[2] + 0.05 {
            area += len / 2.0;
        }
    }
    if area > 25.0 {
        out.push(check(
            Level::Warn,
            "Overhangs need support",
            format!("{area:.0} mm² faces down at more than 45°. Turn the part, add a chamfer, or enable supports."),
            None,
        ));
    }

    // Pockets and blind holes: plastic left below and around them.
    for f in doc.features.iter().filter(|f| !f.suppressed && f.op == Op::Cut) {
        let FeatureKind::Hole { diameter, depth, through: false, head, .. } = f.kind else { continue };
        let mut axis = rotate([0.0, 0.0, -1.0], f.transform.rotation);
        let mut top = f.transform.position;
        if f.transform.mirror[2] {
            axis = rotate([0.0, 0.0, 1.0], f.transform.rotation);
        }
        // Mirroring X/Y doesn't move a round hole's axis enough to matter for this check.
        let bottom = [top[0] + axis[0] * depth, top[1] + axis[1] * depth, top[2] + axis[2] * depth];
        if let Some(floor) = ray(&ev, bottom, axis) {
            if floor < MIN_WALL {
                out.push(check(
                    Level::Warn,
                    format!("Thin floor under {}", f.name),
                    format!("Only {floor:.2} mm below the pocket; {MIN_WALL} mm or more prints solid."),
                    Some(f.id),
                ));
            }
        }
        // Side walls: look sideways from the axis halfway down, past the widest part of the pocket.
        let r = match head {
            HoleHead::Plain => diameter / 2.0,
            HoleHead::Countersink { diameter: d, .. } | HoleHead::Counterbore { diameter: d, .. } => {
                d.max(diameter) / 2.0
            }
            HoleHead::NutTrap { across_flats, .. } => across_flats / 3f64.sqrt(),
        };
        top = [top[0] + axis[0] * depth / 2.0, top[1] + axis[1] * depth / 2.0, top[2] + axis[2] * depth / 2.0];
        let side = if axis[2].abs() > 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 0.0, 1.0] };
        let other = cross(axis, side);
        let thinnest = [side, other, side.map(|v| -v), other.map(|v| -v)]
            .into_iter()
            .filter_map(|d| ray(&ev, top, d).map(|t| t - r))
            .fold(f64::MAX, f64::min);
        if thinnest < MIN_WALL && thinnest > -1e-6 && thinnest < f64::MAX {
            out.push(check(
                Level::Warn,
                format!("Thin wall beside {}", f.name),
                format!("About {thinnest:.2} mm of wall; {MIN_WALL} mm or more prints solid."),
                Some(f.id),
            ));
        }
    }

    // Small text.
    for f in doc.features.iter().filter(|f| !f.suppressed) {
        if let FeatureKind::Text { size, .. } = f.kind {
            if size < MIN_TEXT {
                out.push(check(
                    Level::Warn,
                    format!("Small text in {}", f.name),
                    format!("{size:.1} mm letters may blur; {MIN_TEXT} mm or more reads cleanly."),
                    Some(f.id),
                ));
            }
        }
    }

    if !out.iter().any(|c| matches!(c.level, Level::Warn | Level::Error)) {
        out.insert(0, check(Level::Ok, "Ready to print", format!("{dims}, on the plate, no steep overhangs."), None));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{Edit, Transform};

    fn add(doc: &mut Document, kind: FeatureKind, op: Op, at: V) {
        doc.apply(Edit::Add {
            kind,
            name: None,
            op,
            transform: Transform { position: at, ..Default::default() },
            index: None,
        })
        .unwrap();
    }
    fn titles(doc: &Document) -> Vec<String> {
        run(doc).into_iter().map(|c| c.title).collect()
    }

    #[test]
    fn plain_box_is_ready() {
        let mut d = Document::default();
        add(&mut d, FeatureKind::Box { size: [20.0, 20.0, 10.0] }, Op::Join, [80.0, 80.0, 0.0]);
        assert_eq!(run(&d)[0].level, Level::Ok);
    }

    #[test]
    fn placement_problems() {
        let mut d = Document::default();
        add(&mut d, FeatureKind::Box { size: [200.0, 20.0, 10.0] }, Op::Join, [0.0, 0.0, 0.0]);
        assert!(titles(&d).contains(&"Too big for the A1 mini".into()));
        let mut d = Document::default();
        add(&mut d, FeatureKind::Box { size: [20.0, 20.0, 10.0] }, Op::Join, [170.0, 0.0, 5.0]);
        let t = titles(&d);
        assert!(t.contains(&"Off the plate".into()) && t.contains(&"Floating".into()), "{t:?}");
    }

    #[test]
    fn overhang_on_a_t_shape() {
        let mut d = Document::default();
        add(&mut d, FeatureKind::Box { size: [10.0, 10.0, 20.0] }, Op::Join, [80.0, 80.0, 0.0]);
        add(&mut d, FeatureKind::Box { size: [40.0, 10.0, 5.0] }, Op::Join, [65.0, 80.0, 20.0]);
        assert!(titles(&d).contains(&"Overhangs need support".into()));
    }

    #[test]
    fn thin_floor_and_wall_round_a_pocket() {
        let mut d = Document::default();
        add(&mut d, FeatureKind::Box { size: [20.0, 20.0, 6.0] }, Op::Join, [80.0, 80.0, 0.0]);
        let pocket =
            |depth| FeatureKind::Hole { diameter: 6.0, depth, through: false, head: HoleHead::Plain, segments: 48 };
        add(&mut d, pocket(5.5), Op::Cut, [90.0, 90.0, 6.0]);
        assert!(titles(&d).iter().any(|t| t.starts_with("Thin floor")), "{:?}", titles(&d));
        let mut d = Document::default();
        add(&mut d, FeatureKind::Box { size: [20.0, 20.0, 6.0] }, Op::Join, [80.0, 80.0, 0.0]);
        add(&mut d, pocket(3.0), Op::Cut, [83.5, 90.0, 6.0]);
        let t = titles(&d);
        assert!(
            t.iter().any(|t| t.starts_with("Thin wall")) && !t.iter().any(|t| t.starts_with("Thin floor")),
            "{t:?}"
        );
    }
}
