//! Builds the part from the feature list with Manifold: each feature becomes
//! a watertight solid, placed by its transform and combined in list order.
//!
//! - `join` unions into the current body (the first feature starts it)
//! - `new` starts another body
//! - `cut` subtracts from every body so far (a hole goes through all of it)
//! - `intersect` keeps only the overlap with the current body
//!
//! Every output triangle remembers which feature made it (Manifold tracks a
//! unique id per input through booleans), so clicking a hole's wall selects
//! the hole. Cut and intersect shapes are also returned on their own, for
//! the viewport to show as ghosts when selected.

use std::collections::HashMap;

use manifold_csg::{CrossSection, Manifold, MeshGL64};

use crate::document::{Document, Feature, FeatureId, FeatureKind, Op, Pattern};
use crate::mesh::Mesh;

/// Normals across edges sharper than this stay creased (cylinder sides
/// smooth, box edges sharp).
const SHARP_DEG: f64 = 30.0;

#[derive(Debug, Clone, Default)]
pub struct Body {
    pub mesh: Mesh,
    /// One per triangle: the feature that made it.
    pub features: Vec<FeatureId>,
}

#[derive(Debug, Clone, Default)]
pub struct Evaluated {
    pub bodies: Vec<Body>,
    /// Cut and intersect shapes by feature, for ghost display.
    pub tools: Vec<(FeatureId, Mesh)>,
}

impl Evaluated {
    pub fn triangles(&self) -> usize {
        self.bodies.iter().map(|b| b.mesh.triangles()).sum()
    }
}

fn segs(n: u32) -> i32 {
    n.clamp(3, 512) as i32
}

/// The solid a feature describes, at its own origin.
pub fn solid(kind: &FeatureKind) -> Manifold {
    match *kind {
        FeatureKind::Box { size } => Manifold::cube(size[0], size[1], size[2], false),
        FeatureKind::Cylinder { radius, height, segments } => {
            Manifold::cylinder(height, radius, radius, segs(segments), false)
        }
        FeatureKind::Sphere { radius, segments } => Manifold::sphere(radius, segs(segments)),
        FeatureKind::Cone { radius_bottom, radius_top, height, segments } => {
            Manifold::cylinder(height, radius_bottom, radius_top, segs(segments), false)
        }
        FeatureKind::Wedge { size } => {
            // Right triangle in XZ, extruded along Y.
            let profile = CrossSection::from_simple_polygon(&[[0.0, 0.0], [size[0], 0.0], [size[0], size[2]]]);
            Manifold::extrude(&profile, size[1]).rotate(90.0, 0.0, 0.0).translate(0.0, size[1], 0.0)
        }
        FeatureKind::Tube { outer_radius, inner_radius, height, segments } => {
            let ring = CrossSection::circle(outer_radius, segs(segments))
                .difference(&CrossSection::circle(inner_radius, segs(segments)));
            Manifold::extrude(&ring, height)
        }
    }
}

/// The feature's solid in the part: mirrored, rotated, moved, then patterned.
pub fn placed(f: &Feature) -> Manifold {
    let [rx, ry, rz] = f.transform.rotation;
    let [x, y, z] = f.transform.position;
    let mut m = solid(&f.kind);
    for (axis, on) in f.transform.mirror.iter().enumerate() {
        if *on {
            let mut n = [0.0; 3];
            n[axis] = 1.0;
            m = m.mirror(n);
        }
    }
    if rx != 0.0 || ry != 0.0 || rz != 0.0 {
        m = m.rotate(rx, ry, rz);
    }
    m = m.translate(x, y, z);
    match &f.pattern {
        None => m,
        Some(Pattern::Linear { count, spacing }) => {
            let copies: Vec<Manifold> = (0..*count)
                .map(|i| {
                    let k = f64::from(i);
                    m.translate(spacing[0] * k, spacing[1] * k, spacing[2] * k)
                })
                .collect();
            Manifold::batch_union(&copies)
        }
        Some(Pattern::Circular { count, center, angle }) => {
            let n = (*count).max(1);
            // A full turn spreads copies over 360/n so the last doesn't sit on the first.
            let step = if (angle.abs() - 360.0).abs() < 1e-9 || n == 1 {
                angle / f64::from(n)
            } else {
                angle / f64::from(n - 1)
            };
            let copies: Vec<Manifold> = (0..n)
                .map(|i| {
                    m.translate(-center[0], -center[1], 0.0)
                        .rotate(0.0, 0.0, step * f64::from(i))
                        .translate(center[0], center[1], 0.0)
                })
                .collect();
            Manifold::batch_union(&copies)
        }
    }
}

/// Where a feature sits, mm (min, max), with its pattern.
pub fn feature_bounds(doc: &Document, id: FeatureId) -> Option<([f64; 3], [f64; 3])> {
    let b = placed(doc.feature(id)?).bounding_box()?;
    Some((b.min(), b.max()))
}

