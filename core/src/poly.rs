//! Solids as flat-sided polygons that can be edited directly: move corners,
//! extrude, inset, bevel, cut a ring of edges, dissolve edges.
//!
//! A face is one or more loops of vertex indices (the outline, then any
//! holes), counter-clockwise seen from outside. Faces stay whole while their
//! corners move, so a box whose corner was pulled up still has six faces. The
//! triangles are only made when Manifold or the viewport needs them.

use std::collections::{HashMap, HashSet, VecDeque};

use manifold_csg::{triangulation::triangulate_polygons, Manifold};
use serde::{Deserialize, Serialize};

use crate::{Error, Result};

pub type V3 = [f64; 3];

/// Most corners a directly editable shape may have. Every step of a drag
/// sends the whole shape, so this keeps dragging smooth.
pub const MAX_VERTS: usize = 8_000;

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Poly {
    pub verts: Vec<V3>,
    pub faces: Vec<Vec<Vec<u32>>>,
}

pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn mul(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
pub fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn len(a: V3) -> f64 {
    dot(a, a).sqrt()
}
pub fn unit(a: V3) -> V3 {
    let l = len(a);
    if l < 1e-15 {
        [0.0; 3]
    } else {
        mul(a, 1.0 / l)
    }
}
fn lerp(a: V3, b: V3, t: f64) -> V3 {
    add(a, mul(sub(b, a), t))
}

fn bad(msg: &str) -> Error {
    Error::Invalid(msg.into())
}

/// Where a half-edge sits: face, loop, position of its first vertex.
type At = (usize, usize, usize);
type HalfEdges = HashMap<(u32, u32), At>;

impl Poly {
    // ---- reading ---------------------------------------------------------

    /// Area-weighted normal (Newell), so it also works for bent faces.
    fn area_normal(&self, face: usize) -> V3 {
        let mut n = [0.0; 3];
        for lp in &self.faces[face] {
            let o = self.verts[lp[0] as usize];
            for i in 1..lp.len() - 1 {
                let c = cross(sub(self.verts[lp[i] as usize], o), sub(self.verts[lp[i + 1] as usize], o));
                n = add(n, mul(c, 0.5));
            }
        }
        n
    }

    pub fn normal(&self, face: usize) -> V3 {
        unit(self.area_normal(face))
    }

    pub fn area(&self, face: usize) -> f64 {
        len(self.area_normal(face))
    }

    fn half_edges(&self) -> Result<HalfEdges> {
        let mut m = HashMap::new();
        for (f, loops) in self.faces.iter().enumerate() {
            for (l, lp) in loops.iter().enumerate() {
                for i in 0..lp.len() {
                    if m.insert((lp[i], lp[(i + 1) % lp.len()]), (f, l, i)).is_some() {
                        return Err(bad("two faces share an edge the wrong way round"));
                    }
                }
            }
        }
        if m.keys().any(|&(a, b)| a == b || !m.contains_key(&(b, a))) {
            return Err(bad("the shape isn't closed"));
        }
        Ok(m)
    }

    /// Every edge once, with the two faces it joins, in a fixed order (face by
    /// face): the UI names edges by their place in this list.
    pub fn edges(&self) -> Vec<([u32; 2], [usize; 2])> {
        let mut owner: HashMap<(u32, u32), usize> = HashMap::new();
        for (f, loops) in self.faces.iter().enumerate() {
            for lp in loops {
                for i in 0..lp.len() {
                    owner.insert((lp[i], lp[(i + 1) % lp.len()]), f);
                }
            }
        }
        let mut out = Vec::with_capacity(owner.len() / 2);
        for (f, loops) in self.faces.iter().enumerate() {
            for lp in loops {
                for i in 0..lp.len() {
                    let (a, b) = (lp[i], lp[(i + 1) % lp.len()]);
                    if a < b {
                        out.push(([a, b], [f, owner.get(&(b, a)).copied().unwrap_or(f)]));
                    }
                }
            }
        }
        out
    }

    /// Triangles of one face, as vertex indices.
    pub fn face_triangles(&self, face: usize) -> Option<Vec<[u32; 3]>> {
        let loops = &self.faces[face];
        let flat: Vec<u32> = loops.iter().flatten().copied().collect();
        if flat.len() == 3 {
            return Some(vec![[flat[0], flat[1], flat[2]]]);
        }
        let n = self.normal(face);
        if dot(n, n) < 0.5 {
            return None;
        }
        // Any two axes that make a right-handed frame with the normal.
        let pick = if n[0].abs() < 0.6 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
        let x = unit(cross(pick, n));
        let y = cross(n, x);
        let o = self.verts[flat[0] as usize];
        let rings: Vec<Vec<[f64; 2]>> = loops
            .iter()
            .map(|lp| {
                lp.iter()
                    .map(|&v| {
                        let p = sub(self.verts[v as usize], o);
                        [dot(p, x), dot(p, y)]
                    })
                    .collect()
            })
            .collect();
        let tris = triangulate_polygons(&rings, 1e-9)?;
        Some(tris.into_iter().map(|t| t.map(|i| flat[i as usize])).collect())
    }

    pub fn to_manifold(&self) -> Result<Manifold> {
        let mut tris: Vec<u64> = Vec::new();
        for f in 0..self.faces.len() {
            let t = self.face_triangles(f).ok_or_else(|| bad("a face has collapsed"))?;
            tris.extend(t.iter().flatten().map(|&i| u64::from(i)));
        }
        let props: Vec<f64> = self.verts.iter().flatten().copied().collect();
        Manifold::from_mesh_f64(&props, 3, &tris).map_err(|_| bad("that would leave the shape open or crossed"))
    }

    /// Checks indices and numbers, without building the solid.
    pub fn validate(&self) -> Result<()> {
        if self.verts.len() > MAX_VERTS {
            return Err(Error::Invalid(format!("too detailed to edit directly (more than {MAX_VERTS} corners)")));
        }
        if self.faces.len() < 4 || self.faces.iter().any(|f| f.is_empty() || f.iter().any(|l| l.len() < 3)) {
            return Err(bad("the shape has too few faces"));
        }
        if self.faces.iter().flatten().flatten().any(|&i| i as usize >= self.verts.len()) {
            return Err(bad("the shape's faces name corners that don't exist"));
        }
        if !self.verts.iter().flatten().all(|v| v.is_finite() && v.abs() <= crate::document::MAX_MM) {
            return Err(bad("the shape is out of range"));
        }
        self.half_edges().map(|_| ())
    }

    /// Tidies an edited shape and refuses it if it is no longer a solid.
    fn finish(mut self) -> Result<Self> {
        self.compact();
        // A millionth of a millimetre: keeps files and the UI's copies short.
        for v in self.verts.iter_mut().flatten() {
            *v = (*v * 1e6).round() / 1e6;
        }
        self.validate()?;
        let m = self.to_manifold()?;
        if m.volume() < 1e-6 {
            return Err(bad("that would turn the shape inside out"));
        }
        Ok(self)
    }

    fn compact(&mut self) {
        let mut map = vec![u32::MAX; self.verts.len()];
        for &i in self.faces.iter().flatten().flatten() {
            map[i as usize] = 0;
        }
        let mut kept = Vec::with_capacity(self.verts.len());
        for (i, m) in map.iter_mut().enumerate() {
            if *m == 0 {
                *m = kept.len() as u32;
                kept.push(self.verts[i]);
            }
        }
        self.verts = kept;
        for i in self.faces.iter_mut().flatten().flatten() {
            *i = map[*i as usize];
        }
    }

    // ---- from a solid ----------------------------------------------------

    /// Flat faces of a solid: coplanar neighbouring triangles become one face,
    /// and corners halfway along a straight edge disappear.
    pub fn from_manifold(m: &Manifold) -> Result<Self> {
        let gl = m.to_meshgl64();
        let np = gl.num_prop();
        let props = gl.vert_properties();
        let mut weld: Vec<u32> = (0..(props.len() / np.max(1)) as u32).collect();
        for (a, b) in gl.merge_from_vert().into_iter().zip(gl.merge_to_vert()) {
            weld[a as usize] = b as u32;
        }
        let verts: Vec<V3> = props.chunks_exact(np.max(1)).map(|p| [p[0], p[1], p[2]]).collect();
        let tris: Vec<[u32; 3]> =
            gl.tri_verts().chunks_exact(3).map(|t| [t[0], t[1], t[2]].map(|i| weld[i as usize])).collect();
        if tris.is_empty() {
            return Err(bad("there is nothing solid here"));
        }
        let mut edge: HashMap<(u32, u32), usize> = HashMap::with_capacity(tris.len() * 3);
        for (t, v) in tris.iter().enumerate() {
            for k in 0..3 {
                edge.insert((v[k], v[(k + 1) % 3]), t);
            }
        }
        let p = |i: u32| verts[i as usize];
        let normals: Vec<V3> = tris.iter().map(|t| cross(sub(p(t[1]), p(t[0])), sub(p(t[2]), p(t[0])))).collect();

        // Grow each face from its largest triangle, whose normal is the most exact.
        let mut order: Vec<usize> = (0..tris.len()).collect();
        order.sort_by(|&a, &b| len(normals[b]).total_cmp(&len(normals[a])).then(a.cmp(&b)));
        let mut group = vec![usize::MAX; tris.len()];
        let mut groups = 0;
        for seed in order {
            if group[seed] != usize::MAX {
                continue;
            }
            let (n, o) = (unit(normals[seed]), p(tris[seed][0]));
            let mut queue = VecDeque::from([seed]);
            group[seed] = groups;
            while let Some(t) = queue.pop_front() {
                for k in 0..3 {
                    let Some(&u) = edge.get(&(tris[t][(k + 1) % 3], tris[t][k])) else { continue };
                    if group[u] != usize::MAX {
                        continue;
                    }
                    let flat = tris[u].iter().all(|&v| dot(sub(p(v), o), n).abs() < 1e-4);
                    let longest = (0..3).map(|k| len(sub(p(tris[u][k]), p(tris[u][(k + 1) % 3])))).fold(0.0, f64::max);
                    let sliver = len(normals[u]) < 1e-4 * longest;
                    if flat && (sliver || dot(unit(normals[u]), n) > 1.0 - 1e-5) {
                        group[u] = groups;
                        queue.push_back(u);
                    }
                }
            }
            groups += 1;
        }

        // Walk each face's outline: at every corner, turn through the face's own triangles.
        let mut faces: Vec<Vec<Vec<u32>>> = vec![Vec::new(); groups];
        let mut seen: HashSet<(u32, u32)> = HashSet::new();
        for t in 0..tris.len() {
            for k in 0..3 {
                let start = (tris[t][k], tris[t][(k + 1) % 3]);
                let outer = |e: (u32, u32), g: usize| edge.get(&(e.1, e.0)).map_or(true, |&u| group[u] != g);
                let g = group[t];
                if !outer(start, g) || seen.contains(&start) {
                    continue;
                }
                let mut lp = Vec::new();
                let mut e = start;
                loop {
                    seen.insert(e);
                    lp.push(e.0);
                    let mut tri = edge[&e];
                    loop {
                        let v = tris[tri];
                        let i = v.iter().position(|&x| x == e.1).expect("the edge is in its triangle");
                        e = (v[i], v[(i + 1) % 3]);
                        if outer(e, g) {
                            break;
                        }
                        // Into the neighbour, standing on its edge that ends at the same corner.
                        e = (e.1, e.0);
                        tri = edge[&e];
                    }
                    if e == start {
                        break;
                    }
                    if lp.len() > tris.len() * 3 {
                        return Err(bad("this shape is too tangled to edit directly"));
                    }
                }
                faces[g].push(lp);
            }
        }
        let mut out = Self { verts, faces };
        out.drop_straight_corners();
        for f in 0..out.faces.len() {
            out.outline_first(f);
        }
        out.finish()
    }

    /// Puts the loop with the largest area first: the outline, before the holes.
    fn outline_first(&mut self, face: usize) {
        if self.faces[face].len() < 2 {
            return;
        }
        let n = self.normal(face);
        let area = |lp: &Vec<u32>| {
            let o = self.verts[lp[0] as usize];
            (1..lp.len() - 1)
                .map(|i| dot(cross(sub(self.verts[lp[i] as usize], o), sub(self.verts[lp[i + 1] as usize], o)), n))
                .sum::<f64>()
        };
        let best = (0..self.faces[face].len())
            .max_by(|&a, &b| area(&self.faces[face][a]).total_cmp(&area(&self.faces[face][b])))
            .unwrap_or(0);
        self.faces[face].swap(0, best);
    }

    /// Removes corners where only two edges meet in a straight line.
    fn drop_straight_corners(&mut self) {
        self.drop_two_edge_corners(|a, v, b| {
            let d = unit(sub(b, a));
            let off = sub(v, a);
            len(sub(off, mul(d, dot(off, d)))) < 1e-5
        });
    }

    fn drop_two_edge_corners(&mut self, can: impl Fn(V3, V3, V3) -> bool) {
        let mut near: HashMap<u32, Vec<u32>> = HashMap::new();
        let mut used: HashMap<u32, Vec<(usize, usize)>> = HashMap::new();
        for (f, loops) in self.faces.iter().enumerate() {
            for (l, lp) in loops.iter().enumerate() {
                for i in 0..lp.len() {
                    let (a, b) = (lp[i], lp[(i + 1) % lp.len()]);
                    for (x, y) in [(a, b), (b, a)] {
                        let list = near.entry(x).or_default();
                        if !list.contains(&y) {
                            list.push(y);
                        }
                    }
                    used.entry(a).or_default().push((f, l));
                }
            }
        }
        let mut size: HashMap<(usize, usize), usize> = HashMap::new();
        for (f, loops) in self.faces.iter().enumerate() {
            for (l, lp) in loops.iter().enumerate() {
                size.insert((f, l), lp.len());
            }
        }
        let mut gone = HashSet::new();
        for v in 0..self.verts.len() as u32 {
            let Some(&[a, b]) = near.get(&v).map(Vec::as_slice) else { continue };
            let loops = &used[&v];
            if loops.iter().any(|at| size[at] <= 3) || near[&a].contains(&b) {
                continue;
            }
            if can(self.verts[a as usize], self.verts[v as usize], self.verts[b as usize]) {
                for at in loops {
                    *size.get_mut(at).expect("counted above") -= 1;
                }
                gone.insert(v);
                for (x, y) in [(a, b), (b, a)] {
                    for n in near.get_mut(&x).expect("has neighbours") {
                        if *n == v {
                            *n = y;
                        }
                    }
                }
            }
        }
        for lp in self.faces.iter_mut().flatten() {
            lp.retain(|v| !gone.contains(v));
        }
    }

    // ---- editing ---------------------------------------------------------

    fn check_faces(&self, faces: &[usize]) -> Result<()> {
        if faces.is_empty() || faces.iter().any(|&f| f >= self.faces.len()) {
            return Err(bad("pick a face first"));
        }
        Ok(())
    }

    /// Moves the given corners wherever `to` says.
    pub fn map_verts(mut self, verts: &[u32], to: impl Fn(V3) -> V3) -> Result<Self> {
        for v in verts.iter().collect::<HashSet<_>>() {
            let p = self.verts.get_mut(*v as usize).ok_or_else(|| bad("pick a corner first"))?;
            *p = to(*p);
        }
        self.finish()
    }

    /// Moves faces out (or in) along their normals; their neighbours stretch to follow.
    pub fn offset(mut self, faces: &[usize], distance: f64) -> Result<Self> {
        self.check_faces(faces)?;
        let mut at: HashMap<u32, Vec<V3>> = HashMap::new();
        for &f in faces {
            let n = self.normal(f);
            for &v in self.faces[f].iter().flatten() {
                at.entry(v).or_default().push(n);
            }
        }
        for (v, ns) in at {
            let mean = unit(ns.iter().fold([0.0; 3], |a, n| add(a, *n)));
            let k = ns.iter().map(|n| dot(mean, *n)).sum::<f64>() / ns.len() as f64;
            let p = &mut self.verts[v as usize];
            *p = add(*p, mul(mean, distance / k.max(0.2)));
        }
        self.finish()
    }

    /// Pulls faces out with new walls around them, or pushes them in to leave a pocket.
    /// The faces keep their numbers. Pushing right through makes a hole.
    pub fn extrude(self, faces: &[usize], distance: f64) -> Result<Self> {
        self.check_faces(faces)?;
        let region: HashSet<usize> = faces.iter().copied().collect();
        let n = unit(region.iter().fold([0.0; 3], |a, &f| add(a, self.area_normal(f))));
        if dot(n, n) < 0.5 {
            return Err(bad("those faces point in opposite directions"));
        }
        let he = self.half_edges()?;
        let mut rim: Vec<(u32, u32)> = he
            .iter()
            .filter(|((a, b), at)| region.contains(&at.0) && !region.contains(&he[&(*b, *a)].0))
            .map(|(e, _)| *e)
            .collect();
        rim.sort_unstable();
        let step = mul(n, distance);
        let mut out = self.clone();
        let mut twin: HashMap<u32, u32> = HashMap::new();
        for &(a, _) in &rim {
            twin.entry(a).or_insert_with(|| {
                out.verts.push(add(self.verts[a as usize], step));
                out.verts.len() as u32 - 1
            });
        }
        let mut moved = HashSet::new();
        for &f in &region {
            for v in out.faces[f].iter_mut().flatten() {
                match twin.get(v) {
                    Some(t) => *v = *t,
                    None => {
                        if moved.insert(*v) {
                            out.verts[*v as usize] = add(self.verts[*v as usize], step);
                        }
                    }
                }
            }
        }
        for (a, b) in rim {
            out.faces.push(vec![vec![a, b, twin[&b], twin[&a]]]);
        }
        let old = self.to_manifold()?;
        if let Some(block) = self.block(&region, n, distance) {
            // Out of the far side, or into another part of the same shape: let the kernel join or cut it.
            let clash = if distance < 0.0 {
                block.difference(&old).volume()
            } else {
                block.translate(n[0] * 1e-3, n[1] * 1e-3, n[2] * 1e-3).intersection(&old).volume()
            };
            if clash > 1e-3 * block.volume().min(1.0) {
                let m = if distance < 0.0 {
                    let past = self.block(&region, n, distance - 0.01).unwrap_or(block);
                    old.difference(&past.translate(n[0] * 1e-3, n[1] * 1e-3, n[2] * 1e-3))
                } else {
                    old.union(&block)
                };
                return Self::from_manifold(&m);
            }
        }
        out.finish()
    }

    /// The solid swept by faces moving `distance` along `n`.
    fn block(&self, region: &HashSet<usize>, n: V3, distance: f64) -> Option<Manifold> {
        let mut parts = Vec::new();
        for &f in region {
            let base = &self.faces[f];
            let mut p = Self::default();
            let mut top = Vec::new();
            let mut bottom = Vec::new();
            let (hi, lo) = if distance > 0.0 { (distance, 0.0) } else { (0.0, distance) };
            for lp in base {
                let at = p.verts.len() as u32;
                let k = lp.len() as u32;
                for h in [hi, lo] {
                    p.verts.extend(lp.iter().map(|&v| add(self.verts[v as usize], mul(n, h))));
                }
                top.push((0..k).map(|i| at + i).collect::<Vec<_>>());
                bottom.push((0..k).rev().map(|i| at + k + i).collect::<Vec<_>>());
                for i in 0..k {
                    let j = (i + 1) % k;
                    p.faces.push(vec![vec![at + k + i, at + k + j, at + j, at + i]]);
                }
            }
            p.faces.push(top);
            p.faces.push(bottom);
            parts.push(p.to_manifold().ok()?);
        }
        Some(Manifold::batch_union(&parts))
    }

    /// Where a corner of a face lands when both its edges move `w` into the face.
    fn inner_corner(&self, n: V3, before: u32, v: u32, after: u32, w: f64) -> V3 {
        let p = self.verts[v as usize];
        let in1 = cross(n, unit(sub(p, self.verts[before as usize])));
        let in2 = cross(n, unit(sub(self.verts[after as usize], p)));
        let k = 1.0 + dot(in1, in2);
        add(p, mul(add(in1, in2), w / k.max(0.05)))
    }

    /// Draws a smaller copy of each face inside it, `distance` from the edges.
    /// The inner face keeps the face's number.
    pub fn inset(mut self, faces: &[usize], distance: f64) -> Result<Self> {
        self.check_faces(faces)?;
        if distance <= 0.0 {
            return Err(bad("inset must be more than 0 mm"));
        }
        for &f in faces.iter().collect::<HashSet<_>>() {
            let n = self.normal(f);
            let loops = self.faces[f].clone();
            let mut inner = Vec::new();
            for lp in &loops {
                let k = lp.len();
                let at = self.verts.len() as u32;
                let pts: Vec<V3> = (0..k)
                    .map(|i| self.inner_corner(n, lp[(i + k - 1) % k], lp[i], lp[(i + 1) % k], distance))
                    .collect();
                for i in 0..k {
                    let j = (i + 1) % k;
                    let old = sub(self.verts[lp[j] as usize], self.verts[lp[i] as usize]);
                    if dot(sub(pts[j], pts[i]), old) <= 0.0 {
                        return Err(bad("that inset is wider than the face"));
                    }
                    self.faces.push(vec![vec![lp[i], lp[j], at + j as u32, at + i as u32]]);
                }
                self.verts.extend(pts);
                inner.push((0..k as u32).map(|i| at + i).collect());
            }
            self.faces[f] = inner;
        }
        self.finish()
    }

    /// Replaces edges with a flat (`segments` = 1) or rounded strip. `width` is how far the strip
    /// reaches into the faces on both sides; on a square edge that is the radius.
    pub fn bevel(self, edges: &[[u32; 2]], width: f64, segments: u32) -> Result<Self> {
        if edges.is_empty() {
            return Err(bad("pick an edge first"));
        }
        if width <= 0.0 {
            return Err(bad("the bevel must be more than 0 mm"));
        }
        let n = segments.clamp(1, 32) as usize;
        let he = self.half_edges()?;
        let mut picked: HashSet<(u32, u32)> = HashSet::new();
        for &[a, b] in edges {
            if !he.contains_key(&(a, b)) {
                return Err(bad("pick an edge first"));
            }
            let turn = dot(self.normal(he[&(a, b)].0), self.normal(he[&(b, a)].0)).clamp(-1.0, 1.0).acos();
            if turn < 0.01 {
                return Err(bad("that edge is flat, so there is nothing to bevel"));
            }
            picked.insert((a, b));
            picked.insert((b, a));
        }
        let mut corners: Vec<u32> = picked.iter().map(|e| e.0).collect();
        corners.sort_unstable();
        corners.dedup();

        let mut out = Self { verts: self.verts.clone(), faces: Vec::new() };
        // (face, corner) → what replaces the corner in that face's loop.
        let mut swap: HashMap<(usize, u32), Vec<u32>> = HashMap::new();
        // (corner, other end) → points across the strip's end, from the left face to the right one.
        let mut ends: HashMap<(u32, u32), Vec<u32>> = HashMap::new();
        let mut patches: Vec<Vec<u32>> = Vec::new();

        for &v in &corners {
            // Edges around the corner: `face[i]` lies between edge i and edge i + 1.
            let first = *picked.iter().filter(|e| e.0 == v).map(|e| &e.1).min().expect("v is on a picked edge");
            let (mut ring, mut face) = (Vec::new(), Vec::new());
            let mut x = first;
            loop {
                let (f, l, i) = he[&(v, x)];
                let lp = &self.faces[f][l];
                ring.push(x);
                face.push(f);
                x = lp[(i + lp.len() - 1) % lp.len()];
                if x == first {
                    break;
                }
                if ring.len() > 1000 {
                    return Err(bad("this corner is too tangled to bevel"));
                }
            }
            let k = ring.len();
            let o = self.verts[v as usize];
            let dir: Vec<V3> = ring.iter().map(|&r| unit(sub(self.verts[r as usize], o))).collect();
            let sel: Vec<usize> = (0..k).filter(|&i| picked.contains(&(v, ring[i]))).collect();
            let m = sel.len();
            let mut left = vec![u32::MAX; k];
            let mut right = vec![u32::MAX; k];
            let mut gaps = vec![0; m];
            let mut slid: HashMap<usize, u32> = HashMap::new();
            // Distance along an unpicked edge at which it is `width` away from its picked neighbour.
            let slide = |a: usize, b: usize| -> Result<f64> {
                let s = len(cross(dir[a], dir[b]));
                if s < 0.05 {
                    return Err(bad("pick the whole straight edge to bevel it"));
                }
                Ok(width / s)
            };
            for s in 0..m {
                let i = sel[s];
                let j = sel[(s + 1) % m];
                let gap = if m == 1 { k - 1 } else { (j + k - i) % k - 1 };
                gaps[s] = gap;
                if gap == 0 {
                    let q = self.inner_corner(self.normal(face[i]), ring[(i + 1) % k], v, ring[i], width);
                    out.verts.push(q);
                    let id = out.verts.len() as u32 - 1;
                    right[i] = id;
                    left[j] = id;
                    swap.insert((face[i], v), vec![id]);
                    continue;
                }
                let (a, b) = ((i + 1) % k, (i + gap) % k);
                let (mut sa, mut sb) = (slide(i, a)?, slide(j, b)?);
                if gap == 1 {
                    sa = (sa + sb) / 2.0;
                    sb = sa;
                }
                for g in 1..=gap {
                    let e = (i + g) % k;
                    let t = if e == a {
                        sa
                    } else if e == b {
                        sb
                    } else {
                        // Edges in between end on the chamfer's own plane.
                        if m != 1 || n != 1 {
                            return Err(bad("too many edges meet at that corner to round it; try a flat bevel"));
                        }
                        let (pa, pb) = (mul(dir[a], sa), mul(dir[b], sb));
                        let pn = cross(sub(pb, pa), dir[i]);
                        let t = dot(pa, pn) / dot(dir[e], pn);
                        if !t.is_finite() || t <= 0.0 {
                            return Err(bad("too many edges meet at that corner to bevel it"));
                        }
                        t
                    };
                    out.verts.push(add(o, mul(dir[e], t)));
                    slid.insert(e, out.verts.len() as u32 - 1);
                }
                right[i] = slid[&a];
                left[j] = slid[&b];
                swap.insert((face[i], v), vec![slid[&a]]);
                for g in 1..gap {
                    let e = (i + g) % k;
                    swap.insert((face[e], v), vec![slid[&((e + 1) % k)], slid[&e]]);
                }
                swap.insert((face[b], v), vec![slid[&b]]);
            }
            // The strip's profile at this corner: an arc touching both faces (or one straight step).
            let mut arcs: Vec<Vec<u32>> = Vec::with_capacity(m);
            for (s, &i) in sel.iter().enumerate() {
                let shared = m == 2 && gaps.iter().all(|&g| g <= 1);
                if shared && s == 1 {
                    arcs.push(arcs[0].iter().rev().copied().collect());
                    continue;
                }
                let (pl, pr) = (out.verts[left[i] as usize], out.verts[right[i] as usize]);
                let turn = |e: usize| {
                    let (r, l) = (face[e], face[(e + k - 1) % k]);
                    dot(self.normal(r), self.normal(l)).clamp(-1.0, 1.0).acos()
                };
                let phi = if shared { (turn(sel[0]) + turn(sel[1])) / 2.0 } else { turn(i) };
                let station = if m >= 3 { (dot(sub(pl, o), dir[i]) + dot(sub(pr, o), dir[i])) / 2.0 } else { 0.0 };
                let ctrl = add(o, mul(dir[i], station));
                let mut arc = vec![left[i]];
                for q in 1..n {
                    let (b, c) = arc_weights(phi, q as f64 / n as f64);
                    let p = add(add(mul(pl, 1.0 - b - c), mul(ctrl, b)), mul(pr, c));
                    out.verts.push(p);
                    arc.push(out.verts.len() as u32 - 1);
                }
                arc.push(right[i]);
                arcs.push(arc);
            }
            for (s, &i) in sel.iter().enumerate() {
                ends.insert((v, ring[i]), arcs[s].clone());
            }
            // What fills the corner between the strips.
            if m == 1 {
                let i = sel[0];
                if k == 2 {
                    return Err(bad("pick the whole edge to bevel it"));
                } else if k == 3 {
                    // The end face takes the profile as its new outline.
                    swap.insert((face[(i + 1) % k], v), arcs[0].clone());
                } else {
                    let mut p = vec![left[i]];
                    p.extend((1..k).map(|g| slid[&((i + g) % k)]));
                    patches.push(p);
                }
            } else if m == 2 {
                if !gaps.iter().all(|&g| g <= 1) {
                    for q in 0..n {
                        patches.push(vec![arcs[0][q], arcs[0][q + 1], arcs[1][n - q - 1], arcs[1][n - q]]);
                    }
                }
            } else if n == 1 {
                patches.push(arcs.iter().flatten().copied().collect());
            } else if m == 3 && gaps.iter().all(|&g| g <= 1) {
                let normals: Vec<V3> = sel.iter().map(|&i| self.normal(face[(i + k - 1) % k])).collect();
                corner_ball(&mut out.verts, &arcs, &normals, n, &mut patches);
            } else {
                let rim: Vec<u32> = {
                    let mut r: Vec<u32> = arcs.iter().flatten().copied().collect();
                    r.dedup();
                    if r.first() == r.last() {
                        r.pop();
                    }
                    r
                };
                let mean = rim.iter().fold([0.0; 3], |a, &i| add(a, out.verts[i as usize]));
                out.verts.push(mul(mean, 1.0 / rim.len() as f64));
                let c = out.verts.len() as u32 - 1;
                for i in 0..rim.len() {
                    patches.push(vec![rim[i], rim[(i + 1) % rim.len()], c]);
                }
            }
        }

        for (f, loops) in self.faces.iter().enumerate() {
            let mut new_loops = Vec::with_capacity(loops.len());
            for lp in loops {
                let new: Vec<Vec<u32>> =
                    lp.iter().map(|&v| swap.get(&(f, v)).cloned().unwrap_or_else(|| vec![v])).collect();
                for i in 0..lp.len() {
                    let j = (i + 1) % lp.len();
                    let old = sub(self.verts[lp[j] as usize], self.verts[lp[i] as usize]);
                    let (a, b) = (*new[i].last().expect("never empty"), new[j][0]);
                    if dot(sub(out.verts[b as usize], out.verts[a as usize]), old) <= 1e-9 {
                        return Err(bad("that bevel is too wide for the edges around it"));
                    }
                }
                new_loops.push(new.concat());
            }
            out.faces.push(new_loops);
        }
        let mut strips: Vec<(u32, u32)> = picked.iter().filter(|(a, b)| a < b).copied().collect();
        strips.sort_unstable();
        for (a, b) in strips {
            let (at_a, at_b) = (&ends[&(a, b)], &ends[&(b, a)]);
            for q in 0..n {
                patches.push(vec![at_b[q], at_a[n - q], at_a[n - q - 1], at_b[q + 1]]);
            }
        }
        for mut p in patches {
            p.dedup();
            if p.first() == p.last() {
                p.pop();
            }
            if p.len() >= 3 {
                out.faces.push(vec![p]);
            }
        }
        out.finish()
    }

    /// Cuts a ring of new edges around the shape, square to the edge `[a, b]` at `t` (0–1) along
    /// it. The solid keeps its form; the new corners come last in `verts`.
    pub fn loop_cut(self, edge: [u32; 2], t: f64) -> Result<Self> {
        let he = self.half_edges()?;
        if !he.contains_key(&(edge[0], edge[1])) {
            return Err(bad("pick an edge first"));
        }
        let (a, b) = (self.verts[edge[0] as usize], self.verts[edge[1] as usize]);
        let n = unit(sub(b, a));
        let at = lerp(a, b, t);
        let side: Vec<f64> = self
            .verts
            .iter()
            .map(|p| {
                let d = dot(sub(*p, at), n);
                if d.abs() < 1e-5 {
                    0.0
                } else {
                    d
                }
            })
            .collect();
        if side[edge[0] as usize] == 0.0 || side[edge[1] as usize] == 0.0 {
            return Err(bad("the cut is too close to the end of that edge"));
        }
        /// A place where the plane crosses a face's outline.
        #[derive(Clone, Copy, PartialEq, Eq, Hash)]
        enum X {
            Edge(u32, u32),
            Corner(u32),
        }
        let key = |a: u32, b: u32| if a < b { X::Edge(a, b) } else { X::Edge(b, a) };
        let point = |x: X| match x {
            X::Corner(v) => self.verts[v as usize],
            X::Edge(a, b) => {
                let (sa, sb) = (side[a as usize], side[b as usize]);
                lerp(self.verts[a as usize], self.verts[b as usize], sa / (sa - sb))
            }
        };
        // For each face, the pairs of crossings a cut line joins.
        let mut pairs: Vec<Vec<(X, X)>> = Vec::with_capacity(self.faces.len());
        for f in 0..self.faces.len() {
            let mut xs = Vec::new();
            for lp in &self.faces[f] {
                let k = lp.len();
                for i in 0..k {
                    let (p, v, q) = (lp[(i + k - 1) % k], lp[i], lp[(i + 1) % k]);
                    let (sp, sv, sq) = (side[p as usize], side[v as usize], side[q as usize]);
                    if sv * sq < 0.0 {
                        xs.push(key(v, q));
                    } else if sv == 0.0 && sp * sq < 0.0 {
                        xs.push(X::Corner(v));
                    }
                }
            }
            let along = cross(n, self.normal(f));
            xs.sort_by(|a, b| dot(point(*a), along).total_cmp(&dot(point(*b), along)));
            pairs.push(xs.chunks_exact(2).map(|c| (c[0], c[1])).collect());
        }
        let mut touching: HashMap<X, Vec<(usize, usize)>> = HashMap::new();
        for (f, ps) in pairs.iter().enumerate() {
            for (i, (a, b)) in ps.iter().enumerate() {
                touching.entry(*a).or_default().push((f, i));
                touching.entry(*b).or_default().push((f, i));
            }
        }
        // Follow the ring from the picked edge.
        let mut queue = VecDeque::from([key(edge[0], edge[1])]);
        let mut reached: HashSet<X> = queue.iter().copied().collect();
        let mut cuts: HashSet<(usize, usize)> = HashSet::new();
        while let Some(x) = queue.pop_front() {
            for &(f, i) in touching.get(&x).into_iter().flatten() {
                if cuts.insert((f, i)) {
                    let (a, b) = pairs[f][i];
                    for y in [a, b] {
                        if reached.insert(y) {
                            queue.push_back(y);
                        }
                    }
                }
            }
        }
        let mut out = self.clone();
        let mut id: HashMap<X, u32> = HashMap::new();
        let mut order: Vec<X> = reached.into_iter().collect();
        order.sort_by_key(|x| match x {
            X::Edge(a, b) => (*a, *b),
            X::Corner(v) => (*v, u32::MAX),
        });
        for x in order {
            let v = match x {
                X::Corner(v) => v,
                X::Edge(..) => {
                    out.verts.push(point(x));
                    out.verts.len() as u32 - 1
                }
            };
            id.insert(x, v);
        }
        for lp in out.faces.iter_mut().flatten() {
            let mut new = Vec::with_capacity(lp.len() + 2);
            for i in 0..lp.len() {
                new.push(lp[i]);
                if let Some(&x) = id.get(&key(lp[i], lp[(i + 1) % lp.len()])) {
                    new.push(x);
                }
            }
            *lp = new;
        }
        let mut cuts: Vec<(usize, usize)> = cuts.into_iter().collect();
        cuts.sort_unstable();
        let mut by_face: HashMap<usize, Vec<(u32, u32)>> = HashMap::new();
        for (f, i) in cuts {
            let (a, b) = pairs[f][i];
            by_face.entry(f).or_default().push((id[&a], id[&b]));
        }
        let mut faces: Vec<_> = by_face.into_iter().collect();
        faces.sort_unstable_by_key(|(f, _)| *f);
        for (f, lines) in faces {
            // Each side of the cut is walked on its own: leaving the outline at a crossing, along
            // the cut line, and back onto the outline at the other end.
            let mut next: HashMap<(u32, u32), u32> = HashMap::new();
            let mut all: Vec<(u32, u32)> = Vec::new();
            let across: HashMap<u32, u32> = lines.iter().flat_map(|&(a, b)| [(a, b), (b, a)]).collect();
            for lp in &out.faces[f] {
                let k = lp.len();
                for i in 0..k {
                    let (p, v, q) = (lp[(i + k - 1) % k], lp[i], lp[(i + 1) % k]);
                    all.push((v, q));
                    match across.get(&v) {
                        Some(&w) => {
                            next.insert((p, v), w);
                            next.insert((w, v), q);
                        }
                        None => {
                            next.insert((p, v), q);
                        }
                    }
                }
            }
            for (a, b) in lines {
                all.push((a, b));
                all.push((b, a));
            }
            let loops = walk(&all, &next).ok_or_else(|| bad("that cut doesn't close up"))?;
            // Holes stay with the piece that surrounds them.
            let nf = self.normal(f);
            let signed = |lp: &Vec<u32>| {
                let o = out.verts[lp[0] as usize];
                (1..lp.len() - 1)
                    .map(|i| dot(cross(sub(out.verts[lp[i] as usize], o), sub(out.verts[lp[i + 1] as usize], o)), nf))
                    .sum::<f64>()
            };
            let (outer, holes): (Vec<_>, Vec<_>) = loops.into_iter().partition(|l| signed(l) > 0.0);
            let mut split: Vec<Vec<Vec<u32>>> = outer.into_iter().map(|l| vec![l]).collect();
            for h in holes {
                let p = out.verts[h[0] as usize];
                let home = split.iter().position(|s| inside(&out.verts, &s[0], nf, p)).unwrap_or(0);
                split.get_mut(home).ok_or_else(|| bad("that cut doesn't close up"))?.push(h);
            }
            let mut split = split.into_iter();
            out.faces[f] = split.next().ok_or_else(|| bad("that cut doesn't close up"))?;
            out.faces.extend(split);
        }
        out.finish()
    }

    /// Removes edges, joining the faces on both sides into one.
    pub fn dissolve(mut self, edges: &[[u32; 2]]) -> Result<Self> {
        if edges.is_empty() {
            return Err(bad("pick an edge first"));
        }
        for &[a, b] in edges {
            let he = self.half_edges()?;
            // Joining two faces takes every edge they share, so a later pick may already be gone.
            let (Some(&(f, l, i)), Some(&(g, ..))) = (he.get(&(a, b)), he.get(&(b, a))) else { continue };
            if f == g {
                // A leftover edge with the same face on both sides: cut out the spur.
                let lp = &self.faces[f][l];
                let k = lp.len();
                if lp[(i + 2) % k] == a {
                    let drop = [(i + 1) % k, (i + 2) % k];
                    let kept: Vec<u32> = (0..k).filter(|x| !drop.contains(x)).map(|x| lp[x]).collect();
                    self.faces[f][l] = kept;
                }
                continue;
            }
            let mut next: HashMap<(u32, u32), u32> = HashMap::new();
            let mut all: Vec<(u32, u32)> = Vec::new();
            for lp in self.faces[f].iter().chain(&self.faces[g]) {
                let k = lp.len();
                for i in 0..k {
                    all.push((lp[i], lp[(i + 1) % k]));
                    next.insert((lp[i], lp[(i + 1) % k]), lp[(i + 2) % k]);
                }
            }
            let shared: HashSet<(u32, u32)> = {
                let set: HashSet<_> = all.iter().copied().collect();
                all.iter().copied().filter(|&(a, b)| set.contains(&(b, a))).collect()
            };
            let rest: Vec<(u32, u32)> = all.into_iter().filter(|e| !shared.contains(e)).collect();
            let mut joined: HashMap<(u32, u32), u32> = HashMap::new();
            for &e in &rest {
                // Skip over shared edges to the next one that stays.
                let mut n = (e.1, next[&e]);
                let mut guard = 0;
                while shared.contains(&n) {
                    n = (n.0, next[&(n.1, n.0)]);
                    guard += 1;
                    if guard > 10_000 {
                        return Err(bad("those faces can't be joined"));
                    }
                }
                joined.insert(e, n.1);
            }
            let loops =
                walk(&rest, &joined).filter(|l| !l.is_empty()).ok_or_else(|| bad("those faces can't be joined"))?;
            self.faces[f] = loops;
            self.faces[g] = Vec::new();
            self.outline_first(f);
        }
        self.faces.retain(|f| !f.is_empty());
        // Corners left with two edges were only there for the removed ones.
        self.drop_two_edge_corners(|_, _, _| true);
        if self.faces.iter().flatten().any(|l| l.len() < 3) || self.faces.len() < 4 {
            return Err(bad("the shape needs that edge"));
        }
        self.finish().map_err(|_| bad("the shape needs that edge"))
    }
}

/// Follows half-edges into closed loops.
fn walk(all: &[(u32, u32)], next: &HashMap<(u32, u32), u32>) -> Option<Vec<Vec<u32>>> {
    let mut seen: HashSet<(u32, u32)> = HashSet::new();
    let mut loops = Vec::new();
    for &start in all {
        if seen.contains(&start) {
            continue;
        }
        let mut lp = Vec::new();
        let mut e = start;
        loop {
            if !seen.insert(e) {
                return None;
            }
            lp.push(e.0);
            e = (e.1, *next.get(&e)?);
            if e == start {
                break;
            }
        }
        if lp.len() < 3 {
            return None;
        }
        loops.push(lp);
    }
    Some(loops)
}

/// Whether `p` is inside the loop, both seen along `n`.
fn inside(verts: &[V3], lp: &[u32], n: V3, p: V3) -> bool {
    let pick = if n[0].abs() < 0.6 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    let x = unit(cross(pick, n));
    let y = cross(n, x);
    let (px, py) = (dot(p, x), dot(p, y));
    let mut hit = false;
    for i in 0..lp.len() {
        let (a, b) = (verts[lp[i] as usize], verts[lp[(i + 1) % lp.len()] as usize]);
        let (ax, ay, bx, by) = (dot(a, x), dot(a, y), dot(b, x), dot(b, y));
        if (ay > py) != (by > py) && px < ax + (py - ay) / (by - ay) * (bx - ax) {
            hit = !hit;
        }
    }
    hit
}

/// A circular arc between two tangent points whose tangents meet at a control point, `phi` the
/// angle it turns through: how much of the control point and of the far end is in the point at `t`.
/// Being affine, the same weights give the right ellipse on a mitred cut.
fn arc_weights(phi: f64, t: f64) -> (f64, f64) {
    let phi = phi.clamp(1e-3, 3.13);
    let r = 1.0 / (phi / 2.0).tan();
    let a = phi * t;
    let (x, y) = (r * a.sin(), r * (1.0 - a.cos()));
    let c = y / phi.sin();
    (x - c * (1.0 + phi.cos()), c)
}

/// Fills a corner where three rounded edges meet with a piece of a ball.
fn corner_ball(verts: &mut Vec<V3>, arcs: &[Vec<u32>], normals: &[V3], n: usize, patches: &mut Vec<Vec<u32>>) {
    let c = [arcs[0][0], arcs[1][0], arcs[2][0]].map(|i| verts[i as usize]);
    let (dc, dn) = (sub(c[0], c[1]), sub(normals[0], normals[1]));
    let r = len(dc) / len(dn).max(1e-9) * if dot(dc, dn) >= 0.0 { 1.0 } else { -1.0 };
    let centre = {
        let sum = (0..3).fold([0.0; 3], |a, i| add(a, sub(c[i], mul(normals[i], r))));
        mul(sum, 1.0 / 3.0)
    };
    let mut grid: HashMap<(usize, usize), u32> = HashMap::new();
    for i in 0..=n {
        for j in 0..=n - i {
            let id = if j == 0 {
                arcs[0][i]
            } else if i == 0 {
                arcs[2][n - j]
            } else if i + j == n {
                arcs[1][j]
            } else {
                let w = [(n - i - j) as f64, i as f64, j as f64];
                let d = (0..3).fold([0.0; 3], |a, q| add(a, mul(normals[q], w[q])));
                verts.push(add(centre, mul(unit(d), r)));
                verts.len() as u32 - 1
            };
            grid.insert((i, j), id);
        }
    }
    for i in 0..n {
        for j in 0..n - i {
            patches.push(vec![grid[&(i, j)], grid[&(i + 1, j)], grid[&(i, j + 1)]]);
            if i + j + 1 < n {
                patches.push(vec![grid[&(i + 1, j)], grid[&(i + 1, j + 1)], grid[&(i, j + 1)]]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    fn cube(x: f64, y: f64, z: f64) -> Poly {
        Poly::from_manifold(&Manifold::cube(x, y, z, false)).unwrap()
    }
    fn vol(p: &Poly) -> f64 {
        p.to_manifold().unwrap().volume()
    }
    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-3 * b.abs().max(1.0)
    }
    fn face(p: &Poly, n: V3) -> usize {
        (0..p.faces.len()).max_by(|&a, &b| dot(p.normal(a), n).total_cmp(&dot(p.normal(b), n))).unwrap()
    }
    fn edge(p: &Poly, mid: V3) -> [u32; 2] {
        let d = |e: &[u32; 2]| len(sub(lerp(p.verts[e[0] as usize], p.verts[e[1] as usize], 0.5), mid));
        p.edges().into_iter().map(|e| e.0).min_by(|a, b| d(a).total_cmp(&d(b))).unwrap()
    }
    fn all_edges(p: &Poly) -> Vec<[u32; 2]> {
        p.edges().into_iter().map(|e| e.0).collect()
    }
    /// Corners − edges + faces = 2 for anything ball-like with whole faces.
    fn euler(p: &Poly) -> i64 {
        p.verts.len() as i64 - p.edges().len() as i64 + p.faces.len() as i64
    }

    #[test]
    fn solids_become_whole_faces() {
        let p = cube(20.0, 10.0, 5.0);
        assert_eq!((p.verts.len(), p.edges().len(), p.faces.len()), (8, 12, 6));
        let c = Poly::from_manifold(&Manifold::cylinder(10.0, 5.0, 5.0, 64, false)).unwrap();
        assert_eq!((c.verts.len(), c.edges().len(), c.faces.len()), (128, 192, 66));
        // A plate with a hole: the top and bottom have an outline and a hole, outline first.
        let m = Manifold::cube(20.0, 20.0, 5.0, false)
            .difference(&Manifold::cylinder(9.0, 4.0, 4.0, 32, false).translate(10.0, 10.0, -2.0));
        let p = Poly::from_manifold(&m).unwrap();
        assert_eq!(p.faces.len(), 6 + 32);
        let top = &p.faces[face(&p, [0.0, 0.0, 1.0])];
        assert_eq!((top.len(), top[0].len(), top[1].len()), (2, 4, 32));
        assert!(close(vol(&p), m.volume()));
        // Two boxes joined flush leave no seam on the shared sides.
        let m = Manifold::cube(10.0, 10.0, 10.0, false)
            .union(&Manifold::cube(10.0, 10.0, 10.0, false).translate(10.0, 0.0, 0.0));
        assert_eq!(Poly::from_manifold(&m).unwrap(), Poly::from_manifold(&m).unwrap());
        assert_eq!(Poly::from_manifold(&m).unwrap().faces.len(), 6);
    }

    #[test]
    fn moving_a_corner_keeps_six_faces_and_turning_inside_out_is_refused() {
        let p = cube(10.0, 10.0, 10.0);
        let v = p.verts.iter().position(|v| *v == [10.0, 10.0, 10.0]).unwrap() as u32;
        let up = p.clone().map_verts(&[v], |p| add(p, [0.0, 0.0, 6.0])).unwrap();
        assert_eq!(up.faces.len(), 6);
        assert!(vol(&up) > 1000.0);
        let top: Vec<u32> = p.faces[face(&p, [0.0, 0.0, 1.0])].concat();
        assert!(p.map_verts(&top, |p| add(p, [0.0, 0.0, -15.0])).is_err());
    }

    #[test]
    fn offset_moves_flat_and_round_faces() {
        let p = cube(10.0, 10.0, 10.0);
        let f = face(&p, [1.0, 0.0, 0.0]);
        assert!(close(vol(&p.offset(&[f], 2.5).unwrap()), 1250.0));
        let c = Poly::from_manifold(&Manifold::cylinder(10.0, 5.0, 5.0, 64, false)).unwrap();
        let sides: Vec<usize> = (0..c.faces.len()).filter(|&f| c.normal(f)[2].abs() < 0.5).collect();
        // Facets move by the distance, so the flats end up exactly 1 mm further out.
        let grown = vol(&c.clone().offset(&sides, 1.0).unwrap()) / vol(&c);
        let flat = 5.0 * (PI / 64.0).cos();
        assert!(close(grown, ((flat + 1.0) / flat).powi(2)), "{grown}");
    }

    #[test]
    fn extrude_out_in_and_right_through() {
        let p = cube(20.0, 20.0, 10.0);
        let top = face(&p, [0.0, 0.0, 1.0]);
        let q = p.clone().extrude(&[top], 5.0).unwrap();
        assert_eq!((q.faces.len(), q.verts.len()), (10, 12));
        assert!(close(vol(&q), 6000.0));
        assert!((q.normal(top)[2] - 1.0).abs() < 1e-9, "the pulled face keeps its number");
        // Inset, then push in for a pocket, then all the way through for a window.
        let i = p.inset(&[top], 5.0).unwrap();
        assert!(close(i.area(top), 100.0) && close(vol(&i), 4000.0));
        let pocket = i.clone().extrude(&[top], -4.0).unwrap();
        assert!(close(vol(&pocket), 4000.0 - 400.0));
        let window = i.extrude(&[top], -12.0).unwrap();
        assert!(close(vol(&window), 4000.0 - 1000.0), "{}", vol(&window));
        assert_eq!(euler(&window), 2, "one hole: 2 − 2 holes in faces + 2 loops");
    }

    #[test]
    fn extrude_two_neighbouring_faces_together() {
        let p = cube(10.0, 10.0, 10.0).loop_cut([0, 1], 0.5).unwrap();
        let tops: Vec<usize> = (0..p.faces.len()).filter(|&f| p.normal(f)[2] > 0.9).collect();
        let q = p.extrude(&tops, 3.0).unwrap();
        assert!(close(vol(&q), 1300.0));
    }

    #[test]
    fn insets_that_do_not_fit_are_refused() {
        let p = cube(10.0, 4.0, 10.0);
        let top = face(&p, [0.0, 0.0, 1.0]);
        assert!(p.clone().inset(&[top], 1.9).is_ok());
        assert!(p.inset(&[top], 2.1).is_err());
    }

    #[test]
    fn bevel_one_edge() {
        let p = cube(20.0, 10.0, 10.0);
        let e = edge(&p, [10.0, 0.0, 10.0]);
        let flat = p.clone().bevel(&[e], 2.0, 1).unwrap();
        assert_eq!((flat.faces.len(), euler(&flat)), (7, 2));
        assert!(close(vol(&flat), 2000.0 - 20.0 * 2.0));
        let round = p.clone().bevel(&[e], 2.0, 24).unwrap();
        let want = 2000.0 - 20.0 * (4.0 - PI);
        assert!((vol(&round) - want).abs() < 0.1, "{} vs {want}", vol(&round));
        assert_eq!(euler(&round), 2);
        assert!(p.bevel(&[e], 10.5, 1).is_err(), "wider than the face");
    }

    #[test]
    fn bevel_every_edge_of_a_box() {
        let p = cube(20.0, 20.0, 20.0);
        let flat = p.clone().bevel(&all_edges(&p), 2.0, 1).unwrap();
        assert_eq!((flat.faces.len(), euler(&flat)), (6 + 12 + 8, 2));
        let round = p.clone().bevel(&all_edges(&p), 2.0, 16).unwrap();
        assert_eq!(euler(&round), 2);
        // Rounded box: core + 6 slabs + 12 quarter cylinders + 8 ball corners.
        let (a, r) = (16.0f64, 2.0f64);
        let want = a.powi(3) + 6.0 * a * a * r + 3.0 * PI * r * r * a + 4.0 / 3.0 * PI * r.powi(3);
        assert!((vol(&round) - want).abs() < 2.0, "{} vs {want}", vol(&round));
    }

    #[test]
    fn bevel_two_edges_meeting_mitres_them() {
        let p = cube(20.0, 20.0, 20.0);
        let e = [edge(&p, [10.0, 0.0, 20.0]), edge(&p, [0.0, 10.0, 20.0])];
        for n in [1, 8] {
            let q = p.clone().bevel(&e, 3.0, n).unwrap();
            assert_eq!(euler(&q), 2);
            assert!(vol(&q) < 8000.0 && vol(&q) > 8000.0 - 2.0 * 20.0 * 4.5 - 1.0, "{}", vol(&q));
        }
    }

    #[test]
    fn bevel_the_rim_of_a_cylinder_and_of_a_hole() {
        let c = Poly::from_manifold(&Manifold::cylinder(10.0, 5.0, 5.0, 64, false)).unwrap();
        let rim: Vec<[u32; 2]> =
            all_edges(&c).into_iter().filter(|e| e.iter().all(|&v| c.verts[v as usize][2] > 9.9)).collect();
        assert_eq!(rim.len(), 64);
        let q = c.clone().bevel(&rim, 1.0, 1).unwrap();
        // Truncated cone on top: 9 mm straight, 1 mm from r 5 to r 4.
        let k = 32.0 * (2.0 * PI / 64.0).sin() / PI;
        let want = k * (PI * 25.0 * 9.0 + PI / 3.0 * (25.0 + 20.0 + 16.0));
        assert!((vol(&q) - want).abs() < 0.3, "{} vs {want}", vol(&q));
        assert_eq!(euler(&c.bevel(&rim, 1.0, 6).unwrap()), 2);

        let m = Manifold::cube(20.0, 20.0, 5.0, false)
            .difference(&Manifold::cylinder(9.0, 4.0, 4.0, 48, false).translate(10.0, 10.0, -2.0));
        let p = Poly::from_manifold(&m).unwrap();
        let rim: Vec<[u32; 2]> = p
            .edges()
            .into_iter()
            .map(|e| e.0)
            .filter(|e| {
                e.iter().all(|&v| {
                    let v = p.verts[v as usize];
                    v[2] > 4.9 && (v[0] - 10.0).hypot(v[1] - 10.0) < 5.0
                })
            })
            .collect();
        let q = p.clone().bevel(&rim, 1.0, 1).unwrap();
        assert!(vol(&q) < vol(&p), "a countersink removes material");
    }

    #[test]
    fn bevel_an_inside_corner_adds_material() {
        let m = Manifold::cube(20.0, 10.0, 20.0, false)
            .difference(&Manifold::cube(20.0, 20.0, 20.0, false).translate(5.0, -5.0, 5.0));
        let p = Poly::from_manifold(&m).unwrap();
        let e = edge(&p, [5.0, 5.0, 5.0]);
        let q = p.clone().bevel(&[e], 2.0, 12).unwrap();
        let gained = vol(&q) - vol(&p);
        assert!((gained - 10.0 * (4.0 - PI)).abs() < 0.1, "{gained}");
    }

    #[test]
    fn loop_cut_adds_a_ring_that_can_be_moved_and_dissolved() {
        let p = cube(20.0, 10.0, 10.0);
        let e = edge(&p, [10.0, 0.0, 10.0]);
        let q = p.clone().loop_cut(e, 0.25).unwrap();
        assert_eq!((q.verts.len(), q.faces.len(), euler(&q)), (12, 10, 2));
        assert!(close(vol(&q), 2000.0));
        let ring: Vec<u32> = (8..12).collect();
        let x: Vec<f64> = ring.iter().map(|&v| q.verts[v as usize][0]).collect();
        assert!(x.iter().all(|v| (v - 5.0).abs() < 1e-6) || x.iter().all(|v| (v - 15.0).abs() < 1e-6), "{x:?}");
        let new: Vec<[u32; 2]> = all_edges(&q).into_iter().filter(|e| e.iter().all(|v| ring.contains(v))).collect();
        assert_eq!(new.len(), 4);
        let back = q.dissolve(&new).unwrap();
        assert_eq!((back.verts.len(), back.faces.len()), (8, 6));
        assert!(p.loop_cut(e, 0.0).is_err());
    }

    #[test]
    fn loop_cut_through_a_face_with_a_hole() {
        let m = Manifold::cube(20.0, 20.0, 5.0, false)
            .difference(&Manifold::cylinder(9.0, 4.0, 4.0, 32, false).translate(10.0, 10.0, -2.0));
        let p = Poly::from_manifold(&m).unwrap();
        for t in [0.1, 0.45, 0.5] {
            let q = p.clone().loop_cut(edge(&p, [10.0, 0.0, 5.0]), t).unwrap();
            assert!(close(vol(&q), m.volume()), "t {t}");
        }
    }

    #[test]
    fn edges_the_shape_needs_stay() {
        // Taking one edge off a box folds two faces into one bent one; taking all of them is refused.
        let p = cube(10.0, 10.0, 10.0);
        assert!(p.clone().dissolve(&all_edges(&p)).is_err());
    }
}
