//! Builds what the viewport shows from the feature list. Week 1: one mesh per
//! visible primitive, placed by its transform. From week 2 the evaluator runs
//! the features through Manifold in order (join, cut, intersect) on a worker
//! thread and caches each step, and this returns the resulting bodies.

use crate::document::{Document, FeatureId};
use crate::mesh::{feature_mesh, Mesh};

pub fn evaluate(doc: &Document) -> Vec<(FeatureId, Mesh)> {
    doc.features
        .iter()
        .filter(|f| !f.suppressed)
        .map(|f| {
            let mut m = feature_mesh(&f.kind);
            m.transform(&f.transform);
            (f.id, m)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{Edit, FeatureKind, Op, Transform};

    #[test]
    fn suppressed_features_are_skipped() {
        let mut doc = Document::default();
        for _ in 0..2 {
            doc.apply(Edit::Add {
                kind: FeatureKind::Box { size: [1.0, 1.0, 1.0] },
                name: None,
                op: Op::Join,
                transform: Transform::default(),
                index: None,
            })
            .unwrap();
        }
        let id = doc.features[0].id;
        doc.apply(Edit::SetSuppressed { id, suppressed: true }).unwrap();
        let parts = evaluate(&doc);
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].0, doc.features[1].id);
    }
}
