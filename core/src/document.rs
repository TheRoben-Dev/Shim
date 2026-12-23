//! The document: an ordered list of features. Every change goes through an
//! [`Edit`], and applying an edit returns the edit that undoes it, so the
//! history never has to copy the whole document.
//!
//! Stored as JSON (later inside the 3MF). All lengths are millimetres,
//! all angles degrees.

use crate::poly::Poly;
use crate::templates::Template;
use crate::text::{TextAlign, TextFont};
use serde::{Deserialize, Serialize};

use crate::{Error, Result};

/// Bumped when the stored JSON changes shape; older files are migrated on load.
/// 2 added `shape` features. A document without any is still written as 1, so an older Shim opens it.
pub const FORMAT: u32 = 2;

/// Largest size we accept for any length. Far beyond any bed, small enough
/// that a typo (an extra zero or three) is caught instead of built.
pub const MAX_MM: f64 = 10_000.0;

pub type FeatureId = u32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Simple,
    Advanced,
}

/// How a feature's solid combines with the ones before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Op {
    /// Union with the part so far.
    #[default]
    Join,
    /// Subtract from the part so far.
    Cut,
    /// Keep only the overlap.
    Intersect,
    /// A separate body (no boolean).
    New,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Transform {
    /// Position of the feature's origin, mm. Z is up (the build plate is Z = 0).
    pub position: [f64; 3],
    /// Rotation about X, then Y, then Z, degrees.
    pub rotation: [f64; 3],
    /// Flip across the feature's own YZ, XZ and XY planes, before rotating.
    #[serde(default)]
    pub mirror: [bool; 3],
}

/// Copies of a feature, all with the same op.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Pattern {
    /// `count` copies, each `spacing` mm on from the one before.
    Linear { count: u32, spacing: [f64; 3] },
    /// `count` copies around a vertical axis through `center` (XY), spread
    /// evenly over `angle` degrees (360 = full circle, no doubled copy).
    Circular { count: u32, center: [f64; 2], angle: f64 },
}

impl Pattern {
    pub const MAX: u32 = 200;

    pub fn validate(&self) -> Result<()> {
        let count = match self {
            Self::Linear { count, spacing } => {
                if !spacing.iter().all(|v| v.is_finite() && v.abs() <= MAX_MM) {
                    return Err(Error::Invalid("spacing must be a number within range".into()));
                }
                *count
            }
            Self::Circular { count, center, angle } => {
                if !center.iter().chain(std::iter::once(angle)).all(|v| v.is_finite()) {
                    return Err(Error::Invalid("the circle must be numbers".into()));
                }
                *count
            }
        };
        if (1..=Self::MAX).contains(&count) {
            Ok(())
        } else {
            Err(Error::Invalid(format!("a pattern has 1 to {} copies", Self::MAX)))
        }
    }
}

/// What a feature makes. Templates, holes and text join this enum as they land.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum FeatureKind {
    /// Box with one corner at the origin, sitting on the plate.
    Box { size: [f64; 3] },
    /// Cylinder standing on the plate, centred on the origin.
    Cylinder { radius: f64, height: f64, segments: u32 },
    /// Sphere centred on the origin.
    Sphere { radius: f64, segments: u32 },
    /// Cone (or frustum) standing on the plate, centred on the origin.
    /// A top radius of 0 makes a point.
    Cone { radius_bottom: f64, radius_top: f64, height: f64, segments: u32 },
    /// Ramp: rises along X from 0 to `size[2]`, `size[1]` deep. One corner at the origin.
    Wedge { size: [f64; 3] },
    /// Hollow cylinder (a spacer), centred on the origin.
    Tube { outer_radius: f64, inner_radius: f64, height: f64, segments: u32 },
    /// Screw hole drilled down (-Z) from the origin, which sits on the surface. `through` ignores
    /// `depth` and goes through everything below. Usually added with `Op::Cut`.
    Hole { diameter: f64, depth: f64, through: bool, head: HoleHead, segments: u32 },
    /// Raised (or, as a cut, engraved) lettering. Capitals are `size` mm tall, standing on the
    /// plate with the first line's baseline at y = 0, extruded `height` mm up.
    Text { text: String, size: f64, height: f64, font: TextFont, align: TextAlign },
    /// A ready-made part (box with lid, Gridfinity bin, bracket …).
    Template { part: Template },
    /// Push/pull: a flat outline (the face it was taken from) moved out along +Z by `distance`
    /// (added) or, when negative, into the part (cut). The transform puts it on the face.
    Extrude { profile: Vec<Vec<[f64; 2]>>, distance: f64 },
    /// An imported STL/3MF mesh (watertight), centred on the origin in XY and sitting on z = 0.
    /// `vertices` is base64 of little-endian f32 xyz, `triangles` base64 of u32 index triples.
    Mesh { source: String, vertices: String, triangles: String, scale: f64 },
    /// A solid edited directly by its faces, edges and corners (see `reshape`).
    Shape { solid: Poly },
}

