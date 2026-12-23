//! Files: Shim documents are 3MF files with the feature list stored alongside the mesh, so
//! slicers open them as-is and Shim reopens them fully editable. Plus STL export.

use std::collections::HashMap;
use std::io::{Cursor, Read, Write};

use crate::document::Document;
use crate::eval::Evaluated;
use crate::{Error, Result};

/// Where the feature list lives inside a 3MF.
pub const DOC_ENTRY: &str = "Metadata/shim.json";

use base64::Engine;

/// Most triangles an imported mesh may have.
pub const MAX_IMPORT_TRIS: usize = 2_000_000;

/// Unpacks a mesh feature's buffers.
pub fn decode_mesh(vertices: &str, triangles: &str) -> Result<(Vec<f32>, Vec<u32>)> {
    let b64 = base64::engine::general_purpose::STANDARD;
    let bad = |_| Error::Invalid("the mesh data is damaged".into());
    let v = b64.decode(vertices).map_err(bad)?;
    let t = b64.decode(triangles).map_err(bad)?;
    if v.len() % 12 != 0 || t.len() % 12 != 0 || t.len() / 12 > MAX_IMPORT_TRIS {
        return Err(Error::Invalid("the mesh data is damaged or too big".into()));
    }
    let v: Vec<f32> = v.chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
    let t: Vec<u32> = t.chunks_exact(4).map(|b| u32::from_le_bytes(b.try_into().unwrap())).collect();
    let n = (v.len() / 3) as u32;
    if t.iter().any(|i| *i >= n) || v.iter().any(|x| !x.is_finite()) {
        return Err(Error::Invalid("the mesh data is damaged".into()));
    }
    Ok((v, t))
}

/// An indexed triangle mesh, as read from a file.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Imported {
    pub vertices: Vec<f32>,
    pub triangles: Vec<u32>,
}

impl Imported {
    fn add_tri(&mut self, index: &mut HashMap<[u32; 3], u32>, tri: [[f32; 3]; 3]) {
        let mut ids = [0u32; 3];
        for (k, p) in tri.iter().enumerate() {
            let key = p.map(f32::to_bits);
            let next = (self.vertices.len() / 3) as u32;
            ids[k] = *index.entry(key).or_insert_with(|| {
                self.vertices.extend_from_slice(p);
                next
            });
        }
        if ids[0] != ids[1] && ids[1] != ids[2] && ids[0] != ids[2] {
            self.triangles.extend_from_slice(&ids);
        }
    }

    /// Moves it so it is centred in XY and sits on z = 0, and packs it for a `Mesh` feature.
    pub fn into_feature(mut self, source: &str) -> Result<crate::document::FeatureKind> {
        if self.triangles.is_empty() {
            return Err(Error::Parse("the file has no triangles".into()));
        }
        if self.triangles.len() / 3 > MAX_IMPORT_TRIS {
            return Err(Error::Parse(format!("the mesh has more than {MAX_IMPORT_TRIS} triangles")));
        }
        let mut lo = [f32::MAX; 3];
        let mut hi = [f32::MIN; 3];
        for p in self.vertices.chunks_exact(3) {
            for i in 0..3 {
                lo[i] = lo[i].min(p[i]);
                hi[i] = hi[i].max(p[i]);
            }
        }
        let shift = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, lo[2]];
        for p in self.vertices.chunks_exact_mut(3) {
            for i in 0..3 {
                p[i] -= shift[i];
            }
        }
        let v: Vec<f64> = self.vertices.iter().map(|x| f64::from(*x)).collect();
        let t: Vec<u64> = self.triangles.iter().map(|x| u64::from(*x)).collect();
        if manifold_csg::Manifold::from_mesh_f64(&v, 3, &t).is_err() {
            return Err(Error::Parse(
                "the mesh isn't watertight (it has holes or loose edges); repair it in your slicer or Meshmixer first"
                    .into(),
            ));
        }
        let b64 = base64::engine::general_purpose::STANDARD;
        let bytes = |it: &mut dyn Iterator<Item = [u8; 4]>| it.flatten().collect::<Vec<u8>>();
        Ok(crate::document::FeatureKind::Mesh {
            source: source.to_string(),
            vertices: b64.encode(bytes(&mut self.vertices.iter().map(|x| x.to_le_bytes()))),
            triangles: b64.encode(bytes(&mut self.triangles.iter().map(|x| x.to_le_bytes()))),
            scale: 1.0,
        })
    }
}

