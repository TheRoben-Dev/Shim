//! Direct edits on a feature: what the viewport's face, edge and corner tools do.
//!
//! The document stays a list of features. An edit that a feature's own numbers
//! can express changes those numbers: dragging a box's side changes its width,
//! dragging a cylinder's wall its diameter. Any other edit turns the feature
//! into a [`FeatureKind::Shape`], which stores its corners and faces. Either
//! way the feature keeps its place, name, transform, pattern and op, so nothing
//! ever has to find "the same face" again after an earlier feature changed.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::document::{Feature, FeatureId, FeatureKind, Transform};
use crate::eval;
use crate::mesh::rotation;
use crate::poly::{add, cross, dot, len, mul, sub, unit, Poly, V3};
use crate::{Error, Result};

/// One direct edit. Lengths are mm in the part's space; faces, corners and edges are named as in
/// [`topology`] of the feature before the edit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ShapeOp {
    /// Turns the feature into an editable shape without changing it.
    MakeEditable,
    /// Moves, turns or scales corners: a 3 × 4 matrix, row by row.
    Transform { verts: Vec<u32>, matrix: [f64; 12] },
    /// Moves faces along their normals; the faces around them stretch.
    Offset { faces: Vec<usize>, distance: f64 },
    /// Pulls faces out with new walls (or pushes them in).
    Extrude { faces: Vec<usize>, distance: f64 },
    /// A smaller copy of each face inside it.
    Inset { faces: Vec<usize>, distance: f64 },
    /// Flat (1 segment) or rounded edges.
    Bevel { edges: Vec<[u32; 2]>, width: f64, segments: u32 },
    /// A ring of new edges, square to `edge` at `at` (0–1) along it.
    LoopCut { edge: [u32; 2], at: f64 },
    /// Removes edges and joins the faces beside them.
    Dissolve { edges: Vec<[u32; 2]> },
    /// Scales the whole feature along its own axes about a point.
    Scale { scale: V3, pivot: V3 },
}

/// Turn below which neighbouring facets count as one round surface.
const ROUND_DEG: f64 = 23.0;
/// Faces that turn less than this are one plane cut in two, and stay separate faces.
const FLAT_DEG: f64 = 0.01;
/// Facets a round surface or edges a round outline needs, so a few shallow planes stay separate.
const ROUND_FACES: usize = 4;
const ROUND_EDGES: usize = 6;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TopoEdge {
    pub a: u32,
    pub b: u32,
    /// Edges of one round outline (a cylinder's rim) share a chain.
    pub chain: u32,
    pub faces: [usize; 2],
    /// Between two facets of one round surface: not a real edge.
    pub soft: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TopoFace {
    pub triangles: Vec<[u32; 3]>,
    pub verts: Vec<u32>,
    pub normal: V3,
    pub center: V3,
    /// Facets of one round surface (a cylinder's wall) share a patch.
    pub patch: u32,
}

/// A feature's own corners, edges and faces, where they are in the part (first copy of a pattern).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Topology {
    pub id: FeatureId,
    pub verts: Vec<V3>,
    /// Corners that are only facets of something round.
    pub soft: Vec<bool>,
    pub edges: Vec<TopoEdge>,
    pub faces: Vec<TopoFace>,
    /// Its faces can't be dragged until it is made editable (templates, text, imported meshes).
    pub locked: bool,
}

/// Mirror, then rotate, then move: the feature's own space to the part's.
struct Frame {
    m: [V3; 3],
    p: V3,
    flipped: bool,
}

impl Frame {
    fn new(t: &Transform) -> Self {
        let mut m = rotation(t.rotation);
        for (axis, on) in t.mirror.iter().enumerate() {
            if *on {
                for row in &mut m {
                    row[axis] = -row[axis];
                }
            }
        }
        Self { m, p: t.position, flipped: t.mirror.iter().filter(|m| **m).count() % 2 == 1 }
    }
    fn dir_out(&self, v: V3) -> V3 {
        [dot(self.m[0], v), dot(self.m[1], v), dot(self.m[2], v)]
    }
    fn out(&self, v: V3) -> V3 {
        add(self.dir_out(v), self.p)
    }
    fn local(&self, v: V3) -> V3 {
        let v = sub(v, self.p);
        [0, 1, 2].map(|c| self.m[0][c] * v[0] + self.m[1][c] * v[1] + self.m[2][c] * v[2])
    }
}

/// Holes drill down from a surface and follow their own fields, so they have no faces to edit.
fn is_hole(k: &FeatureKind) -> bool {
    matches!(k, FeatureKind::Hole { .. })
}

