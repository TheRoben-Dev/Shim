//! Triangle meshes as the viewport takes them: flat arrays of f32 positions
//! and normals, three vertices per triangle (no index buffer, like an STL).
//! Sent to the UI as raw little-endian bytes, never JSON.
//!
//! Week 1 tessellates primitives directly. Manifold takes over solids (and
//! booleans) in week 2; this module stays as the wire format and for the
//! performance test mesh.

use std::f64::consts::{PI, TAU};

use crate::document::{FeatureKind, Transform};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mesh {
    pub positions: Vec<f32>,
    pub normals: Vec<f32>,
}

type V3 = [f64; 3];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn norm(a: V3) -> V3 {
    let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
    if l == 0.0 {
        [0.0, 0.0, 1.0]
    } else {
        [a[0] / l, a[1] / l, a[2] / l]
    }
}

impl Mesh {
    pub fn triangles(&self) -> usize {
        self.positions.len() / 9
    }

    fn push(&mut self, p: V3, n: V3) {
        self.positions.extend(p.map(|v| v as f32));
        self.normals.extend(n.map(|v| v as f32));
    }

    /// A flat triangle (counter-clockwise seen from outside).
    pub fn tri(&mut self, a: V3, b: V3, c: V3) {
        let n = norm(cross(sub(b, a), sub(c, a)));
        self.push(a, n);
        self.push(b, n);
        self.push(c, n);
    }

    /// A smooth triangle with a normal per vertex.
    pub fn tri_smooth(&mut self, v: [(V3, V3); 3]) {
        for (p, n) in v {
            self.push(p, n);
        }
    }

    pub fn quad(&mut self, a: V3, b: V3, c: V3, d: V3) {
        self.tri(a, b, c);
        self.tri(a, c, d);
    }

    pub fn append(&mut self, other: &Mesh) {
        self.positions.extend_from_slice(&other.positions);
        self.normals.extend_from_slice(&other.normals);
    }

    /// Rotates (X, then Y, then Z, degrees) and moves the mesh.
    pub fn transform(&mut self, t: &Transform) {
        let m = rotation(t.rotation);
        let apply = |v: &mut [f32], offset: Option<V3>| {
            for c in v.chunks_exact_mut(3) {
                let p = [c[0] as f64, c[1] as f64, c[2] as f64];
                let mut r = [0.0; 3];
                for (i, row) in m.iter().enumerate() {
                    r[i] = row[0] * p[0] + row[1] * p[1] + row[2] * p[2] + offset.map_or(0.0, |o| o[i]);
                }
                c.copy_from_slice(&r.map(|x| x as f32));
            }
        };
        apply(&mut self.positions, Some(t.position));
        apply(&mut self.normals, None);
    }

    /// Axis-aligned bounds, or None when empty.
    pub fn bounds(&self) -> Option<([f32; 3], [f32; 3])> {
        let mut it = self.positions.chunks_exact(3);
        let first = it.next()?;
        let mut lo = [first[0], first[1], first[2]];
        let mut hi = lo;
        for c in it {
            for i in 0..3 {
                lo[i] = lo[i].min(c[i]);
                hi[i] = hi[i].max(c[i]);
            }
        }
        Some((lo, hi))
    }
}

/// Rotation matrix for X, then Y, then Z (extrinsic), angles in degrees.
fn rotation(deg: [f64; 3]) -> [[f64; 3]; 3] {
    let [x, y, z] = deg.map(f64::to_radians);
    let (sx, cx, sy, cy, sz, cz) = (x.sin(), x.cos(), y.sin(), y.cos(), z.sin(), z.cos());
    // Rz * Ry * Rx
    [
        [cz * cy, cz * sy * sx - sz * cx, cz * sy * cx + sz * sx],
        [sz * cy, sz * sy * sx + cz * cx, sz * sy * cx - cz * sx],
        [-sy, cy * sx, cy * cx],
    ]
}