/// Reads binary or ASCII STL.
pub fn read_stl(bytes: &[u8]) -> Result<Imported> {
    let mut out = Imported::default();
    let mut index = HashMap::new();
    let binary_len = |n: usize| 84 + n * 50;
    let is_binary = bytes.len() >= 84 && {
        let n = u32::from_le_bytes(bytes[80..84].try_into().unwrap()) as usize;
        binary_len(n) == bytes.len()
    };
    if is_binary {
        for rec in bytes[84..].chunks_exact(50) {
            let f = |i: usize| f32::from_le_bytes(rec[i..i + 4].try_into().unwrap());
            let tri = [[f(12), f(16), f(20)], [f(24), f(28), f(32)], [f(36), f(40), f(44)]];
            if tri.iter().flatten().all(|x| x.is_finite()) {
                out.add_tri(&mut index, tri);
            }
        }
        return Ok(out);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| Error::Parse("not an STL file".into()))?;
    let mut pts: Vec<[f32; 3]> = Vec::new();
    for line in text.lines() {
        let mut it = line.split_whitespace();
        if it.next() == Some("vertex") {
            let v: Vec<f32> = it.filter_map(|s| s.parse().ok()).collect();
            if v.len() != 3 {
                return Err(Error::Parse("bad vertex line in STL".into()));
            }
            pts.push([v[0], v[1], v[2]]);
            if pts.len() == 3 {
                out.add_tri(&mut index, [pts[0], pts[1], pts[2]]);
                pts.clear();
            }
        }
    }
    Ok(out)
}

/// Value of `name="…"` in an XML start tag.
fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let key = format!(" {name}=\"");
    let start = tag.find(&key)? + key.len();
    let end = tag[start..].find('"')?;
    Some(&tag[start..start + end])
}

/// Reads every mesh in a 3MF (all model files, objects merged, build transforms ignored).
pub fn read_3mf_mesh(bytes: &[u8]) -> Result<Imported> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| Error::Parse("not a 3MF file".into()))?;
    let mut out = Imported::default();
    let mut index = HashMap::new();
    let names: Vec<String> = zip.file_names().filter(|n| n.ends_with(".model")).map(String::from).collect();
    for name in names {
        let mut xml = String::new();
        zip.by_name(&name)
            .map_err(|e| Error::Parse(e.to_string()))?
            .read_to_string(&mut xml)
            .map_err(|e| Error::Parse(e.to_string()))?;
        for mesh in xml.split("<mesh").skip(1) {
            let mesh = mesh.split("</mesh>").next().unwrap_or("");
            let mut verts: Vec<[f32; 3]> = Vec::new();
            for tag in mesh.split('<').filter(|t| t.starts_with("vertex ")) {
                let f = |n| attr(tag, n).and_then(|s| s.parse::<f32>().ok());
                match (f("x"), f("y"), f("z")) {
                    (Some(x), Some(y), Some(z)) => verts.push([x, y, z]),
                    _ => return Err(Error::Parse("bad vertex in 3MF".into())),
                }
            }
            for tag in mesh.split('<').filter(|t| t.starts_with("triangle ")) {
                let i = |n| attr(tag, n).and_then(|s| s.parse::<usize>().ok()).filter(|i| *i < verts.len());
                match (i("v1"), i("v2"), i("v3")) {
                    (Some(a), Some(b), Some(c)) => out.add_tri(&mut index, [verts[a], verts[b], verts[c]]),
                    _ => return Err(Error::Parse("bad triangle in 3MF".into())),
                }
            }
        }
    }
    Ok(out)
}

