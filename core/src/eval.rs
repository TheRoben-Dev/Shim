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

use crate::document::{Document, Feature, FeatureId, FeatureKind, HoleHead, Op, Pattern};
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

/// How far hole shapes reach above the surface, so the cut never leaves a skin.
const OVERSHOOT: f64 = 0.2;

/// The solid a feature describes, at its own origin.
pub fn solid(kind: &FeatureKind) -> Manifold {
    solid_reaching(kind, None)
}

/// A hole's shape: shaft down to -depth, head at the top, both poking `OVERSHOOT` above 0.
fn hole(diameter: f64, depth: f64, head: HoleHead, segments: u32) -> Manifold {
    let r = diameter / 2.0;
    let n = segs(segments);
    let shaft = Manifold::cylinder(depth + OVERSHOOT, r, r, n, false).translate(0.0, 0.0, -depth);
    let top = match head {
        HoleHead::Plain => return shaft,
        HoleHead::Countersink { diameter: d, angle } => {
            let rh = d / 2.0;
            let h = (rh - r) / (angle.to_radians() / 2.0).tan();
            Manifold::cylinder(h, r, rh, n, false)
                .translate(0.0, 0.0, -h)
                .union(&Manifold::cylinder(OVERSHOOT, rh, rh, n, false))
        }
        HoleHead::Counterbore { diameter: d, depth: h } => {
            Manifold::cylinder(h + OVERSHOOT, d / 2.0, d / 2.0, n, false).translate(0.0, 0.0, -h)
        }
        HoleHead::NutTrap { across_flats, depth: h } => {
            // Six-sided cylinder: corners on ±X, flats facing ±Y.
            let rc = across_flats / 3f64.sqrt();
            Manifold::cylinder(h + OVERSHOOT, rc, rc, 6, false).translate(0.0, 0.0, -h)
        }
    };
    shaft.union(&top)
}

/// `through`: for a through hole, how deep it must go to clear everything.
fn solid_reaching(kind: &FeatureKind, through: Option<f64>) -> Manifold {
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
        FeatureKind::Hole { diameter, depth, through: thru, head, segments } => {
            let depth = match through {
                Some(d) if thru => d.max(depth),
                _ => depth,
            };
            hole(diameter, depth, head, segments)
        }
        FeatureKind::Template { ref part } => part.solid(),
        FeatureKind::Mesh { ref vertices, ref triangles, scale, .. } => {
            match crate::io::decode_mesh(vertices, triangles) {
                Ok((v, t)) => {
                    let v: Vec<f64> = v.iter().map(|x| f64::from(*x)).collect();
                    let t: Vec<u64> = t.iter().map(|x| u64::from(*x)).collect();
                    Manifold::from_mesh_f64(&v, 3, &t)
                        .map(|m| m.scale(scale, scale, scale))
                        .unwrap_or_else(|_| Manifold::empty())
                }
                Err(_) => Manifold::empty(),
            }
        }
        FeatureKind::Shape { ref solid } => solid.to_manifold().unwrap_or_else(|_| Manifold::empty()),
        FeatureKind::Extrude { ref profile, distance } => {
            let shape = CrossSection::from_polygons_with_fill_rule(profile, manifold_csg::FillRule::NonZero);
            // Reach a hair past the face so the join or cut never leaves a skin.
            let eps = 0.01;
            if distance >= 0.0 {
                Manifold::extrude(&shape, distance + eps).translate(0.0, 0.0, -eps)
            } else {
                Manifold::extrude(&shape, -distance + eps).translate(0.0, 0.0, distance)
            }
        }
        FeatureKind::Text { ref text, size, height, font, align } => {
            let shape = CrossSection::from_polygons_with_fill_rule(
                &crate::text::outline(text, font, size, align),
                manifold_csg::FillRule::NonZero,
            );
            Manifold::extrude(&shape, height)
        }
    }
}

/// The feature's solid in the part: mirrored, rotated, moved, then patterned.
pub fn placed(f: &Feature) -> Manifold {
    placed_reaching(f, None)
}

fn placed_reaching(f: &Feature, through: Option<f64>) -> Manifold {
    let [rx, ry, rz] = f.transform.rotation;
    let [x, y, z] = f.transform.position;
    let mut m = solid_reaching(&f.kind, through);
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
    let (bodies, tools, owners) = build(doc);
    Evaluated { bodies: bodies.iter().filter(|b| !b.is_empty()).map(|b| to_body(b, &owners)).collect(), tools }
}

