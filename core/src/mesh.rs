//! Triangle meshes as the viewport takes them: flat arrays of f32 positions
//! and normals, three vertices per triangle (no index buffer, like an STL).
//! Sent to the UI as raw little-endian bytes, never JSON.
//!
//! Solids come from Manifold (see eval.rs); this module is the wire format,
//! the performance-test mesh and small helpers.

use std::f64::consts::TAU;

use crate::document::Transform;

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
pub(crate) fn rotation(deg: [f64; 3]) -> [[f64; 3]; 3] {
    let [x, y, z] = deg.map(f64::to_radians);
    let (sx, cx, sy, cy, sz, cz) = (x.sin(), x.cos(), y.sin(), y.cos(), z.sin(), z.cos());
    // Rz * Ry * Rx
    [
        [cz * cy, cz * sy * sx - sz * cx, cz * sy * cx + sz * sx],
        [sz * cy, sz * sy * sx + cz * cx, sz * sy * cx - cz * sx],
        [-sy, cy * sx, cy * cx],
    ]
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

/// A mesh on its way to the viewport.
pub struct Part<'a> {
    pub id: u32,
    /// 0 = a body of the part, 1 = a cut/intersect tool (ghost).
    pub flags: u32,
    pub mesh: &'a Mesh,
    /// Per triangle: the feature that made it. Empty = all `id`.
    pub features: &'a [u32],
}

/// Wire format, little-endian:
/// `"SHM2"`, u32 part count, then per part u32 id, u32 triangle count and
/// u32 flags; then every part's positions, then every part's normals (f32 ×
/// 9 per triangle each), then every part's per-triangle feature ids (u32).
/// The UI makes buffer views per part without copying.
pub fn encode(parts: &[Part]) -> Vec<u8> {
    let tris: usize = parts.iter().map(|p| p.mesh.triangles()).sum();
    let mut out = Vec::with_capacity(8 + parts.len() * 12 + tris * (9 * 4 * 2 + 4));
    out.extend_from_slice(b"SHM2");
    out.extend_from_slice(&(parts.len() as u32).to_le_bytes());
    for p in parts {
        out.extend_from_slice(&p.id.to_le_bytes());
        out.extend_from_slice(&(p.mesh.triangles() as u32).to_le_bytes());
        out.extend_from_slice(&p.flags.to_le_bytes());
    }
    for p in parts {
        for f in &p.mesh.positions {
            out.extend_from_slice(&f.to_le_bytes());
        }
    }
    for p in parts {
        for f in &p.mesh.normals {
            out.extend_from_slice(&f.to_le_bytes());
        }
    }
    for p in parts {
        let n = p.mesh.triangles();
        if p.features.len() == n {
            for f in p.features {
                out.extend_from_slice(&f.to_le_bytes());
            }
        } else {
            for _ in 0..n {
                out.extend_from_slice(&p.id.to_le_bytes());
            }
        }
    }
    out
}

/// Signed volume by the divergence theorem: positive and right for a
/// closed, outward-facing mesh.
pub fn volume(m: &Mesh) -> f64 {
    m.positions
        .chunks_exact(9)
        .map(|t| {
            let v = |k: usize| [t[k] as f64, t[k + 1] as f64, t[k + 2] as f64];
            let (a, b, c) = (v(0), v(3), v(6));
            a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0])
        })
        .sum::<f64>()
        / 6.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube() -> Mesh {
        let p = |x: f64, y: f64, z: f64| [x, y, z];
        let mut m = Mesh::default();
        m.quad(p(0., 0., 0.), p(0., 1., 0.), p(1., 1., 0.), p(1., 0., 0.));
        m.quad(p(0., 0., 1.), p(1., 0., 1.), p(1., 1., 1.), p(0., 1., 1.));
        m.quad(p(0., 0., 0.), p(1., 0., 0.), p(1., 0., 1.), p(0., 0., 1.));
        m.quad(p(1., 1., 0.), p(0., 1., 0.), p(0., 1., 1.), p(1., 1., 1.));
        m.quad(p(0., 1., 0.), p(0., 0., 0.), p(0., 0., 1.), p(0., 1., 1.));
        m.quad(p(1., 0., 0.), p(1., 1., 0.), p(1., 1., 1.), p(1., 0., 1.));
        m
    }

    #[test]
    fn volume_and_transform() {
        let mut b = cube();
        assert!((volume(&b) - 1.0).abs() < 1e-9);
        b.transform(&Transform { position: [5.0, 0.0, 0.0], rotation: [0.0, 0.0, 90.0], ..Default::default() });
        let (lo, hi) = b.bounds().unwrap();
        let close = |a: [f32; 3], e: [f32; 3]| a.iter().zip(e).all(|(x, y)| (x - y).abs() < 1e-4);
        assert!(close(lo, [4.0, 0.0, 0.0]) && close(hi, [5.0, 1.0, 1.0]), "{lo:?} {hi:?}");
        assert!((volume(&b) - 1.0).abs() < 1e-4, "rotation keeps it outward-facing");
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
        let a = cube();
        let b = perf_mesh(8);
        let bytes = encode(&[
            Part { id: 7, flags: 0, mesh: &a, features: &[3; 12] },
            Part { id: 9, flags: 1, mesh: &b, features: &[] },
        ]);
        assert_eq!(&bytes[..4], b"SHM2");
        let u = |o: usize| u32::from_le_bytes(bytes[o..o + 4].try_into().unwrap());
        let nb = b.triangles();
        assert_eq!((u(4), u(8), u(12), u(16), u(20), u(24), u(28)), (2, 7, 12, 0, 9, nb as u32, 1));
        let tris = 12 + nb;
        assert_eq!(bytes.len(), 32 + tris * 9 * 4 * 2 + tris * 4);
        let first_normal = 32 + tris * 9 * 4;
        let nz = f32::from_le_bytes(bytes[first_normal + 8..first_normal + 12].try_into().unwrap());
        assert_eq!(nz, -1.0, "cube bottom faces down");
        let ids = 32 + tris * 9 * 4 * 2;
        assert_eq!((u(ids), u(ids + 11 * 4), u(ids + 12 * 4)), (3, 3, 9), "missing ids fall back to the part id");
    }
}