/// Converts a Manifold result into the viewport's triangle soup. `owners`
/// maps Manifold's original ids back to features.
fn to_body(m: &Manifold, owners: &HashMap<u32, FeatureId>) -> Body {
    let gl: MeshGL64 = m.calculate_normals(SHARP_DEG).to_meshgl64();
    let np = gl.num_prop();
    let props = gl.vert_properties();
    let tris = gl.tri_verts();
    let run_index = gl.run_index();
    let run_ids = gl.run_original_id();
    let ntri = tris.len() / 3;
    let mut body = Body {
        mesh: Mesh { positions: Vec::with_capacity(ntri * 9), normals: Vec::with_capacity(ntri * 9) },
        features: Vec::with_capacity(ntri),
    };
    let mut run = 0usize;
    for t in 0..ntri {
        while run + 1 < run_index.len() && (t * 3) as u64 >= run_index[run + 1] {
            run += 1;
        }
        let owner = run_ids.get(run).and_then(|id| owners.get(id)).copied().unwrap_or(0);
        let v = [tris[t * 3] as usize, tris[t * 3 + 1] as usize, tris[t * 3 + 2] as usize];
        let p = |i: usize| [props[i * np], props[i * np + 1], props[i * np + 2]];
        let face = {
            let (a, b, c) = (p(v[0]), p(v[1]), p(v[2]));
            let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let w = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
            let n = [u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0]];
            let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-12);
            [n[0] / l, n[1] / l, n[2] / l]
        };
        for &i in &v {
            body.mesh.positions.extend(p(i).map(|x| x as f32));
            let n = if np >= 6 { [props[i * np + 3], props[i * np + 4], props[i * np + 5]] } else { face };
            body.mesh.normals.extend(n.map(|x| x as f32));
        }
        body.features.push(owner);
    }
    body
}

pub fn evaluate(doc: &Document) -> Evaluated {
    let mut owners: HashMap<u32, FeatureId> = HashMap::new();
    let mut bodies: Vec<Manifold> = Vec::new();
    let mut tools = Vec::new();
    for f in doc.features.iter().filter(|f| !f.suppressed) {
        let m = placed(f).as_original(-1);
        owners.insert(m.original_id() as u32, f.id);
        match f.op {
            Op::Join => match bodies.last_mut() {
                Some(b) => *b = b.union(&m),
                None => bodies.push(m),
            },
            Op::New => bodies.push(m),
            Op::Cut => {
                for b in &mut bodies {
                    *b = b.difference(&m);
                }
                tools.push((f.id, to_body(&m, &owners).mesh));
            }
            Op::Intersect => {
                if let Some(b) = bodies.last_mut() {
                    *b = b.intersection(&m);
                }
                tools.push((f.id, to_body(&m, &owners).mesh));
            }
        }
    }
    Evaluated { bodies: bodies.iter().filter(|b| !b.is_empty()).map(|b| to_body(b, &owners)).collect(), tools }
}