/// What a hole has at its top (surface) end.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum HoleHead {
    #[default]
    Plain,
    /// Cone for flat-head screws; `angle` is the included angle (90° for metric).
    Countersink { diameter: f64, angle: f64 },
    /// Flat-bottomed pocket for socket-head screws.
    Counterbore { diameter: f64, depth: f64 },
    /// Hexagonal pocket for a captive nut, measured across the flats.
    NutTrap { across_flats: f64, depth: f64 },
}

impl FeatureKind {
    pub fn default_name(&self) -> &'static str {
        match self {
            Self::Box { .. } => "Box",
            Self::Cylinder { .. } => "Cylinder",
            Self::Sphere { .. } => "Sphere",
            Self::Cone { .. } => "Cone",
            Self::Wedge { .. } => "Wedge",
            Self::Tube { .. } => "Tube",
            Self::Hole { .. } => "Hole",
            Self::Text { .. } => "Text",
            Self::Template { part } => part.default_name(),
            Self::Mesh { .. } => "Imported mesh",
            Self::Shape { .. } => "Shape",
            Self::Extrude { distance, .. } if *distance < 0.0 => "Push",
            Self::Extrude { .. } => "Pull",
        }
    }

    pub fn validate(&self) -> Result<()> {
        let len = |what: &str, v: f64| {
            if !v.is_finite() || v <= 0.0 {
                Err(Error::Invalid(format!("{what} must be more than 0 mm")))
            } else if v > MAX_MM {
                Err(Error::Invalid(format!("{what} can be at most {MAX_MM} mm")))
            } else {
                Ok(())
            }
        };
        let segs = |s: u32| {
            if (3..=512).contains(&s) {
                Ok(())
            } else {
                Err(Error::Invalid("segments must be between 3 and 512".into()))
            }
        };
        match self {
            Self::Box { size } => {
                len("Width", size[0])?;
                len("Depth", size[1])?;
                len("Height", size[2])
            }
            Self::Cylinder { radius, height, segments } => {
                len("Radius", *radius)?;
                len("Height", *height)?;
                segs(*segments)
            }
            Self::Sphere { radius, segments } => {
                len("Radius", *radius)?;
                segs(*segments)
            }
            Self::Cone { radius_bottom, radius_top, height, segments } => {
                len("Bottom radius", *radius_bottom)?;
                if !radius_top.is_finite() || *radius_top < 0.0 || *radius_top > MAX_MM {
                    return Err(Error::Invalid("Top radius must be 0 mm or more".into()));
                }
                len("Height", *height)?;
                segs(*segments)
            }
            Self::Wedge { size } => {
                len("Length", size[0])?;
                len("Depth", size[1])?;
                len("Height", size[2])
            }
            Self::Tube { outer_radius, inner_radius, height, segments } => {
                len("Outer radius", *outer_radius)?;
                len("Inner radius", *inner_radius)?;
                if inner_radius >= outer_radius {
                    return Err(Error::Invalid("the hole must be smaller than the tube".into()));
                }
                len("Height", *height)?;
                segs(*segments)
            }
            Self::Template { part } => part.validate(),
            Self::Shape { solid } => solid.validate(),
            Self::Mesh { vertices, triangles, scale, .. } => {
                if !scale.is_finite() || !(0.01..=100.0).contains(scale) {
                    return Err(Error::Invalid("scale must be 1–10000 %".into()));
                }
                crate::io::decode_mesh(vertices, triangles).map(|_| ())
            }
            Self::Extrude { profile, distance } => {
                let points: usize = profile.iter().map(Vec::len).sum();
                if profile.is_empty() || profile.iter().any(|c| c.len() < 3) || points > 20_000 {
                    return Err(Error::Invalid("the face outline is empty or too detailed".into()));
                }
                if !profile.iter().flatten().flatten().all(|v| v.is_finite() && v.abs() <= MAX_MM) {
                    return Err(Error::Invalid("the face outline is out of range".into()));
                }
                if !distance.is_finite() || distance.abs() < 0.01 || distance.abs() > MAX_MM {
                    return Err(Error::Invalid("distance must be at least 0.01 mm either way".into()));
                }
                Ok(())
            }
            Self::Text { text, size, height, .. } => {
                if text.trim().is_empty() {
                    return Err(Error::Invalid("text can't be empty".into()));
                }
                if text.chars().count() > crate::text::MAX_CHARS {
                    return Err(Error::Invalid(format!("text can be at most {} characters", crate::text::MAX_CHARS)));
                }
                len("Letter height", *size)?;
                len("Height", *height)
            }
            Self::Hole { diameter, depth, head, segments, .. } => {
                len("Diameter", *diameter)?;
                len("Depth", *depth)?;
                segs(*segments)?;
                match *head {
                    HoleHead::Plain => Ok(()),
                    HoleHead::Countersink { diameter: d, angle } => {
                        len("Countersink diameter", d)?;
                        if d <= *diameter {
                            return Err(Error::Invalid("the countersink must be wider than the hole".into()));
                        }
                        if !(angle.is_finite() && (30.0..=150.0).contains(&angle)) {
                            return Err(Error::Invalid("countersink angle must be 30–150°".into()));
                        }
                        Ok(())
                    }
                    HoleHead::Counterbore { diameter: d, depth: h } => {
                        len("Counterbore diameter", d)?;
                        len("Counterbore depth", h)?;
                        if d <= *diameter {
                            return Err(Error::Invalid("the counterbore must be wider than the hole".into()));
                        }
                        Ok(())
                    }
                    HoleHead::NutTrap { across_flats, depth: h } => {
                        len("Nut width", across_flats)?;
                        len("Nut trap depth", h)?;
                        if across_flats <= *diameter {
                            return Err(Error::Invalid("the nut must be wider than the hole".into()));
                        }
                        Ok(())
                    }
                }
            }
        }
    }
}