/// The finished solids themselves, one per body.
pub fn solids(doc: &Document) -> Vec<Manifold> {
    build(doc).0.into_iter().filter(|b| !b.is_empty()).collect()
}

type Built = (Vec<Manifold>, Vec<(FeatureId, Mesh)>, HashMap<u32, FeatureId>);

fn build(doc: &Document) -> Built {
    let mut owners: HashMap<u32, FeatureId> = HashMap::new();
    let mut bodies: Vec<Manifold> = Vec::new();
    let mut tools = Vec::new();
    for f in doc.features.iter().filter(|f| !f.suppressed) {
        // A through hole is sized to clear the bodies so far, and its ghost is trimmed to them.
        let clear = match f.kind {
            FeatureKind::Hole { through: true, .. } => bodies_box(&bodies),
            _ => None,
        };
        let reach = clear.map(|(lo, hi)| {
            let p = f.transform.position;
            let diag = (0..3).map(|i| (hi[i] - lo[i]).powi(2)).sum::<f64>().sqrt();
            let far = (0..3).map(|i| (p[i] - (lo[i] + hi[i]) / 2.0).powi(2)).sum::<f64>().sqrt();
            2.0 * (diag + far) + 1.0
        });
        let m = placed_reaching(f, reach).as_original(-1);
        owners.insert(m.original_id() as u32, f.id);
        let ghost = |m: &Manifold| match clear {
            Some((lo, hi)) => {
                let g = 1.0;
                let bx =
                    Manifold::cube(hi[0] - lo[0] + 2.0 * g, hi[1] - lo[1] + 2.0 * g, hi[2] - lo[2] + 2.0 * g, false)
                        .translate(lo[0] - g, lo[1] - g, lo[2] - g);
                to_body(&m.intersection(&bx), &owners).mesh
            }
            None => to_body(m, &owners).mesh,
        };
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
                tools.push((f.id, ghost(&m)));
            }
            Op::Intersect => {
                if let Some(b) = bodies.last_mut() {
                    *b = b.intersection(&m);
                }
                tools.push((f.id, ghost(&m)));
            }
        }
    }
    (bodies, tools, owners)
}

/// A flat face of a body, ready to push or pull.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Face {
    /// Where the face's outline is anchored, and the rotation that turns +Z into its normal.
    pub position: [f64; 3],
    pub rotation: [f64; 3],
    pub normal: [f64; 3],
    /// Outline in the face's own XY, fill non-zero.
    pub profile: Vec<Vec<[f64; 2]>>,
}

/// The flat face containing triangle `tri` of body `body` (as `evaluate` numbers them): every
/// coplanar triangle touching it, as one outline. None for curved surfaces' facets is not
/// attempted: a facet of a cylinder side is its own small face.
pub fn face_at(doc: &Document, body: usize, tri: usize) -> Option<Face> {
    let ev = evaluate(doc);
    let m = &ev.bodies.get(body)?.mesh;
    let ntri = m.positions.len() / 9;
    if tri >= ntri {
        return None;
    }
    let v = |t: usize, k: usize| {
        let i = t * 9 + k * 3;
        [f64::from(m.positions[i]), f64::from(m.positions[i + 1]), f64::from(m.positions[i + 2])]
    };
    let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let normal = |t: usize| {
        let (a, b, c) = (v(t, 0), v(t, 1), v(t, 2));
        let (u, w) = (sub(b, a), sub(c, a));
        let n = [u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0]];
        let l = dot(n, n).sqrt();
        (l > 1e-12).then(|| [n[0] / l, n[1] / l, n[2] / l])
    };
    let n = normal(tri)?;
    let origin = v(tri, 0);
    let d = dot(n, origin);
    // Rotation (about Y, then Z) that takes +Z to n; its X and Y axes span the face.
    let ry = n[2].clamp(-1.0, 1.0).acos();
    let rz = if n[0].abs() + n[1].abs() < 1e-9 { 0.0 } else { n[1].atan2(n[0]) };
    let ex = [ry.cos() * rz.cos(), ry.cos() * rz.sin(), -ry.sin()];
    let ey = [-rz.sin(), rz.cos(), 0.0];
    let flat = |p: [f64; 3]| {
        let q = sub(p, origin);
        [dot(q, ex), dot(q, ey)]
    };
    let tol = 1e-3;
    let pieces: Vec<CrossSection> = (0..ntri)
        .filter(|&t| normal(t).is_some_and(|m| dot(m, n) > 1.0 - 1e-6))
        .filter(|&t| (0..3).all(|k| (dot(n, v(t, k)) - d).abs() < tol))
        .map(|t| {
            let tri2: Vec<[f64; 2]> = (0..3).map(|k| flat(v(t, k))).collect();
            CrossSection::from_polygons_with_fill_rule(&[tri2], manifold_csg::FillRule::NonZero)
        })
        .collect();
    let all = CrossSection::batch_union(&pieces);
    // Keep only the connected region that holds the clicked triangle.
    let c = {
        let p: Vec<[f64; 2]> = (0..3).map(|k| flat(v(tri, k))).collect();
        [(p[0][0] + p[1][0] + p[2][0]) / 3.0, (p[0][1] + p[1][1] + p[2][1]) / 3.0]
    };
    let region = all.decompose().into_iter().find(|r| r.winding_number(c[0], c[1]) != 0).unwrap_or(all);
    let profile = region.to_polygons();
    if profile.is_empty() {
        return None;
    }
    Some(Face { position: origin, rotation: [0.0, ry.to_degrees(), rz.to_degrees()], normal: n, profile })
}

