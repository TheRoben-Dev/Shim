//! Undo history. Each step is a group of edits applied together (one user
//! action), stored as the edits to replay and the edits that reverse them.
//!
//! Dragging a field sends many edits; those that share a merge key fold into
//! one step until the UI calls [`Session::seal`] (on release or blur), so one
//! drag is one undo.

use serde::Serialize;

use crate::document::{Document, Edit, Feature, FeatureId, FeatureKind, Op, Transform};
use crate::poly::Poly;
use crate::reshape::{follow, reshape, ShapeOp};
use crate::{Error, Result};

/// Steps kept. Edits are small (a feature at most), so this is cheap.
pub const DEFAULT_LIMIT: usize = 500;

#[derive(Debug, Clone)]
struct Step {
    label: String,
    forward: Vec<Edit>,
    /// Already in the order to apply (last edit's inverse first).
    inverse: Vec<Edit>,
    merge_key: Option<String>,
    /// Identifies the document state this step leaves behind, for "unsaved changes".
    seq: u64,
}

#[derive(Debug, Clone)]
pub struct Session {
    pub doc: Document,
    undo: Vec<Step>,
    redo: Vec<Step>,
    limit: usize,
    /// Whether the top undo step may still absorb edits with its merge key.
    open: bool,
    next_seq: u64,
    /// `seq` of the state last saved (0 = the state the session started in).
    saved_seq: u64,
    revision: u64,
    /// The direct edit being dragged: its merge key and the features as they were before.
    gesture: Option<(String, Vec<Feature>)>,
}

/// What the UI needs after every change.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DocState {
    pub doc: Document,
    pub can_undo: bool,
    pub can_redo: bool,
    pub undo_label: Option<String>,
    pub redo_label: Option<String>,
    pub dirty: bool,
    /// Bumped on every change: the viewport rebuilds meshes when it moves.
    pub revision: u64,
}

impl Default for Session {
    fn default() -> Self {
        Self::new(Document::default())
    }
}

impl Session {
    pub fn new(doc: Document) -> Self {
        Self {
            doc,
            undo: Vec::new(),
            redo: Vec::new(),
            limit: DEFAULT_LIMIT,
            open: false,
            next_seq: 1,
            saved_seq: 0,
            revision: 0,
            gesture: None,
        }
    }

    pub fn with_limit(mut self, limit: usize) -> Self {
        self.limit = limit.max(1);
        self
    }

    fn current_seq(&self) -> u64 {
        self.undo.last().map_or(0, |s| s.seq)
    }

    /// Applies a group of edits as one step. All or nothing: if any edit
    /// fails, the ones before it are reversed and the error returned.
    pub fn apply(&mut self, label: &str, edits: Vec<Edit>, merge_key: Option<&str>) -> Result<()> {
        if edits.is_empty() {
            return Ok(());
        }
        let mut forward = Vec::with_capacity(edits.len());
        let mut inverse = Vec::with_capacity(edits.len());
        for e in edits {
            match self.doc.apply(e) {
                Ok(a) => {
                    forward.push(a.forward);
                    inverse.push(a.inverse);
                }
                Err(err) => {
                    for inv in inverse.into_iter().rev() {
                        self.doc.apply(inv).expect("an inverse always applies");
                    }
                    return Err(err);
                }
            }
        }
        inverse.reverse();
        self.redo.clear();
        let seq = self.next_seq;
        self.next_seq += 1;

        let merges = merge_key.is_some()
            && self.open
            && self.undo.last().is_some_and(|top| top.merge_key.as_deref() == merge_key);
        if merges {
            let top = self.undo.last_mut().expect("checked");
            // Replay everything, keeping only the newest value of each setting;
            // undo everything, keeping only the oldest.
            top.forward.extend(forward);
            keep_last(&mut top.forward);
            inverse.append(&mut top.inverse);
            keep_last(&mut inverse);
            top.inverse = inverse;
            top.seq = seq;
            top.label = label.to_string();
        } else {
            self.undo.push(Step {
                label: label.to_string(),
                forward,
                inverse,
                merge_key: merge_key.map(String::from),
                seq,
            });
            if self.undo.len() > self.limit {
                self.undo.remove(0);
            }
        }
        self.open = merge_key.is_some();
        if self.gesture.as_ref().is_some_and(|g| Some(g.0.as_str()) != merge_key) {
            self.gesture = None;
        }
        self.revision += 1;
        Ok(())
    }