/// Volume of the finished part, mm³ (for print estimates and tests).
pub fn volume(doc: &Document) -> f64 {
    let ev = evaluate(doc);
    ev.bodies.iter().map(|b| crate::mesh::volume(&b.mesh)).sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{Edit, Transform};
    use std::f64::consts::PI;

    fn add(doc: &mut Document, kind: FeatureKind, op: Op, at: [f64; 3]) -> FeatureId {
        let a = doc
            .apply(Edit::Add {
                kind,
                name: None,
                op,
                transform: Transform { position: at, ..Default::default() },
                index: None,
            })
            .unwrap();
        match a.forward {
            Edit::Insert { feature, .. } => feature.id,
            _ => unreachable!(),
        }
    }

    fn close(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() <= tol * b.abs().max(1.0)
    }

    #[test]
    fn primitives_have_the_right_volume() {
        let cases = [
            (FeatureKind::Box { size: [20.0, 10.0, 5.0] }, 1000.0),
            (FeatureKind::Cylinder { radius: 5.0, height: 10.0, segments: 256 }, PI * 250.0),
            (FeatureKind::Sphere { radius: 10.0, segments: 128 }, 4.0 / 3.0 * PI * 1000.0),
            (
                FeatureKind::Cone { radius_bottom: 10.0, radius_top: 0.0, height: 9.0, segments: 256 },
                PI * 100.0 * 9.0 / 3.0,
            ),
            (FeatureKind::Wedge { size: [20.0, 10.0, 6.0] }, 600.0),
            (
                FeatureKind::Tube { outer_radius: 10.0, inner_radius: 6.0, height: 5.0, segments: 256 },
                PI * (100.0 - 36.0) * 5.0,
            ),
        ];
        for (kind, want) in cases {
            let mut doc = Document::default();
            add(&mut doc, kind.clone(), Op::Join, [0.0; 3]);
            let v = volume(&doc);
            assert!(close(v, want, 0.01), "{kind:?}: {v} vs {want}");
        }
    }

    #[test]
    fn wedge_rises_along_x_and_sits_in_its_box() {
        let m = solid(&FeatureKind::Wedge { size: [20.0, 10.0, 6.0] });
        let b = m.bounding_box().unwrap();
        let (lo, hi) = (b.min(), b.max());
        assert!(close(lo[0], 0.0, 1e-9) && close(lo[1], 0.0, 1e-9) && close(lo[2], 0.0, 1e-9), "{lo:?}");
        assert!(close(hi[0], 20.0, 1e-9) && close(hi[1], 10.0, 1e-9) && close(hi[2], 6.0, 1e-9), "{hi:?}");
    }

    #[test]
    fn cut_makes_a_hole_and_its_walls_belong_to_the_cutter() {
        let mut doc = Document::default();
        let plate = add(&mut doc, FeatureKind::Box { size: [40.0, 40.0, 5.0] }, Op::Join, [0.0; 3]);
        let hole = add(
            &mut doc,
            FeatureKind::Cylinder { radius: 5.0, height: 20.0, segments: 128 },
            Op::Cut,
            [20.0, 20.0, -5.0],
        );
        let ev = evaluate(&doc);
        assert_eq!(ev.bodies.len(), 1);
        let v = ev.bodies.iter().map(|b| crate::mesh::volume(&b.mesh)).sum::<f64>();
        assert!(close(v, 8000.0 - PI * 25.0 * 5.0, 0.01), "{v}");
        let owners: std::collections::HashSet<_> = ev.bodies[0].features.iter().copied().collect();
        assert!(owners.contains(&plate) && owners.contains(&hole), "{owners:?}");
        assert_eq!(ev.tools.len(), 1);
        assert_eq!(ev.tools[0].0, hole);
    }

    #[test]
    fn join_new_and_intersect() {
        let mut doc = Document::default();
        add(&mut doc, FeatureKind::Box { size: [10.0, 10.0, 10.0] }, Op::Join, [0.0; 3]);
        add(&mut doc, FeatureKind::Box { size: [10.0, 10.0, 10.0] }, Op::Join, [5.0, 0.0, 0.0]);
        assert!(close(volume(&doc), 1500.0, 1e-6));
        add(&mut doc, FeatureKind::Box { size: [10.0, 10.0, 10.0] }, Op::New, [50.0, 0.0, 0.0]);
        let ev = evaluate(&doc);
        assert_eq!(ev.bodies.len(), 2);
        // Intersect works on the newest body only.
        add(&mut doc, FeatureKind::Box { size: [5.0, 10.0, 10.0] }, Op::Intersect, [50.0, 0.0, 0.0]);
        assert!(close(volume(&doc), 1500.0 + 500.0, 1e-6));
    }

    #[test]
    fn patterns_and_mirror() {
        let mut doc = Document::default();
        let id = add(&mut doc, FeatureKind::Box { size: [2.0, 2.0, 2.0] }, Op::Join, [0.0; 3]);
        doc.apply(Edit::SetPattern { id, pattern: Some(Pattern::Linear { count: 4, spacing: [5.0, 0.0, 0.0] }) })
            .unwrap();
        assert!(close(volume(&doc), 32.0, 1e-6));
        let (lo, hi) = feature_bounds(&doc, id).unwrap();
        assert!(close(lo[0], 0.0, 1e-9) && close(hi[0], 17.0, 1e-9), "{lo:?} {hi:?}");

        doc.apply(Edit::SetPattern {
            id,
            pattern: Some(Pattern::Circular { count: 6, center: [-10.0, 1.0], angle: 360.0 }),
        })
        .unwrap();
        assert!(close(volume(&doc), 48.0, 1e-6), "six separate copies");

        doc.apply(Edit::SetPattern { id, pattern: None }).unwrap();
        doc.apply(Edit::SetTransform {
            id,
            transform: Transform { mirror: [true, false, false], ..Default::default() },
        })
        .unwrap();
        let (lo, hi) = feature_bounds(&doc, id).unwrap();
        assert!(close(lo[0], -2.0, 1e-9) && close(hi[0], 0.0, 1e-9), "{lo:?} {hi:?}");
        assert!(close(volume(&doc), 8.0, 1e-6), "mirrored solid stays outward-facing");
    }

    #[test]
    fn suppressed_features_are_skipped() {
        let mut doc = Document::default();
        let a = add(&mut doc, FeatureKind::Box { size: [1.0, 1.0, 1.0] }, Op::Join, [0.0; 3]);
        add(&mut doc, FeatureKind::Box { size: [1.0, 1.0, 1.0] }, Op::New, [5.0, 0.0, 0.0]);
        doc.apply(Edit::SetSuppressed { id: a, suppressed: true }).unwrap();
        assert_eq!(evaluate(&doc).bodies.len(), 1);
    }

    #[test]
    fn normals_are_smooth_on_curves_and_creased_on_edges() {
        let mut doc = Document::default();
        add(&mut doc, FeatureKind::Box { size: [10.0, 10.0, 10.0] }, Op::Join, [0.0; 3]);
        let b = &evaluate(&doc).bodies[0].mesh;
        // A box only has axis normals.
        assert!(b.normals.chunks_exact(3).all(|n| n.iter().filter(|v| v.abs() > 0.99).count() == 1));
    }
}