/// Kinds whose settings would be lost by a direct edit: they ask first.
pub fn locked(k: &FeatureKind) -> bool {
    matches!(k, FeatureKind::Template { .. } | FeatureKind::Text { .. } | FeatureKind::Mesh { .. })
}

fn poly_of(k: &FeatureKind) -> Result<Poly> {
    match k {
        FeatureKind::Shape { solid } => Ok(solid.clone()),
        k if is_hole(k) => Err(Error::Invalid("a hole follows its own size fields".into())),
        k => Poly::from_manifold(&eval::solid(k)),
    }
}

/// Joins items that belong together.
struct Groups(Vec<u32>);
impl Groups {
    fn new(n: usize) -> Self {
        Self((0..n as u32).collect())
    }
    fn root(&mut self, mut i: u32) -> u32 {
        while self.0[i as usize] != i {
            self.0[i as usize] = self.0[self.0[i as usize] as usize];
            i = self.0[i as usize];
        }
        i
    }
    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a as u32), self.root(b as u32));
        self.0[a.max(b) as usize] = a.min(b);
    }
    /// The group of each item; groups with fewer than `min` items fall apart again.
    fn finish(mut self, min: usize) -> Vec<u32> {
        let roots: Vec<u32> = (0..self.0.len() as u32).map(|i| self.root(i)).collect();
        let mut size: HashMap<u32, usize> = HashMap::new();
        for r in &roots {
            *size.entry(*r).or_default() += 1;
        }
        roots.iter().enumerate().map(|(i, r)| if size[r] >= min { *r } else { i as u32 }).collect()
    }
}

/// Round surfaces: facets that turn a little at a time and are about the same size.
fn patches(p: &Poly) -> Vec<u32> {
    let normals: Vec<V3> = (0..p.faces.len()).map(|f| p.normal(f)).collect();
    let areas: Vec<f64> = (0..p.faces.len()).map(|f| p.area(f)).collect();
    let mut g = Groups::new(p.faces.len());
    for (_, [a, b]) in p.edges() {
        let turn = dot(normals[a], normals[b]).clamp(-1.0, 1.0).acos().to_degrees();
        let ratio = areas[a].max(areas[b]) / areas[a].min(areas[b]).max(1e-12);
        if (FLAT_DEG..=ROUND_DEG).contains(&turn) && ratio <= 3.0 {
            g.join(a, b);
        }
    }
    g.finish(ROUND_FACES)
}

/// The feature's corners, edges and faces for the viewport, or None when it has none to show.
pub fn topology(f: &Feature) -> Option<Topology> {
    let p = poly_of(&f.kind).ok()?;
    let frame = Frame::new(&f.transform);
    let patch = patches(&p);
    let edges = p.edges();
    let index: HashMap<(u32, u32), usize> = edges.iter().enumerate().map(|(i, (e, _))| ((e[0], e[1]), i)).collect();
    let find = |a: u32, b: u32| index[&(a.min(b), a.max(b))];
    let mut chains = Groups::new(edges.len());
    for loops in &p.faces {
        for lp in loops {
            let k = lp.len();
            for i in 0..k {
                let (a, v, b) = (lp[(i + k - 1) % k], lp[i], lp[(i + 1) % k]);
                let (u, w) =
                    (sub(p.verts[v as usize], p.verts[a as usize]), sub(p.verts[b as usize], p.verts[v as usize]));
                let turn = dot(unit(u), unit(w)).clamp(-1.0, 1.0).acos().to_degrees();
                let ratio = len(u).max(len(w)) / len(u).min(len(w)).max(1e-12);
                if (FLAT_DEG..=ROUND_DEG).contains(&turn) && ratio <= 3.0 {
                    chains.join(find(a, v), find(v, b));
                }
            }
        }
    }
    let chain = chains.finish(ROUND_EDGES);
    let edges: Vec<TopoEdge> = edges
        .iter()
        .zip(&chain)
        .map(|((e, faces), c)| TopoEdge {
            a: e[0],
            b: e[1],
            chain: *c,
            faces: *faces,
            soft: patch[faces[0]] == patch[faces[1]] && faces[0] != faces[1],
        })
        .collect();
    let mut soft = vec![false; p.verts.len()];
    let mut on_chain: HashSet<(u32, u32)> = HashSet::new();
    for e in &edges {
        for v in [e.a, e.b] {
            if e.soft || !on_chain.insert((v, e.chain)) {
                soft[v as usize] = true;
            }
        }
    }
    let verts: Vec<V3> = p.verts.iter().map(|v| frame.out(*v)).collect();
    let faces = (0..p.faces.len())
        .map(|i| {
            let mut vs: Vec<u32> = p.faces[i].concat();
            vs.sort_unstable();
            vs.dedup();
            let sum = vs.iter().fold([0.0; 3], |a, v| add(a, verts[*v as usize]));
            let mut triangles = p.face_triangles(i).unwrap_or_default();
            if frame.flipped {
                triangles.iter_mut().for_each(|t| t.swap(1, 2));
            }
            TopoFace {
                triangles,
                center: mul(sum, 1.0 / vs.len() as f64),
                verts: vs,
                normal: frame.dir_out(p.normal(i)),
                patch: patch[i],
            }
        })
        .collect();
    Some(Topology { id: f.id, verts, soft, edges, faces, locked: locked(&f.kind) })
}