    /// Edits a feature's faces, edges or corners. Calls that share a merge key are one drag: each
    /// starts again from the document as it was when the drag began, so `op` is always the total.
    /// Holes and text on the feature's surface go with it.
    pub fn reshape(&mut self, label: &str, id: FeatureId, op: &ShapeOp, merge_key: Option<&str>) -> Result<()> {
        let start = match (&self.gesture, merge_key) {
            (Some((key, all)), Some(k)) if self.open && key == k => all.clone(),
            _ => self.doc.features.clone(),
        };
        let base = start.iter().find(|f| f.id == id).ok_or(Error::NoFeature(id))?;
        let (kind, transform) = reshape(base, op)?;
        let mut edits = vec![Edit::Convert { id, kind: kind.clone() }, Edit::SetTransform { id, transform }];
        if matches!(base.op, Op::Join | Op::New) {
            let after = Feature { kind, transform, ..base.clone() };
            edits.extend(
                start.iter().filter_map(|f| Some(Edit::SetTransform { id: f.id, transform: follow(f, base, &after)? })),
            );
        }
        self.apply(label, edits, merge_key)?;
        self.gesture = merge_key.map(|k| (k.to_string(), start));
        Ok(())
    }

    /// Bakes everything visible into one editable shape per body, holes included, so the edges
    /// where features meet can be edited too. Hidden features stay in the list.
    pub fn merge_all(&mut self) -> Result<()> {
        let mut edits: Vec<Edit> =
            self.doc.features.iter().filter(|f| !f.suppressed).map(|f| Edit::Remove { id: f.id }).collect();
        let solids = crate::eval::solids(&self.doc);
        if solids.is_empty() {
            return Err(Error::Invalid("there is nothing to merge yet".into()));
        }
        for (index, s) in solids.iter().enumerate() {
            edits.push(Edit::Add {
                kind: FeatureKind::Shape { solid: Poly::from_manifold(s)? },
                name: Some(if index == 0 { "Merged".into() } else { format!("Merged {}", index + 1) }),
                op: if index == 0 { Op::Join } else { Op::New },
                transform: Transform::default(),
                index: Some(index),
            });
        }
        self.apply("Merge into one shape", edits, None)
    }

    /// Ends the current drag: the next edit starts a new undo step.
    pub fn seal(&mut self) {
        self.open = false;
        self.gesture = None;
    }

    pub fn undo(&mut self) -> bool {
        self.open = false;
        let Some(step) = self.undo.pop() else { return false };
        for e in &step.inverse {
            self.doc.apply(e.clone()).expect("history matches the document");
        }
        self.redo.push(step);
        self.revision += 1;
        true
    }

    pub fn redo(&mut self) -> bool {
        self.open = false;
        let Some(step) = self.redo.pop() else { return false };
        for e in &step.forward {
            self.doc.apply(e.clone()).expect("history matches the document");
        }
        self.undo.push(step);
        self.revision += 1;
        true
    }

    pub fn mark_saved(&mut self) {
        self.saved_seq = self.current_seq();
    }

    pub fn dirty(&self) -> bool {
        self.current_seq() != self.saved_seq
    }

    pub fn state(&self) -> DocState {
        DocState {
            doc: self.doc.clone(),
            can_undo: !self.undo.is_empty(),
            can_redo: !self.redo.is_empty(),
            undo_label: self.undo.last().map(|s| s.label.clone()),
            redo_label: self.redo.last().map(|s| s.label.clone()),
            dirty: self.dirty(),
            revision: self.revision,
        }
    }
}