/// Binary STL of every body.
pub fn stl(ev: &Evaluated) -> Vec<u8> {
    let tris: usize = ev.bodies.iter().map(|b| b.mesh.positions.len() / 9).sum();
    let mut out = Vec::with_capacity(84 + tris * 50);
    let mut header = [0u8; 80];
    let tag = b"Shim STL (mm)";
    header[..tag.len()].copy_from_slice(tag);
    out.extend_from_slice(&header);
    out.extend_from_slice(&(tris as u32).to_le_bytes());
    for b in &ev.bodies {
        for t in b.mesh.positions.chunks_exact(9) {
            let (u, w) = ([t[3] - t[0], t[4] - t[1], t[5] - t[2]], [t[6] - t[0], t[7] - t[1], t[8] - t[2]]);
            let n = [u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0]];
            let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-20);
            for v in n.iter().map(|c| c / l).chain(t.iter().copied()) {
                out.extend_from_slice(&v.to_le_bytes());
            }
            out.extend_from_slice(&[0, 0]);
        }
    }
    out
}

/// The 3MF model XML: one object per body, vertices shared.
fn model_xml(ev: &Evaluated, name: &str) -> String {
    let mut s = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<model unit=\"millimeter\" xml:lang=\"en-US\" \
         xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\">\n",
    );
    s += &format!(
        " <metadata name=\"Title\">{}</metadata>\n <metadata name=\"Application\">Shim</metadata>\n <resources>\n",
        xml_escape(name)
    );
    let mut items = String::new();
    for (i, b) in ev.bodies.iter().enumerate() {
        let id = i + 1;
        let mut index: HashMap<[u32; 3], u32> = HashMap::new();
        let mut verts = String::new();
        let mut tris = String::new();
        for t in b.mesh.positions.chunks_exact(9) {
            let mut ids = [0u32; 3];
            for (k, p) in t.chunks_exact(3).enumerate() {
                let key = [p[0].to_bits(), p[1].to_bits(), p[2].to_bits()];
                let next = index.len() as u32;
                ids[k] = *index.entry(key).or_insert_with(|| {
                    verts += &format!("     <vertex x=\"{}\" y=\"{}\" z=\"{}\"/>\n", p[0], p[1], p[2]);
                    next
                });
            }
            if ids[0] != ids[1] && ids[1] != ids[2] && ids[0] != ids[2] {
                tris += &format!("     <triangle v1=\"{}\" v2=\"{}\" v3=\"{}\"/>\n", ids[0], ids[1], ids[2]);
            }
        }
        s += &format!(
            "  <object id=\"{id}\" name=\"{} {}\" type=\"model\">\n   <mesh>\n    <vertices>\n{verts}    </vertices>\n    <triangles>\n{tris}    </triangles>\n   </mesh>\n  </object>\n",
            xml_escape(name),
            id
        );
        items += &format!("  <item objectid=\"{id}\"/>\n");
    }
    s += &format!(" </resources>\n <build>\n{items} </build>\n</model>\n");
    s
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

const CONTENT_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
 <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
 <Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/>
 <Default Extension="json" ContentType="application/json"/>
</Types>
"#;

const RELS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
 <Relationship Target="/3D/3dmodel.model" Id="rel0" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/>
</Relationships>
"#;

/// A 3MF of the evaluated part. With `doc`, the feature list goes in too (a Shim document).
pub fn threemf(ev: &Evaluated, name: &str, doc: Option<&Document>) -> Result<Vec<u8>> {
    let io = |e: std::io::Error| Error::Parse(e.to_string());
    let zerr = |e: zip::result::ZipError| Error::Parse(e.to_string());
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut entries: Vec<(&str, String)> = vec![
        ("[Content_Types].xml", CONTENT_TYPES.into()),
        ("_rels/.rels", RELS.into()),
        ("3D/3dmodel.model", model_xml(ev, name)),
    ];
    if let Some(d) = doc {
        entries.push((DOC_ENTRY, d.to_json()));
    }
    for (path, body) in entries {
        zip.start_file(path, opts).map_err(zerr)?;
        zip.write_all(body.as_bytes()).map_err(io)?;
    }
    Ok(zip.finish().map_err(zerr)?.into_inner())
}