pub fn box_mesh(s: V3) -> Mesh {
    let [w, d, h] = s;
    let p = |x: f64, y: f64, z: f64| [x * w, y * d, z * h];
    let mut m = Mesh::default();
    m.quad(p(0., 0., 0.), p(0., 1., 0.), p(1., 1., 0.), p(1., 0., 0.)); // bottom
    m.quad(p(0., 0., 1.), p(1., 0., 1.), p(1., 1., 1.), p(0., 1., 1.)); // top
    m.quad(p(0., 0., 0.), p(1., 0., 0.), p(1., 0., 1.), p(0., 0., 1.)); // front (-Y)
    m.quad(p(1., 1., 0.), p(0., 1., 0.), p(0., 1., 1.), p(1., 1., 1.)); // back
    m.quad(p(0., 1., 0.), p(0., 0., 0.), p(0., 0., 1.), p(0., 1., 1.)); // left (-X)
    m.quad(p(1., 0., 0.), p(1., 1., 0.), p(1., 1., 1.), p(1., 0., 1.)); // right
    m
}

pub fn cylinder_mesh(r: f64, h: f64, segments: u32) -> Mesh {
    let n = segments.max(3);
    let mut m = Mesh::default();
    let at = |i: u32| {
        let a = TAU * f64::from(i % n) / f64::from(n);
        (a.cos(), a.sin())
    };
    for i in 0..n {
        let (c0, s0) = at(i);
        let (c1, s1) = at(i + 1);
        let (b0, b1, t0, t1) = ([r * c0, r * s0, 0.0], [r * c1, r * s1, 0.0], [r * c0, r * s0, h], [r * c1, r * s1, h]);
        let (n0, n1) = ([c0, s0, 0.0], [c1, s1, 0.0]);
        m.tri_smooth([(b0, n0), (b1, n1), (t1, n1)]);
        m.tri_smooth([(b0, n0), (t1, n1), (t0, n0)]);
        m.tri([0.0, 0.0, h], t0, t1);
        m.tri([0.0, 0.0, 0.0], b1, b0);
    }
    m
}

pub fn sphere_mesh(r: f64, segments: u32) -> Mesh {
    let lon = segments.max(3);
    let lat = (lon / 2).max(2);
    let point = |i: u32, j: u32| {
        let theta = PI * f64::from(j) / f64::from(lat); // 0 at +Z
        let phi = TAU * f64::from(i % lon) / f64::from(lon);
        let n = [theta.sin() * phi.cos(), theta.sin() * phi.sin(), theta.cos()];
        ([n[0] * r, n[1] * r, n[2] * r], n)
    };
    let mut m = Mesh::default();
    for j in 0..lat {
        for i in 0..lon {
            let (a, b, c, d) = (point(i, j), point(i, j + 1), point(i + 1, j + 1), point(i + 1, j));
            if j != 0 {
                m.tri_smooth([a, b, d]);
            }
            if j != lat - 1 {
                m.tri_smooth([b, c, d]);
            }
        }
    }
    m
}

pub fn feature_mesh(kind: &FeatureKind) -> Mesh {
    match *kind {
        FeatureKind::Box { size } => box_mesh(size),
        FeatureKind::Cylinder { radius, height, segments } => cylinder_mesh(radius, height, segments),
        FeatureKind::Sphere { radius, segments } => sphere_mesh(radius, segments),
    }
}

/// The performance-test part: a bumpy torus with exactly `2 * rings * sides`
/// triangles, flat shaded like an imported STL, sized to sit on a 180 mm bed.
/// Bumps give every triangle a different normal so nothing is batched away.
pub fn perf_mesh(target_triangles: usize) -> Mesh {
    let target = target_triangles.max(8);
    // rings : sides = 8 : 5 keeps the quads roughly square on this torus.
    let quads = target.div_ceil(2) as f64;
    let sides = ((quads * 5.0 / 8.0).sqrt().round() as usize).max(2);
    let rings = (quads / sides as f64).ceil() as usize;
    let (big, small) = (55.0, 22.0);
    let point = |i: usize, j: usize| {
        let u = TAU * (i % rings) as f64 / rings as f64;
        let v = TAU * (j % sides) as f64 / sides as f64;
        let bump = 1.0 + 0.06 * (7.0 * u).sin() * (5.0 * v).cos() + 0.02 * (31.0 * u + 17.0 * v).sin();
        let rr = small * bump;
        [(big + rr * v.cos()) * u.cos() + 90.0, (big + rr * v.cos()) * u.sin() + 90.0, rr * v.sin() + small * 1.1]
    };
    let mut m =
        Mesh { positions: Vec::with_capacity(rings * sides * 18), normals: Vec::with_capacity(rings * sides * 18) };
    for i in 0..rings {
        for j in 0..sides {
            m.quad(point(i, j), point(i + 1, j), point(i + 1, j + 1), point(i, j + 1));
        }
    }
    m
}