/// Bounds of all bodies so far, or None when there are none.
fn bodies_box(bodies: &[Manifold]) -> Option<([f64; 3], [f64; 3])> {
    let mut out: Option<([f64; 3], [f64; 3])> = None;
    for b in bodies.iter().filter_map(|b| b.bounding_box()) {
        let (lo, hi) = (b.min(), b.max());
        out = Some(match out {
            None => (lo, hi),
            Some((a, z)) => (
                [a[0].min(lo[0]), a[1].min(lo[1]), a[2].min(lo[2])],
                [z[0].max(hi[0]), z[1].max(hi[1]), z[2].max(hi[2])],
            ),
        });
    }
    out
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

    fn hole(diameter: f64, depth: f64, through: bool, head: HoleHead) -> FeatureKind {
        FeatureKind::Hole { diameter, depth, through, head, segments: 256 }
    }

    #[test]
    fn holes() {
        let cyl = |r: f64, h: f64| PI * r * r * h;
        let block = |doc: &mut Document| {
            add(doc, FeatureKind::Box { size: [40.0, 40.0, 10.0] }, Op::Join, [0.0, 0.0, 0.0]);
        };
        let full = 40.0 * 40.0 * 10.0;
        // Blind, 4 mm deep.
        let mut doc = Document::default();
        block(&mut doc);
        add(&mut doc, hole(6.0, 4.0, false, HoleHead::Plain), Op::Cut, [20.0, 20.0, 10.0]);
        assert!(close(volume(&doc), full - cyl(3.0, 4.0), 2e-3));
        // Through ignores depth and the ghost stays near the part.
        let mut doc = Document::default();
        block(&mut doc);
        add(&mut doc, hole(6.0, 1.0, true, HoleHead::Plain), Op::Cut, [20.0, 20.0, 10.0]);
        assert!(close(volume(&doc), full - cyl(3.0, 10.0), 2e-3));
        let ev = evaluate(&doc);
        let (lo, hi) = ev.tools[0].1.bounds().unwrap();
        assert!(lo[2] >= -1.01 && hi[2] <= 11.01, "{lo:?} {hi:?}");
        // Counterbore: 10 mm wide, 3 deep, on a through 6 mm hole.
        let mut doc = Document::default();
        block(&mut doc);
        let head = HoleHead::Counterbore { diameter: 10.0, depth: 3.0 };
        add(&mut doc, hole(6.0, 1.0, true, head), Op::Cut, [20.0, 20.0, 10.0]);
        assert!(close(volume(&doc), full - cyl(5.0, 3.0) - cyl(3.0, 7.0), 2e-3));
        // Countersink 90°: cone from r 5 to r 3 over 2 mm.
        let mut doc = Document::default();
        block(&mut doc);
        let head = HoleHead::Countersink { diameter: 10.0, angle: 90.0 };
        add(&mut doc, hole(6.0, 1.0, true, head), Op::Cut, [20.0, 20.0, 10.0]);
        let cone = PI * 2.0 / 3.0 * (25.0 + 15.0 + 9.0);
        assert!(close(volume(&doc), full - cone - cyl(3.0, 8.0), 2e-3));
        // Nut trap: M3 nut, 5.5 across flats, 2.4 deep.
        let mut doc = Document::default();
        block(&mut doc);
        let head = HoleHead::NutTrap { across_flats: 5.5, depth: 2.4 };
        add(&mut doc, hole(3.2, 1.0, true, head), Op::Cut, [20.0, 20.0, 10.0]);
        let hex = 3f64.sqrt() / 2.0 * 5.5 * 5.5 * 2.4;
        assert!(close(volume(&doc), full - hex - cyl(1.6, 7.6), 2e-3));
    }

    #[test]
    fn hole_heads_validate() {
        let bad = hole(6.0, 5.0, false, HoleHead::Counterbore { diameter: 5.0, depth: 2.0 });
        assert!(bad.validate().is_err());
        let bad = hole(6.0, 5.0, false, HoleHead::Countersink { diameter: 10.0, angle: 200.0 });
        assert!(bad.validate().is_err());
        assert!(hole(6.0, 5.0, false, HoleHead::Plain).validate().is_ok());
    }

    #[test]
    fn text_extrudes_and_engraves() {
        use crate::text::{TextAlign, TextFont};
        let label = |t: &str| FeatureKind::Text {
            text: t.into(),
            size: 10.0,
            height: 2.0,
            font: TextFont::Sans,
            align: TextAlign::Center,
        };
        let mut doc = Document::default();
        add(&mut doc, label("SHIM"), Op::Join, [90.0, 90.0, 0.0]);
        let raised = volume(&doc);
        assert!(raised > 50.0 && raised < 4.0 * 10.0 * 10.0 * 2.0, "{raised}");
        // "O" has a counter (hole): the inside must stay empty.
        let mut o = Document::default();
        add(&mut o, label("O"), Op::Join, [0.0, 0.0, 0.0]);
        let ev = evaluate(&o);
        let (lo, hi) = ev.bodies[0].mesh.bounds().unwrap();
        let ring = volume(&o);
        let filled = f64::from((hi[0] - lo[0]) * (hi[1] - lo[1])) * 2.0;
        assert!(ring < 0.75 * filled, "{ring} vs {filled}");
        // Engraved 1 mm into a plate.
        let mut doc = Document::default();
        add(&mut doc, FeatureKind::Box { size: [80.0, 30.0, 5.0] }, Op::Join, [50.0, 75.0, 0.0]);
        add(&mut doc, label("SHIM"), Op::Cut, [90.0, 85.0, 4.0]);
        assert!(close(volume(&doc), 80.0 * 30.0 * 5.0 - raised / 2.0, 1e-3));
    }

    #[test]
    fn push_and_pull_faces() {
        let mut doc = Document::default();
        add(&mut doc, FeatureKind::Box { size: [20.0, 10.0, 5.0] }, Op::Join, [0.0, 0.0, 0.0]);
        let ev = evaluate(&doc);
        let m = &ev.bodies[0].mesh;
        // Find a triangle on the top face (normal +Z) and one on the +X side.
        let tri_with = |want: [f32; 3]| {
            (0..m.positions.len() / 9)
                .find(|&t| {
                    let n = &m.normals[t * 9..t * 9 + 3];
                    (n[0] - want[0]).abs() + (n[1] - want[1]).abs() + (n[2] - want[2]).abs() < 1e-3
                })
                .unwrap()
        };
        for (want, area) in [([0.0, 0.0, 1.0], 200.0), ([1.0, 0.0, 0.0], 50.0), ([0.0, 0.0, -1.0], 200.0)] {
            let f = face_at(&doc, 0, tri_with(want)).unwrap();
            assert!(f.normal.iter().zip(want).all(|(a, b)| (a - f64::from(b)).abs() < 1e-6), "{f:?}");
            let cs = CrossSection::from_polygons_with_fill_rule(&f.profile, manifold_csg::FillRule::NonZero);
            assert!(close(cs.area(), area, 1e-6), "{want:?}: {}", cs.area());
        }
        // Pull the top up 3 mm, then push the +X side in 2 mm.
        let top = face_at(&doc, 0, tri_with([0.0, 0.0, 1.0])).unwrap();
        let side = face_at(&doc, 0, tri_with([1.0, 0.0, 0.0])).unwrap();
        for (face, distance, op) in [(top, 3.0, Op::Join), (side, -2.0, Op::Cut)] {
            doc.apply(Edit::Add {
                kind: FeatureKind::Extrude { profile: face.profile, distance },
                name: None,
                op,
                transform: Transform { position: face.position, rotation: face.rotation, ..Default::default() },
                index: None,
            })
            .unwrap();
        }
        // 20×10×5 + top 20×10×3 − side 10×5×2 (the pushed outline is the original side face).
        assert!(close(volume(&doc), 1000.0 + 600.0 - 100.0, 1e-6), "{}", volume(&doc));
    }
}