impl Transform {
    pub fn validate(&self) -> Result<()> {
        if self.position.iter().chain(&self.rotation).all(|v| v.is_finite())
            && self.position.iter().all(|v| v.abs() <= MAX_MM)
        {
            Ok(())
        } else {
            Err(Error::Invalid("position and rotation must be numbers within range".into()))
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Feature {
    pub id: FeatureId,
    pub name: String,
    #[serde(default)]
    pub op: Op,
    /// Skipped when the part is built, but kept in the list.
    #[serde(default)]
    pub suppressed: bool,
    #[serde(default)]
    pub transform: Transform,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern: Option<Pattern>,
    pub kind: FeatureKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Document {
    pub format: u32,
    pub name: String,
    #[serde(default)]
    pub mode: Mode,
    pub features: Vec<Feature>,
    /// Next id to hand out. Ids are never reused within a document, so an
    /// edit recorded in the history always names the same feature.
    pub next_id: FeatureId,
}

impl Default for Document {
    fn default() -> Self {
        Self { format: FORMAT, name: "Untitled".into(), mode: Mode::Simple, features: Vec::new(), next_id: 1 }
    }
}

/// One change to a document. The UI sends these; `apply` returns the inverse.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Edit {
    /// Add a new feature (gets the next id). `index` defaults to the end.
    Add {
        kind: FeatureKind,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        op: Op,
        #[serde(default)]
        transform: Transform,
        #[serde(default)]
        index: Option<usize>,
    },
    /// Put back an exact feature (what undoing a removal does).
    Insert {
        feature: Feature,
        index: usize,
    },
    Remove {
        id: FeatureId,
    },
    SetKind {
        id: FeatureId,
        kind: FeatureKind,
    },
    /// Swaps a feature's kind for another type, keeping its place (a box becoming a shape).
    Convert {
        id: FeatureId,
        kind: FeatureKind,
    },
    SetTransform {
        id: FeatureId,
        transform: Transform,
    },
    Rename {
        id: FeatureId,
        name: String,
    },
    SetOp {
        id: FeatureId,
        op: Op,
    },
    SetSuppressed {
        id: FeatureId,
        suppressed: bool,
    },
    SetPattern {
        id: FeatureId,
        pattern: Option<Pattern>,
    },
    /// Move a feature to a new position in the list.
    Reorder {
        id: FeatureId,
        index: usize,
    },
    SetMode {
        mode: Mode,
    },
    SetName {
        name: String,
    },
}

/// What applying an edit did: the edit as it should be replayed (an `Add`
/// becomes the `Insert` of the feature it made, so redo keeps the same id),
/// and the edit that reverses it.
#[derive(Debug, Clone, PartialEq)]
pub struct Applied {
    pub forward: Edit,
    pub inverse: Edit,
}

impl Document {
    pub fn index_of(&self, id: FeatureId) -> Result<usize> {
        self.features.iter().position(|f| f.id == id).ok_or(Error::NoFeature(id))
    }

    pub fn feature(&self, id: FeatureId) -> Option<&Feature> {
        self.features.iter().find(|f| f.id == id)
    }

    fn feature_mut(&mut self, id: FeatureId) -> Result<&mut Feature> {
        self.features.iter_mut().find(|f| f.id == id).ok_or(Error::NoFeature(id))
    }

    /// Applies one edit. On error the document is unchanged.
    pub fn apply(&mut self, edit: Edit) -> Result<Applied> {
        match edit {
            Edit::Add { kind, name, op, transform, index } => {
                kind.validate()?;
                transform.validate()?;
                let index = index.unwrap_or(self.features.len()).min(self.features.len());
                let id = self.next_id;
                let name =
                    name.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| self.unique_name(kind.default_name()));
                let feature = Feature { id, name, op, suppressed: false, transform, pattern: None, kind };
                self.next_id += 1;
                self.features.insert(index, feature.clone());
                Ok(Applied { forward: Edit::Insert { feature, index }, inverse: Edit::Remove { id } })
            }
            Edit::Insert { feature, index } => {
                feature.kind.validate()?;
                feature.transform.validate()?;
                if self.feature(feature.id).is_some() {
                    return Err(Error::Invalid(format!("feature {} already exists", feature.id)));
                }
                let index = index.min(self.features.len());
                let id = feature.id;
                self.next_id = self.next_id.max(id + 1);
                self.features.insert(index, feature.clone());
                Ok(Applied { forward: Edit::Insert { feature, index }, inverse: Edit::Remove { id } })
            }
            Edit::Remove { id } => {
                let index = self.index_of(id)?;
                let feature = self.features.remove(index);
                Ok(Applied { forward: Edit::Remove { id }, inverse: Edit::Insert { feature, index } })
            }
            Edit::SetKind { id, kind } => {
                kind.validate()?;
                let f = self.feature_mut(id)?;
                if std::mem::discriminant(&f.kind) != std::mem::discriminant(&kind) {
                    return Err(Error::Invalid("a feature can't change type".into()));
                }
                let old = std::mem::replace(&mut f.kind, kind.clone());
                Ok(Applied { forward: Edit::SetKind { id, kind }, inverse: Edit::SetKind { id, kind: old } })
            }
            Edit::Convert { id, kind } => {
                kind.validate()?;
                let f = self.feature_mut(id)?;
                let old = std::mem::replace(&mut f.kind, kind.clone());
                Ok(Applied { forward: Edit::Convert { id, kind }, inverse: Edit::Convert { id, kind: old } })
            }
            Edit::SetTransform { id, transform } => {
                transform.validate()?;
                let f = self.feature_mut(id)?;
                let old = std::mem::replace(&mut f.transform, transform);
                Ok(Applied {
                    forward: Edit::SetTransform { id, transform },
                    inverse: Edit::SetTransform { id, transform: old },
                })
            }
            Edit::Rename { id, name } => {
                let name = name.trim().to_string();
                if name.is_empty() {
                    return Err(Error::Invalid("a name can't be empty".into()));
                }
                let f = self.feature_mut(id)?;
                let old = std::mem::replace(&mut f.name, name.clone());
                Ok(Applied { forward: Edit::Rename { id, name }, inverse: Edit::Rename { id, name: old } })
            }
            Edit::SetOp { id, op } => {
                let f = self.feature_mut(id)?;
                let old = std::mem::replace(&mut f.op, op);
                Ok(Applied { forward: Edit::SetOp { id, op }, inverse: Edit::SetOp { id, op: old } })
            }
            Edit::SetSuppressed { id, suppressed } => {
                let f = self.feature_mut(id)?;
                let old = std::mem::replace(&mut f.suppressed, suppressed);
                Ok(Applied {
                    forward: Edit::SetSuppressed { id, suppressed },
                    inverse: Edit::SetSuppressed { id, suppressed: old },
                })
            }
            Edit::SetPattern { id, pattern } => {
                if let Some(p) = &pattern {
                    p.validate()?;
                }
                let f = self.feature_mut(id)?;
                let old = std::mem::replace(&mut f.pattern, pattern.clone());
                Ok(Applied {
                    forward: Edit::SetPattern { id, pattern },
                    inverse: Edit::SetPattern { id, pattern: old },
                })
            }
            Edit::Reorder { id, index } => {
                let from = self.index_of(id)?;
                let f = self.features.remove(from);
                let to = index.min(self.features.len());
                self.features.insert(to, f);
                Ok(Applied { forward: Edit::Reorder { id, index: to }, inverse: Edit::Reorder { id, index: from } })
            }
            Edit::SetMode { mode } => {
                let old = std::mem::replace(&mut self.mode, mode);
                Ok(Applied { forward: Edit::SetMode { mode }, inverse: Edit::SetMode { mode: old } })
            }
            Edit::SetName { name } => {
                let name = name.trim().to_string();
                if name.is_empty() {
                    return Err(Error::Invalid("a name can't be empty".into()));
                }
                let old = std::mem::replace(&mut self.name, name.clone());
                Ok(Applied { forward: Edit::SetName { name }, inverse: Edit::SetName { name: old } })
            }
        }
    }

    /// "Box", "Box 2", "Box 3"… so new features are told apart in the list.
    fn unique_name(&self, base: &str) -> String {
        let taken = |n: &str| self.features.iter().any(|f| f.name == n);
        if !taken(base) {
            return base.to_string();
        }
        (2..).map(|i| format!("{base} {i}")).find(|n| !taken(n)).expect("unbounded")
    }

    pub fn to_json(&self) -> String {
        let shapes = self.features.iter().any(|f| matches!(f.kind, FeatureKind::Shape { .. }));
        let mut v = serde_json::to_value(self).expect("document always serialises");
        v["format"] = if shapes { FORMAT } else { 1 }.into();
        serde_json::to_string_pretty(&v).expect("document always serialises")
    }

    pub fn from_json(s: &str) -> Result<Self> {
        let v: serde_json::Value = serde_json::from_str(s).map_err(|e| Error::Parse(e.to_string()))?;
        let format = v.get("format").and_then(|f| f.as_u64()).unwrap_or(0) as u32;
        if format > FORMAT {
            return Err(Error::NewerFormat(format));
        }
        let mut doc: Document = serde_json::from_value(v).map_err(|e| Error::Parse(e.to_string()))?;
        doc.format = FORMAT;
        for f in &doc.features {
            f.kind.validate()?;
            f.transform.validate()?;
            if let Some(p) = &f.pattern {
                p.validate()?;
            }
        }
        let max = doc.features.iter().map(|f| f.id).max().unwrap_or(0);
        doc.next_id = doc.next_id.max(max + 1);
        Ok(doc)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn add_box(doc: &mut Document) -> FeatureId {
        let a = doc
            .apply(Edit::Add {
                kind: FeatureKind::Box { size: [20.0, 10.0, 5.0] },
                name: None,
                op: Op::Join,
                transform: Transform::default(),
                index: None,
            })
            .unwrap();
        match a.forward {
            Edit::Insert { feature, .. } => feature.id,
            _ => unreachable!(),
        }
    }

    #[test]
    fn every_edit_is_undone_by_its_inverse() {
        let mut doc = Document::default();
        let a = add_box(&mut doc);
        let b = add_box(&mut doc);
        let edits = vec![
            Edit::SetKind { id: a, kind: FeatureKind::Box { size: [1.0, 2.0, 3.0] } },
            Edit::SetTransform {
                id: b,
                transform: Transform {
                    position: [5.0, 0.0, 0.0],
                    rotation: [0.0, 0.0, 45.0],
                    mirror: [true, false, false],
                },
            },
            Edit::SetPattern { id: a, pattern: Some(Pattern::Linear { count: 3, spacing: [10.0, 0.0, 0.0] }) },
            Edit::Rename { id: a, name: "Base".into() },
            Edit::SetOp { id: b, op: Op::Cut },
            Edit::SetSuppressed { id: b, suppressed: true },
            Edit::Reorder { id: b, index: 0 },
            Edit::SetMode { mode: Mode::Advanced },
            Edit::SetName { name: "Tray".into() },
            Edit::Remove { id: a },
        ];
        for e in edits {
            let before = doc.clone();
            let applied = doc.apply(e.clone()).unwrap();
            assert_ne!(doc, before, "{e:?} changed nothing");
            doc.apply(applied.inverse).unwrap();
            // next_id may only grow; everything else is back.
            assert_eq!(doc, before, "{e:?} wasn't reversed");
            doc.apply(applied.forward).unwrap();
        }
    }

    #[test]
    fn names_are_made_unique_and_ids_never_reused() {
        let mut doc = Document::default();
        let a = add_box(&mut doc);
        let b = add_box(&mut doc);
        assert_eq!(doc.features[1].name, "Box 2");
        doc.apply(Edit::Remove { id: b }).unwrap();
        let c = add_box(&mut doc);
        assert!(c > b && b > a);
    }

    #[test]
    fn bad_values_are_refused_and_change_nothing() {
        let mut doc = Document::default();
        let a = add_box(&mut doc);
        let before = doc.clone();
        for bad in [0.0, -1.0, f64::NAN, f64::INFINITY, MAX_MM * 2.0] {
            assert!(doc.apply(Edit::SetKind { id: a, kind: FeatureKind::Box { size: [bad, 1.0, 1.0] } }).is_err());
        }
        assert!(doc.apply(Edit::SetKind { id: a, kind: FeatureKind::Sphere { radius: 1.0, segments: 16 } }).is_err());
        assert!(doc.apply(Edit::Rename { id: a, name: "  ".into() }).is_err());
        assert_eq!(doc.apply(Edit::Remove { id: 99 }), Err(Error::NoFeature(99)));
        assert_eq!(doc, before);
    }

    #[test]
    fn json_round_trips_and_refuses_newer_formats() {
        let mut doc = Document::default();
        add_box(&mut doc);
        doc.apply(Edit::Add {
            kind: FeatureKind::Cylinder { radius: 3.0, height: 10.0, segments: 48 },
            name: Some("Post".into()),
            op: Op::Cut,
            transform: Transform { position: [10.0, 5.0, 0.0], ..Default::default() },
            index: Some(0),
        })
        .unwrap();
        let json = doc.to_json();
        assert!(json.contains("\"type\": \"cylinder\""), "{json}");
        assert_eq!(Document::from_json(&json).unwrap(), doc);
        let newer = json.replace("\"format\": 1", "\"format\": 99");
        assert_eq!(Document::from_json(&newer), Err(Error::NewerFormat(99)));
        // Only a document with a shape in it needs this version of Shim.
        let solid = Poly::from_manifold(&crate::eval::solid(&doc.features[1].kind)).unwrap();
        doc.apply(Edit::Convert { id: doc.features[1].id, kind: FeatureKind::Shape { solid } }).unwrap();
        let json = doc.to_json();
        assert!(json.contains("\"format\": 2"), "{json}");
        assert_eq!(Document::from_json(&json).unwrap(), doc);
    }

    #[test]
    fn edits_read_the_json_the_ui_sends() {
        let e: Edit = serde_json::from_str(r#"{"type":"add","kind":{"type":"box","size":[1,2,3]}}"#).unwrap();
        assert!(matches!(e, Edit::Add { index: None, op: Op::Join, .. }));
        let e: Edit = serde_json::from_str(r#"{"type":"setSuppressed","id":3,"suppressed":true}"#).unwrap();
        assert_eq!(e, Edit::SetSuppressed { id: 3, suppressed: true });
    }
}