/// Wire format, little-endian:
/// `"SHM1"`, u32 part count, then per part u32 id and u32 triangle count,
/// then every part's positions, then every part's normals (f32 × 9 per
/// triangle each). The UI makes one buffer view per part without copying.
pub fn encode(parts: &[(u32, &Mesh)]) -> Vec<u8> {
    let floats: usize = parts.iter().map(|(_, m)| m.positions.len() * 2).sum();
    let mut out = Vec::with_capacity(8 + parts.len() * 8 + floats * 4);
    out.extend_from_slice(b"SHM1");
    out.extend_from_slice(&(parts.len() as u32).to_le_bytes());
    for (id, m) in parts {
        out.extend_from_slice(&id.to_le_bytes());
        out.extend_from_slice(&(m.triangles() as u32).to_le_bytes());
    }
    for (_, m) in parts {
        for f in &m.positions {
            out.extend_from_slice(&f.to_le_bytes());
        }
    }
    for (_, m) in parts {
        for f in &m.normals {
            out.extend_from_slice(&f.to_le_bytes());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Signed volume by the divergence theorem: positive and right for a
    /// closed, outward-facing mesh.
    fn volume(m: &Mesh) -> f64 {
        m.positions
            .chunks_exact(9)
            .map(|t| {
                let v = |k: usize| [t[k] as f64, t[k + 1] as f64, t[k + 2] as f64];
                let (a, b, c) = (v(0), v(3), v(6));
                a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                    + a[2] * (b[0] * c[1] - b[1] * c[0])
            })
            .sum::<f64>()
            / 6.0
    }

    #[test]
    fn primitives_are_closed_and_face_outwards() {
        let b = box_mesh([20.0, 10.0, 5.0]);
        assert_eq!(b.triangles(), 12);
        assert!((volume(&b) - 1000.0).abs() < 1e-6);
        let c = cylinder_mesh(5.0, 10.0, 256);
        let exact = PI * 25.0 * 10.0;
        assert!((volume(&c) - exact).abs() / exact < 0.01, "{}", volume(&c));
        let s = sphere_mesh(10.0, 128);
        let exact = 4.0 / 3.0 * PI * 1000.0;
        assert!((volume(&s) - exact).abs() / exact < 0.01, "{}", volume(&s));
    }

    #[test]
    fn transform_moves_and_rotates() {
        let mut b = box_mesh([10.0, 10.0, 10.0]);
        b.transform(&Transform { position: [5.0, 0.0, 0.0], rotation: [0.0, 0.0, 90.0] });
        let (lo, hi) = b.bounds().unwrap();
        let close = |a: [f32; 3], e: [f32; 3]| a.iter().zip(e).all(|(x, y)| (x - y).abs() < 1e-4);
        assert!(close(lo, [-5.0, 0.0, 0.0]), "{lo:?}");
        assert!(close(hi, [5.0, 10.0, 10.0]), "{hi:?}");
        assert!((volume(&b) - 1000.0).abs() < 1e-3, "rotation keeps it outward-facing");
    }

    #[test]
    fn perf_mesh_hits_its_size_and_fits_the_bed() {
        let m = perf_mesh(200_000);
        let t = m.triangles();
        assert!((200_000..201_000).contains(&t), "{t}");
        let (lo, hi) = m.bounds().unwrap();
        assert!(lo.iter().take(2).all(|&v| v >= 0.0) && hi.iter().take(2).all(|&v| v <= 180.0), "{lo:?} {hi:?}");
        assert!(lo[2] >= 0.0);
    }

    #[test]
    fn encoding_has_the_documented_layout() {
        let a = box_mesh([1.0, 1.0, 1.0]);
        let b = cylinder_mesh(1.0, 1.0, 8);
        let bytes = encode(&[(7, &a), (9, &b)]);
        assert_eq!(&bytes[..4], b"SHM1");
        let u = |o: usize| u32::from_le_bytes(bytes[o..o + 4].try_into().unwrap());
        assert_eq!((u(4), u(8), u(12), u(16), u(20)), (2, 7, 12, 9, 32));
        assert_eq!(bytes.len(), 24 + (12 + 32) * 9 * 4 * 2);
        // The first normal follows all positions.
        let first_normal = 24 + (12 + 32) * 9 * 4;
        let nz = f32::from_le_bytes(bytes[first_normal + 8..first_normal + 12].try_into().unwrap());
        assert_eq!(nz, -1.0, "box bottom faces down");
    }
}