/// Reads the feature list back out of a Shim 3MF.
pub fn open_3mf(bytes: &[u8]) -> Result<Document> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| Error::Parse("not a 3MF file".into()))?;
    let mut entry = zip
        .by_name(DOC_ENTRY)
        .map_err(|_| Error::Parse("this 3MF has no Shim feature list (mesh import comes later)".into()))?;
    let mut json = String::new();
    entry.read_to_string(&mut json).map_err(|e| Error::Parse(e.to_string()))?;
    Document::from_json(&json)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{Edit, FeatureKind, Op, Transform};
    use crate::eval::evaluate;

    fn doc() -> Document {
        let mut d = Document::default();
        d.apply(Edit::Add {
            kind: FeatureKind::Box { size: [10.0, 20.0, 5.0] },
            name: None,
            op: Op::Join,
            transform: Transform::default(),
            index: None,
        })
        .unwrap();
        d
    }

    #[test]
    fn stl_has_header_count_and_triangles() {
        let ev = evaluate(&doc());
        let b = stl(&ev);
        let n = u32::from_le_bytes(b[80..84].try_into().unwrap()) as usize;
        assert_eq!(n, 12);
        assert_eq!(b.len(), 84 + n * 50);
    }

    #[test]
    fn threemf_round_trips_the_feature_list() {
        let d = doc();
        let ev = evaluate(&d);
        let bytes = threemf(&ev, "Test <box>", Some(&d)).unwrap();
        assert_eq!(open_3mf(&bytes).unwrap(), d);
        // The model is plain 3MF: 8 shared corners, 12 triangles.
        let mut zip = zip::ZipArchive::new(Cursor::new(&bytes)).unwrap();
        let mut xml = String::new();
        zip.by_name("3D/3dmodel.model").unwrap().read_to_string(&mut xml).unwrap();
        assert_eq!(xml.matches("<vertex ").count(), 8);
        assert_eq!(xml.matches("<triangle ").count(), 12);
        assert!(xml.contains("Test &lt;box&gt;"));
        // Export without the document can't be reopened as a Shim file.
        assert!(open_3mf(&threemf(&ev, "x", None).unwrap()).is_err());
    }

    #[test]
    fn threemf_round_trips_an_edited_shape() {
        let mut d = doc();
        let f = d.features[0].clone();
        let top = crate::reshape::ShapeOp::Bevel { edges: vec![[0, 1]], width: 1.0, segments: 4 };
        let (kind, _) = crate::reshape::reshape(&f, &top)
            .or_else(|_| {
                // Corner numbering is the kernel's; if 0-1 is a diagonal, 0-2 is an edge.
                let other = crate::reshape::ShapeOp::Bevel { edges: vec![[0, 2]], width: 1.0, segments: 4 };
                crate::reshape::reshape(&f, &other)
            })
            .unwrap();
        assert!(matches!(kind, FeatureKind::Shape { .. }));
        d.apply(Edit::Convert { id: f.id, kind }).unwrap();
        let back = open_3mf(&threemf(&evaluate(&d), "x", Some(&d)).unwrap()).unwrap();
        assert_eq!(back, d);
        assert_eq!(crate::eval::volume(&back), crate::eval::volume(&d));
    }

    #[test]
    fn imports_stl_and_3mf_meshes_as_features() {
        let d = doc();
        let ev = evaluate(&d);
        for imported in [read_stl(&stl(&ev)).unwrap(), read_3mf_mesh(&threemf(&ev, "x", None).unwrap()).unwrap()] {
            assert_eq!(imported.vertices.len(), 8 * 3);
            assert_eq!(imported.triangles.len(), 12 * 3);
            let kind = imported.into_feature("box.stl").unwrap();
            kind.validate().unwrap();
            let mut e = Document::default();
            e.apply(Edit::Add { kind, name: None, op: Op::Join, transform: Transform::default(), index: None })
                .unwrap();
            let v = crate::eval::volume(&e);
            assert!((v - 1000.0).abs() < 1e-3, "{v}");
            let b = crate::eval::feature_bounds(&e, 1).unwrap();
            assert!((b.0[0] + 5.0).abs() < 1e-4 && b.0[2].abs() < 1e-6, "{b:?}");
        }
        // ASCII STL, and an open (non-watertight) surface is refused.
        let ascii = "solid t\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid t\n";
        let one = read_stl(ascii.as_bytes()).unwrap();
        assert_eq!(one.triangles.len(), 3);
        assert!(one.into_feature("open.stl").is_err());
    }
}
