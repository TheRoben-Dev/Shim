//! Undo history. Each step is a group of edits applied together (one user
//! action), stored as the edits to replay and the edits that reverse them.
//!
//! Dragging a field sends many edits; those that share a merge key fold into
//! one step until the UI calls [`Session::seal`] (on release or blur), so one
//! drag is one undo.

use serde::Serialize;

use crate::document::{Document, Edit};
use crate::Result;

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
            // Keep the oldest inverse (back to before the drag), replace the
            // replay with the newest values: setters are idempotent.
            top.forward = forward;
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
        self.revision += 1;
        Ok(())
    }

    /// Ends the current drag: the next edit starts a new undo step.
    pub fn seal(&mut self) {
        self.open = false;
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
}
