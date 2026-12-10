//! Files: Shim documents are 3MF files with the feature list stored alongside the mesh, so
//! slicers open them as-is and Shim reopens them fully editable. Plus STL export.

use std::collections::HashMap;
use std::io::{Cursor, Read, Write};

use crate::document::Document;
use crate::eval::Evaluated;
use crate::{Error, Result};

/// Where the feature list lives inside a 3MF.
pub const DOC_ENTRY: &str = "Metadata/shim.json";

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
}