/// Where the line through `at` along `out` leaves the feature: distances from `at`, outermost
/// first, with the surface's direction there.
fn exits(f: &Feature, at: V3, out: V3) -> Vec<(f64, V3)> {
    let Ok(p) = poly_of(&f.kind) else { return Vec::new() };
    let frame = Frame::new(&f.transform);
    let verts: Vec<V3> = p.verts.iter().map(|v| sub(frame.out(*v), at)).collect();
    let mut found: Vec<(f64, V3)> = Vec::new();
    for face in 0..p.faces.len() {
        let n = frame.dir_out(p.normal(face));
        let facing = dot(n, out);
        if facing < 1e-6 {
            continue;
        }
        for t in p.face_triangles(face).unwrap_or_default() {
            let [a, b, c] = t.map(|i| verts[i as usize]);
            let hit = mul(out, dot(n, a) / facing);
            let inside = |u: V3, v: V3| dot(cross(sub(v, u), sub(hit, u)), n);
            let sides = [inside(a, b), inside(b, c), inside(c, a)];
            if sides.iter().all(|s| *s >= -1e-9) || sides.iter().all(|s| *s <= 1e-9) {
                found.push((dot(hit, out), n));
                break;
            }
        }
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    found.dedup_by(|a, b| (a.0 - b.0).abs() < 1e-6);
    found
}

/// The rotation `deg` followed by the shortest turn from `from` to `to` (unit, not opposite).
fn turned(deg: V3, from: V3, to: V3) -> V3 {
    let (axis, c) = (cross(from, to), dot(from, to));
    let turn = |v: V3| add(add(mul(v, c), cross(axis, v)), mul(axis, dot(axis, v) / (1.0 + c)));
    let m = rotation(deg);
    let col = [0, 1, 2].map(|i| turn([m[0][i], m[1][i], m[2][i]]));
    let ry = (-col[0][2]).clamp(-1.0, 1.0).asin();
    // Straight up or down, X and Z turn about the same line: give it all to Z.
    let (rx, rz) = if ry.cos() < 1e-6 {
        (0.0, (-col[1][0]).atan2(col[1][1]))
    } else {
        (col[1][2].atan2(col[2][2]), col[0][1].atan2(col[0][0]))
    };
    [rx, ry, rz].map(f64::to_degrees)
}

/// Holes and lettering sit on a surface. When an edit turns `before` into `after`, `item` follows
/// the surface it was on. None if it wasn't on this feature.
pub(crate) fn follow(item: &Feature, before: &Feature, after: &Feature) -> Option<Transform> {
    // How far below the surface the item's origin may be: engraved letters start inside.
    let depth = match item.kind {
        FeatureKind::Hole { .. } => 0.0,
        FeatureKind::Text { height, .. } => height,
        _ => return None,
    };
    let (at, up) = (item.transform.position, Frame::new(&item.transform).dir_out([0.0, 0.0, 1.0]));
    let was = exits(before, at, up);
    let rank = was.iter().position(|(t, _)| (-0.01..=depth + 0.01).contains(t))?;
    let mut t = item.transform;
    if let Some((now, normal)) = exits(after, at, up).get(rank) {
        let (sunk, was_normal) = was[rank];
        // What stood square on the surface still does.
        let mut out = up;
        if dot(up, was_normal) > 1.0 - 1e-6 && dot(*normal, was_normal) < 1.0 - 1e-9 {
            t.rotation = turned(t.rotation, was_normal, *normal);
            out = Frame::new(&t).dir_out([0.0, 0.0, 1.0]);
        }
        let to = sub(mul(up, *now), mul(out, sunk));
        if len(to) > 1e-6 {
            t.position = add(at, to);
        }
    }
    Some(t)
}

/// The feature's kind and transform after the edit.
pub fn reshape(f: &Feature, op: &ShapeOp) -> Result<(FeatureKind, Transform)> {
    if let ShapeOp::Scale { scale, pivot } = op {
        return scale_whole(f, *scale, *pivot);
    }
    if *op != ShapeOp::MakeEditable && locked(&f.kind) {
        return Err(Error::Invalid("make this editable first; its settings go away when you do".into()));
    }
    let p = poly_of(&f.kind)?;
    let frame = Frame::new(&f.transform);
    if let Some(done) = as_numbers(f, &p, &frame, op) {
        return Ok(done);
    }
    let made = match op {
        ShapeOp::MakeEditable => p,
        ShapeOp::Transform { verts, matrix: m } => {
            if !m.iter().all(|v| v.is_finite()) {
                return Err(Error::Invalid("that move isn't a number".into()));
            }
            p.map_verts(verts, |v| {
                let w = frame.out(v);
                let r = |i: usize| m[i] * w[0] + m[i + 1] * w[1] + m[i + 2] * w[2] + m[i + 3];
                frame.local([r(0), r(4), r(8)])
            })?
        }
        ShapeOp::Offset { faces, distance } => p.offset(faces, *distance)?,
        ShapeOp::Extrude { faces, distance } => p.extrude(faces, *distance)?,
        ShapeOp::Inset { faces, distance } => p.inset(faces, *distance)?,
        ShapeOp::Bevel { edges, width, segments } => p.bevel(edges, *width, *segments)?,
        ShapeOp::LoopCut { edge, at } => p.loop_cut(*edge, *at)?,
        ShapeOp::Dissolve { edges } => p.dissolve(edges)?,
        ShapeOp::Scale { .. } => unreachable!("handled above"),
    };
    // A box that is still a box keeps its width, depth and height.
    if matches!(f.kind, FeatureKind::Box { .. }) && *op != ShapeOp::MakeEditable {
        if let Some((lo, size)) = as_box(&made) {
            return Ok((FeatureKind::Box { size }, Transform { position: tidy(frame.out(lo)), ..f.transform }));
        }
    }
    Ok((FeatureKind::Shape { solid: made }, f.transform))
}

/// Drops the noise a rotation leaves in a position.
fn tidy(p: V3) -> V3 {
    p.map(|v| (v * 1e6).round() / 1e6)
}

fn as_box(p: &Poly) -> Option<(V3, V3)> {
    if p.verts.len() != 8 || p.faces.len() != 6 {
        return None;
    }
    let mut lo = p.verts[0];
    let mut hi = lo;
    for v in &p.verts {
        for i in 0..3 {
            lo[i] = lo[i].min(v[i]);
            hi[i] = hi[i].max(v[i]);
        }
    }
    let at_corner = |v: &V3| (0..3).all(|i| (v[i] - lo[i]).abs() < 1e-5 || (v[i] - hi[i]).abs() < 1e-5);
    let flat = (0..6).all(|f| p.normal(f).iter().any(|c| c.abs() > 1.0 - 1e-9));
    (flat && p.verts.iter().all(at_corner)).then(|| (lo, tidy(sub(hi, lo))))
}

/// Edits that only change a round shape's or an extrusion's own numbers.
fn as_numbers(f: &Feature, p: &Poly, frame: &Frame, op: &ShapeOp) -> Option<(FeatureKind, Transform)> {
    // Sliding a whole end face straight along the axis is the same as offsetting it.
    let (faces, d) = match op {
        ShapeOp::Offset { faces, distance } => (faces.clone(), *distance),
        ShapeOp::Transform { verts, matrix: m } => {
            let identity = [(0, 1.0), (1, 0.0), (2, 0.0), (4, 0.0), (5, 1.0), (6, 0.0), (8, 0.0), (9, 0.0), (10, 1.0)];
            if identity.iter().any(|(i, v)| (m[*i] - v).abs() > 1e-9) {
                return None;
            }
            let picked: HashSet<u32> = verts.iter().copied().collect();
            let whole = (0..p.faces.len()).find(|&i| {
                let vs: HashSet<u32> = p.faces[i].iter().flatten().copied().collect();
                vs == picked
            })?;
            let n = frame.dir_out(p.normal(whole));
            let by = [m[3], m[7], m[11]];
            if len(cross(by, n)) > 1e-6 {
                return None;
            }
            (vec![whole], dot(by, n))
        }
        _ => return None,
    };
    let picked: HashSet<usize> = faces.iter().copied().collect();
    if picked.is_empty() || picked.iter().any(|&i| i >= p.faces.len()) {
        return None;
    }
    let top = p.verts.iter().map(|v| v[2]).fold(f64::MIN, f64::max);
    let bottom = p.verts.iter().map(|v| v[2]).fold(f64::MAX, f64::min);
    let level = |i: usize, z: f64| p.faces[i].iter().flatten().all(|&v| (p.verts[v as usize][2] - z).abs() < 1e-6);
    let reach = |i: usize| {
        let vs = p.faces[i].concat();
        vs.iter().map(|&v| p.verts[v as usize][0].hypot(p.verts[v as usize][1])).sum::<f64>() / vs.len() as f64
    };
    #[derive(PartialEq, Clone, Copy)]
    enum Part {
        Top,
        Bottom,
        Side,
        Inside,
    }
    let part = |i: usize| match f.kind {
        FeatureKind::Sphere { .. } => Part::Side,
        _ if level(i, top) => Part::Top,
        _ if level(i, bottom) => Part::Bottom,
        FeatureKind::Tube { outer_radius, inner_radius, .. } if reach(i) < (outer_radius + inner_radius) / 2.0 => {
            Part::Inside
        }
        _ => Part::Side,
    };
    let which = part(*picked.iter().next()?);
    // All of that part, and nothing else.
    if (0..p.faces.len()).any(|i| (part(i) == which) != picked.contains(&i)) {
        return None;
    }
    let mut t = f.transform;
    let mut lower = |by: f64| t.position = tidy(frame.out([0.0, 0.0, -by]));
    let kind = match (&f.kind, which) {
        (&FeatureKind::Cylinder { radius, height, segments }, w) => {
            if w == Part::Bottom {
                lower(d);
            }
            match w {
                Part::Side => FeatureKind::Cylinder { radius: radius + d, height, segments },
                _ => FeatureKind::Cylinder { radius, height: height + d, segments },
            }
        }
        (&FeatureKind::Tube { outer_radius, inner_radius, height, segments }, w) => {
            if w == Part::Bottom {
                lower(d);
            }
            let (o, i, h) = match w {
                Part::Side => (outer_radius + d, inner_radius, height),
                Part::Inside => (outer_radius, inner_radius - d, height),
                _ => (outer_radius, inner_radius, height + d),
            };
            FeatureKind::Tube { outer_radius: o, inner_radius: i, height: h, segments }
        }
        (&FeatureKind::Cone { radius_bottom, radius_top, height, segments }, w) => {
            if w == Part::Bottom {
                lower(d);
            }
            match w {
                Part::Side => FeatureKind::Cone {
                    radius_bottom: radius_bottom + d,
                    radius_top: if radius_top > 0.0 { radius_top + d } else { 0.0 },
                    height,
                    segments,
                },
                _ => FeatureKind::Cone { radius_bottom, radius_top, height: height + d, segments },
            }
        }
        (&FeatureKind::Sphere { radius, segments }, _) => FeatureKind::Sphere { radius: radius + d, segments },
        (FeatureKind::Extrude { profile, distance }, Part::Top) if *distance > 0.0 => {
            FeatureKind::Extrude { profile: profile.clone(), distance: distance + d }
        }
        (FeatureKind::Extrude { profile, distance }, Part::Bottom) if *distance < 0.0 => {
            FeatureKind::Extrude { profile: profile.clone(), distance: distance - d }
        }
        _ => return None,
    };
    let round = |v: f64| (v * 1e6).round() / 1e6;
    let kind = match kind {
        FeatureKind::Cylinder { radius, height, segments } => {
            FeatureKind::Cylinder { radius: round(radius), height: round(height), segments }
        }
        FeatureKind::Tube { outer_radius, inner_radius, height, segments } => FeatureKind::Tube {
            outer_radius: round(outer_radius),
            inner_radius: round(inner_radius),
            height: round(height),
            segments,
        },
        k => k,
    };
    Some((kind, t))
}

fn scale_whole(f: &Feature, s: V3, pivot: V3) -> Result<(FeatureKind, Transform)> {
    if !s.iter().all(|v| v.is_finite() && (0.001..=1000.0).contains(v)) {
        return Err(Error::Invalid("scale must be more than 0".into()));
    }
    let frame = Frame::new(&f.transform);
    let c = frame.local(pivot);
    let at = [c[0] * (1.0 - s[0]), c[1] * (1.0 - s[1]), c[2] * (1.0 - s[2])];
    let t = Transform { position: tidy(frame.out(at)), ..f.transform };
    let flat = (s[0] - s[1]).abs() < 1e-9;
    let even = flat && (s[0] - s[2]).abs() < 1e-9;
    let kind = match &f.kind {
        FeatureKind::Box { size } => FeatureKind::Box { size: tidy([size[0] * s[0], size[1] * s[1], size[2] * s[2]]) },
        FeatureKind::Wedge { size } => {
            FeatureKind::Wedge { size: tidy([size[0] * s[0], size[1] * s[1], size[2] * s[2]]) }
        }
        &FeatureKind::Cylinder { radius, height, segments } if flat => {
            FeatureKind::Cylinder { radius: radius * s[0], height: height * s[2], segments }
        }
        &FeatureKind::Cone { radius_bottom, radius_top, height, segments } if flat => FeatureKind::Cone {
            radius_bottom: radius_bottom * s[0],
            radius_top: radius_top * s[0],
            height: height * s[2],
            segments,
        },
        &FeatureKind::Tube { outer_radius, inner_radius, height, segments } if flat => FeatureKind::Tube {
            outer_radius: outer_radius * s[0],
            inner_radius: inner_radius * s[0],
            height: height * s[2],
            segments,
        },
        &FeatureKind::Sphere { radius, segments } if even => FeatureKind::Sphere { radius: radius * s[0], segments },
        FeatureKind::Extrude { profile, distance } => FeatureKind::Extrude {
            profile: profile.iter().map(|l| l.iter().map(|p| [p[0] * s[0], p[1] * s[1]]).collect()).collect(),
            distance: distance * s[2],
        },
        FeatureKind::Text { text, size, height, font, align } if flat => FeatureKind::Text {
            text: text.clone(),
            size: size * s[0],
            height: height * s[2],
            font: *font,
            align: *align,
        },
        FeatureKind::Mesh { source, vertices, triangles, scale } if even => FeatureKind::Mesh {
            source: source.clone(),
            vertices: vertices.clone(),
            triangles: triangles.clone(),
            scale: scale * s[0],
        },
        FeatureKind::Template { .. } | FeatureKind::Hole { .. } => {
            return Err(Error::Invalid("this is sized by its own fields; change them in the inspector".into()))
        }
        FeatureKind::Text { .. } | FeatureKind::Mesh { .. } => {
            return Err(Error::Invalid("this can only be scaled evenly; make it editable to stretch it".into()))
        }
        k => {
            let p = poly_of(k)?;
            let all: Vec<u32> = (0..p.verts.len() as u32).collect();
            FeatureKind::Shape { solid: p.map_verts(&all, |v| [v[0] * s[0], v[1] * s[1], v[2] * s[2]])? }
        }
    };
    Ok((kind, t))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turning_with_a_surface_gives_the_same_rotation_back_as_angles() {
        for deg in [[0.0; 3], [20.0, 0.0, 30.0], [0.0, 90.0, 40.0], [-70.0, 35.0, 200.0]] {
            for to in [[0.0, 0.6, 0.8], [1.0, 0.0, 0.0], [-0.6, 0.0, 0.8]] {
                let (m, up) = (rotation(deg), |r: [V3; 3]| [r[0][2], r[1][2], r[2][2]]);
                let now = up(rotation(turned(deg, up(m), to)));
                assert!(len(sub(now, to)) < 1e-9, "{deg:?} to {to:?}: {now:?}");
            }
        }
    }
    use crate::document::{Document, Edit, Op, Transform};
    use crate::eval::volume;

    fn feature(kind: FeatureKind, transform: Transform) -> Feature {
        Feature { id: 1, name: "F".into(), op: Op::Join, suppressed: false, transform, pattern: None, kind }
    }
    fn at(p: V3) -> Transform {
        Transform { position: p, ..Default::default() }
    }
    fn face(t: &Topology, n: V3) -> usize {
        (0..t.faces.len()).max_by(|&a, &b| dot(t.faces[a].normal, n).total_cmp(&dot(t.faces[b].normal, n))).unwrap()
    }
    fn patch(t: &Topology, n: V3) -> Vec<usize> {
        let p = t.faces[face(t, n)].patch;
        (0..t.faces.len()).filter(|&i| t.faces[i].patch == p).collect()
    }
    fn vol(kind: FeatureKind, transform: Transform) -> f64 {
        let mut d = Document::default();
        d.apply(Edit::Add { kind, name: None, op: Op::Join, transform, index: None }).unwrap();
        volume(&d)
    }
    fn near(a: V3, b: V3) -> bool {
        len(sub(a, b)) < 1e-4
    }

    #[test]
    fn dragging_a_box_side_changes_its_size() {
        let f = feature(FeatureKind::Box { size: [20.0, 10.0, 5.0] }, at([50.0, 60.0, 0.0]));
        let t = topology(&f).unwrap();
        assert_eq!((t.verts.len(), t.edges.len(), t.faces.len()), (8, 12, 6));
        assert!(!t.locked && t.soft.iter().all(|s| !s));
        let op = ShapeOp::Offset { faces: vec![face(&t, [1.0, 0.0, 0.0])], distance: 3.0 };
        let (k, tr) = reshape(&f, &op).unwrap();
        assert_eq!((k, tr.position), (FeatureKind::Box { size: [23.0, 10.0, 5.0] }, [50.0, 60.0, 0.0]));
        // The near side moves the corner the box is placed by.
        let op = ShapeOp::Offset { faces: vec![face(&t, [-1.0, 0.0, 0.0])], distance: 3.0 };
        let (k, tr) = reshape(&f, &op).unwrap();
        assert_eq!((k, tr.position), (FeatureKind::Box { size: [23.0, 10.0, 5.0] }, [47.0, 60.0, 0.0]));
    }

    #[test]
    fn a_turned_and_mirrored_box_follows_the_drag() {
        for mirror in [[false; 3], [true, false, false], [true, true, true]] {
            let tr = Transform { position: [90.0, 90.0, 20.0], rotation: [30.0, 45.0, 70.0], mirror };
            let f = feature(FeatureKind::Box { size: [20.0, 10.0, 5.0] }, tr);
            let t = topology(&f).unwrap();
            for (i, face) in t.faces.iter().enumerate() {
                let (n, c) = (face.normal, face.center);
                let (k, tr2) = reshape(&f, &ShapeOp::Offset { faces: vec![i], distance: 2.0 }).unwrap();
                assert!(matches!(k, FeatureKind::Box { .. }), "{k:?}");
                let after = topology(&feature(k, tr2)).unwrap();
                assert!(after.faces.iter().any(|g| near(g.center, add(c, mul(n, 2.0)))), "face {i} {mirror:?}");
            }
        }
    }

    #[test]
    fn dragging_an_edge_or_corner_makes_a_shape_in_place() {
        let tr = Transform { position: [90.0, 90.0, 0.0], rotation: [0.0, 0.0, 30.0], ..Default::default() };
        let f = feature(FeatureKind::Box { size: [20.0, 10.0, 10.0] }, tr);
        let t = topology(&f).unwrap();
        let top = &t.faces[face(&t, [0.0, 0.0, 1.0])];
        let v = top.verts[0];
        let matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0, 2.0, 0.0, 0.0, 1.0, 5.0];
        let (k, tr2) = reshape(&f, &ShapeOp::Transform { verts: vec![v], matrix }).unwrap();
        assert!(matches!(k, FeatureKind::Shape { .. }));
        let after = topology(&feature(k, tr2)).unwrap();
        assert!(near(after.verts[v as usize], add(t.verts[v as usize], [1.0, 2.0, 5.0])));
        assert_eq!(after.faces.len(), 6);
        // Moving the whole top straight up is still a box.
        let matrix = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 5.0];
        let (k, _) = reshape(&f, &ShapeOp::Transform { verts: top.verts.clone(), matrix }).unwrap();
        assert_eq!(k, FeatureKind::Box { size: [20.0, 10.0, 15.0] });
    }

    #[test]
    fn round_shapes_are_picked_whole_and_keep_their_diameter_field() {
        let f = feature(FeatureKind::Cylinder { radius: 5.0, height: 10.0, segments: 64 }, at([90.0, 90.0, 0.0]));
        let t = topology(&f).unwrap();
        let wall = patch(&t, [1.0, 0.0, 0.0]);
        assert_eq!(wall.len(), 64);
        assert_eq!(patch(&t, [0.0, 0.0, 1.0]).len(), 1);
        assert_eq!(t.edges.iter().filter(|e| !e.soft).count(), 128, "only the rims are edges");
        assert_eq!(t.edges.iter().filter(|e| !e.soft).map(|e| e.chain).collect::<HashSet<_>>().len(), 2);
        assert!(t.soft.iter().all(|s| *s), "a rim has no corners");
        let (k, _) = reshape(&f, &ShapeOp::Offset { faces: wall.clone(), distance: 1.5 }).unwrap();
        assert_eq!(k, FeatureKind::Cylinder { radius: 6.5, height: 10.0, segments: 64 });
        let down = patch(&t, [0.0, 0.0, -1.0]);
        let (k, tr) = reshape(&f, &ShapeOp::Offset { faces: down, distance: 2.0 }).unwrap();
        assert_eq!(k, FeatureKind::Cylinder { radius: 5.0, height: 12.0, segments: 64 });
        assert_eq!(tr.position, [90.0, 90.0, -2.0]);
        // One facet alone is a real change of form.
        let (k, _) = reshape(&f, &ShapeOp::Offset { faces: vec![wall[0]], distance: 1.0 }).unwrap();
        assert!(matches!(k, FeatureKind::Shape { .. }));

        let f = feature(
            FeatureKind::Tube { outer_radius: 10.0, inner_radius: 6.0, height: 20.0, segments: 64 },
            at([0.0; 3]),
        );
        let t = topology(&f).unwrap();
        let inner = (0..t.faces.len())
            .find(|&i| t.faces[i].normal[2].abs() < 0.1 && t.faces[i].center[0].hypot(t.faces[i].center[1]) < 7.0)
            .unwrap();
        let faces = (0..t.faces.len()).filter(|&i| t.faces[i].patch == t.faces[inner].patch).collect();
        let (k, _) = reshape(&f, &ShapeOp::Offset { faces, distance: 1.0 }).unwrap();
        assert_eq!(k, FeatureKind::Tube { outer_radius: 10.0, inner_radius: 5.0, height: 20.0, segments: 64 });

        let f = feature(FeatureKind::Sphere { radius: 10.0, segments: 48 }, at([0.0; 3]));
        let faces = patch(&topology(&f).unwrap(), [0.0, 0.0, 1.0]);
        let (k, _) = reshape(&f, &ShapeOp::Offset { faces, distance: 1.0 }).unwrap();
        assert_eq!(k, FeatureKind::Sphere { radius: 11.0, segments: 48 });
    }

    #[test]
    fn rounding_an_edge_leaves_the_flat_faces_pickable() {
        let f = feature(FeatureKind::Box { size: [20.0; 3] }, at([0.0; 3]));
        let t = topology(&f).unwrap();
        let e = &t.edges[0];
        let op = ShapeOp::Bevel { edges: vec![[e.a, e.b]], width: 3.0, segments: 8 };
        let (k, tr) = reshape(&f, &op).unwrap();
        let t = topology(&feature(k, tr)).unwrap();
        let mut size: HashMap<u32, usize> = HashMap::new();
        for f in &t.faces {
            *size.entry(f.patch).or_default() += 1;
        }
        let mut sizes: Vec<usize> = size.into_values().collect();
        sizes.sort_unstable();
        assert_eq!(sizes, [1, 1, 1, 1, 1, 1, 8]);
    }

    #[test]
    fn pull_features_keep_their_distance() {
        let square = vec![vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]]];
        for (distance, n, want) in [(4.0, [0.0, 0.0, 1.0], 6.0), (-4.0, [0.0, 0.0, -1.0], -6.0)] {
            let f = feature(FeatureKind::Extrude { profile: square.clone(), distance }, at([0.0; 3]));
            let i = face(&topology(&f).unwrap(), n);
            let (k, _) = reshape(&f, &ShapeOp::Offset { faces: vec![i], distance: 2.0 }).unwrap();
            assert_eq!(k, FeatureKind::Extrude { profile: square.clone(), distance: want });
        }
    }

    #[test]
    fn templates_ask_before_losing_their_settings() {
        let kind = FeatureKind::Template {
            part: crate::templates::Template::GridfinityBin {
                units_x: 1,
                units_y: 1,
                height_units: 3,
                wall: 1.2,
                stacking_lip: true,
            },
        };
        let f = feature(kind.clone(), at([0.0; 3]));
        assert!(topology(&f).unwrap().locked);
        assert!(reshape(&f, &ShapeOp::Offset { faces: vec![0], distance: 1.0 }).is_err());
        let (k, tr) = reshape(&f, &ShapeOp::MakeEditable).unwrap();
        let (a, b) = (vol(kind, tr), vol(k, tr));
        assert!((a - b).abs() < 1e-3 * a, "{a} vs {b}");
    }

    #[test]
    fn scaling_the_whole_feature() {
        let f = feature(FeatureKind::Box { size: [10.0; 3] }, at([10.0, 10.0, 0.0]));
        let (k, tr) = reshape(&f, &ShapeOp::Scale { scale: [2.0, 1.0, 1.0], pivot: [15.0, 15.0, 5.0] }).unwrap();
        assert_eq!((k, tr.position), (FeatureKind::Box { size: [20.0, 10.0, 10.0] }, [5.0, 10.0, 0.0]));
        let f = feature(FeatureKind::Cylinder { radius: 5.0, height: 10.0, segments: 64 }, at([0.0; 3]));
        let s = |scale| reshape(&f, &ShapeOp::Scale { scale, pivot: [0.0; 3] });
        assert_eq!(s([2.0, 2.0, 1.0]).unwrap().0, FeatureKind::Cylinder { radius: 10.0, height: 10.0, segments: 64 });
        assert!(matches!(s([2.0, 1.0, 1.0]).unwrap().0, FeatureKind::Shape { .. }), "an oval is a shape");
        assert!(s([0.0, 1.0, 1.0]).is_err());
    }
}