/// Drops settings that a later edit in the list sets again.
fn keep_last(edits: &mut Vec<Edit>) {
    let what = |e: &Edit| match e {
        Edit::SetKind { id, .. } | Edit::Convert { id, .. } => Some((0, *id)),
        Edit::SetTransform { id, .. } => Some((1, *id)),
        Edit::Rename { id, .. } => Some((2, *id)),
        Edit::SetOp { id, .. } => Some((3, *id)),
        Edit::SetSuppressed { id, .. } => Some((4, *id)),
        Edit::SetPattern { id, .. } => Some((5, *id)),
        Edit::SetMode { .. } => Some((6, 0)),
        Edit::SetName { .. } => Some((7, 0)),
        // These change which features there are: everything around them stays.
        Edit::Add { .. } | Edit::Insert { .. } | Edit::Remove { .. } | Edit::Reorder { .. } => None,
    };
    let mut set = std::collections::HashSet::new();
    let mut kept: Vec<Edit> = Vec::with_capacity(edits.len());
    for e in edits.drain(..).rev() {
        match what(&e) {
            Some(k) if !set.insert(k) => {}
            Some(_) => kept.push(e),
            None => {
                set.clear();
                kept.push(e);
            }
        }
    }
    kept.reverse();
    *edits = kept;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{FeatureKind, Op, Transform};

    fn add_box() -> Edit {
        Edit::Add {
            kind: FeatureKind::Box { size: [20.0, 20.0, 10.0] },
            name: None,
            op: Op::Join,
            transform: Transform::default(),
            index: None,
        }
    }

    fn width(s: &Session) -> f64 {
        match s.doc.features[0].kind {
            FeatureKind::Box { size } => size[0],
            _ => unreachable!(),
        }
    }

    #[test]
    fn undo_and_redo_walk_the_same_states() {
        let mut s = Session::default();
        let empty = s.doc.clone();
        s.apply("Add box", vec![add_box()], None).unwrap();
        let one = s.doc.clone();
        let id = one.features[0].id;
        s.apply("Width", vec![Edit::SetKind { id, kind: FeatureKind::Box { size: [40.0, 20.0, 10.0] } }], None)
            .unwrap();
        let two = s.doc.clone();

        assert!(s.undo());
        assert_eq!(s.doc, one);
        assert!(s.undo());
        assert_eq!(s.doc.features, empty.features);
        assert!(!s.undo());
        assert!(s.redo());
        assert_eq!(s.doc, one, "redo keeps the feature's id");
        assert!(s.redo());
        assert_eq!(s.doc, two);
        assert!(!s.redo());
    }

    #[test]
    fn a_drag_is_one_step_until_sealed() {
        let mut s = Session::default();
        s.apply("Add box", vec![add_box()], None).unwrap();
        let id = s.doc.features[0].id;
        for w in [21.0, 25.0, 30.0] {
            let e = Edit::SetKind { id, kind: FeatureKind::Box { size: [w, 20.0, 10.0] } };
            s.apply("Width", vec![e], Some("1:width")).unwrap();
        }
        s.seal();
        let e = Edit::SetKind { id, kind: FeatureKind::Box { size: [50.0, 20.0, 10.0] } };
        s.apply("Width", vec![e], Some("1:width")).unwrap();

        assert_eq!(width(&s), 50.0);
        s.undo();
        assert_eq!(width(&s), 30.0, "the sealed drag is its own step");
        s.undo();
        assert_eq!(width(&s), 20.0, "the whole first drag undoes at once");
        s.redo();
        assert_eq!(width(&s), 30.0, "redo replays the drag's last value");
    }

    #[test]
    fn different_keys_never_merge() {
        let mut s = Session::default();
        s.apply("Add box", vec![add_box()], None).unwrap();
        let id = s.doc.features[0].id;
        s.apply("W", vec![Edit::SetKind { id, kind: FeatureKind::Box { size: [30.0, 20.0, 10.0] } }], Some("w"))
            .unwrap();
        s.apply("D", vec![Edit::SetKind { id, kind: FeatureKind::Box { size: [30.0, 30.0, 10.0] } }], Some("d"))
            .unwrap();
        s.undo();
        assert_eq!(s.state().undo_label.as_deref(), Some("W"));
    }

    #[test]
    fn a_failing_group_changes_nothing() {
        let mut s = Session::default();
        s.apply("Add box", vec![add_box()], None).unwrap();
        let before = s.doc.clone();
        let id = before.features[0].id;
        let err = s.apply("Bad", vec![Edit::Rename { id, name: "Ok".into() }, Edit::Remove { id: 999 }], None);
        assert!(err.is_err());
        assert_eq!(s.doc, before);
        assert_eq!(s.state().undo_label.as_deref(), Some("Add box"));
    }

    #[test]
    fn new_edits_clear_redo() {
        let mut s = Session::default();
        s.apply("A", vec![add_box()], None).unwrap();
        s.undo();
        assert!(s.state().can_redo);
        s.apply("B", vec![add_box()], None).unwrap();
        assert!(!s.state().can_redo);
    }

    #[test]
    fn dirty_follows_the_saved_state() {
        let mut s = Session::default();
        assert!(!s.dirty());
        s.apply("A", vec![add_box()], None).unwrap();
        assert!(s.dirty());
        s.mark_saved();
        assert!(!s.dirty());
        s.undo();
        assert!(s.dirty());
        s.redo();
        assert!(!s.dirty(), "back at the saved state");
    }

    #[test]
    fn history_is_capped() {
        let mut s = Session::default().with_limit(3);
        for _ in 0..5 {
            s.apply("A", vec![add_box()], None).unwrap();
        }
        let mut n = 0;
        while s.undo() {
            n += 1;
        }
        assert_eq!(n, 3);
        assert_eq!(s.doc.features.len(), 2);
    }

    #[test]
    fn a_drag_that_adds_a_feature_can_be_redone() {
        // Push/pull adds the feature on its first step, then changes its distance and op.
        let mut s = Session::default();
        let square = vec![vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]]];
        let kind = |distance| FeatureKind::Extrude { profile: square.clone(), distance };
        let add = Edit::Add { kind: kind(1.0), name: None, op: Op::Join, transform: Transform::default(), index: None };
        s.apply("Pull", vec![add], Some("p")).unwrap();
        let id = s.doc.features[0].id;
        s.apply("Pull", vec![Edit::SetKind { id, kind: kind(2.0) }], Some("p")).unwrap();
        s.apply("Push", vec![Edit::SetKind { id, kind: kind(-3.0) }, Edit::SetOp { id, op: Op::Cut }], Some("p"))
            .unwrap();
        s.seal();
        let made = s.doc.clone();
        s.undo();
        assert!(s.doc.features.is_empty());
        assert!(s.redo());
        assert_eq!(s.doc, made);
        // A later drag that crosses zero puts the op back too.
        s.apply("Pull", vec![Edit::SetKind { id, kind: kind(-1.0) }], Some("q")).unwrap();
        s.apply("Pull", vec![Edit::SetKind { id, kind: kind(1.0) }, Edit::SetOp { id, op: Op::Join }], Some("q"))
            .unwrap();
        s.undo();
        assert_eq!(s.doc, made);
    }

    #[test]
    fn a_direct_edit_drag_starts_from_the_same_shape_every_step() {
        let mut s = Session::default();
        s.apply("Add box", vec![add_box()], None).unwrap();
        let before = s.doc.clone();
        let id = before.features[0].id;
        let v = crate::reshape::topology(&before.features[0]).unwrap().verts;
        let corner = v.iter().position(|v| *v == [20.0, 20.0, 10.0]).unwrap() as u32;
        let up = |d: f64| ShapeOp::Transform {
            verts: vec![corner],
            matrix: [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, d],
        };
        for d in [1.0, 4.0, 2.0] {
            s.reshape("Move corner", id, &up(d), Some("g1")).unwrap();
        }
        // A step that can't be built leaves the last good one, and the drag goes on.
        assert!(s.reshape("Move corner", id, &up(f64::NAN), Some("g1")).is_err());
        s.reshape("Move corner", id, &up(3.0), Some("g1")).unwrap();
        let z = |s: &Session| crate::reshape::topology(&s.doc.features[0]).unwrap().verts[corner as usize][2];
        assert_eq!(z(&s), 13.0);
        s.seal();
        s.reshape("Move corner", id, &up(1.0), Some("g1")).unwrap();
        assert_eq!(z(&s), 14.0, "after the drag ends the next one adds to it");
        s.undo();
        s.undo();
        assert_eq!(s.doc, before);
        s.redo();
        assert_eq!(z(&s), 13.0);
    }

    #[test]
    fn holes_follow_the_surface_they_were_drilled_in() {
        let mut s = Session::default();
        s.apply("Add box", vec![add_box()], None).unwrap();
        let (_, hi) = crate::eval::feature_bounds(&s.doc, s.doc.features[0].id).unwrap();
        let id = s.doc.features[0].id;
        let hole = |z: f64| Edit::Add {
            kind: FeatureKind::Hole {
                diameter: 2.0,
                depth: 2.0,
                through: false,
                head: crate::document::HoleHead::Plain,
                segments: 24,
            },
            name: None,
            op: Op::Cut,
            transform: Transform { position: [hi[0] / 2.0, hi[1] / 2.0, z], ..Default::default() },
            index: None,
        };
        // One in the top face, one that starts inside the box and has nothing to follow.
        s.apply("Add holes", vec![hole(hi[2]), hole(hi[2] / 2.0)], None).unwrap();
        let before = s.doc.clone();
        let z = |s: &Session, i: usize| s.doc.features[i].transform.position[2];
        let top = crate::reshape::topology(&s.doc.features[0]).unwrap();
        let top = top.faces.iter().position(|f| f.normal[2] > 0.9).unwrap();
        for d in [2.0, 9.0, 4.0] {
            let op = ShapeOp::Offset { faces: vec![top], distance: d };
            s.reshape("Move face", id, &op, Some("g")).unwrap();
            assert!((z(&s, 1) - hi[2] - d).abs() < 1e-6);
            assert!((z(&s, 2) - hi[2] / 2.0).abs() < 1e-9);
        }
        s.undo();
        assert_eq!(s.doc, before);
        s.redo();
        assert!((z(&s, 1) - hi[2] - 4.0).abs() < 1e-6);
    }

    #[test]
    fn merging_bakes_holes_and_undoes_in_one_step() {
        let mut s = Session::default();
        s.apply("Add box", vec![add_box()], None).unwrap();
        let cyl = Edit::Add {
            kind: FeatureKind::Cylinder { radius: 4.0, height: 30.0, segments: 32 },
            name: None,
            op: Op::Cut,
            transform: Transform { position: [10.0, 10.0, -5.0], ..Default::default() },
            index: None,
        };
        s.apply("Add hole", vec![cyl], None).unwrap();
        let (before, volume) = (s.doc.clone(), crate::eval::volume(&s.doc));
        s.merge_all().unwrap();
        assert_eq!(s.doc.features.len(), 1);
        assert_eq!(crate::reshape::topology(&s.doc.features[0]).unwrap().faces.len(), 6 + 32);
        assert!((crate::eval::volume(&s.doc) - volume).abs() < 0.01);
        s.undo();
        assert_eq!(s.doc.features, before.features);
    }
}
