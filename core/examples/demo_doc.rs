//! Writes a demo Shim 3MF (box, holes, text, template) for checking the real app's rendering.
use shim_core::document::{Edit, FeatureKind, HoleHead, Op, Transform};
use shim_core::templates::Template;
use shim_core::text::{TextAlign, TextFont};
use shim_core::{eval::evaluate, io, Document};

fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| "demo.3mf".into());
    let mut d = Document::default();
    let mut add = |kind, op, p: [f64; 3]| {
        d.apply(Edit::Add {
            kind,
            name: None,
            op,
            transform: Transform { position: p, ..Default::default() },
            index: None,
        })
        .unwrap();
    };
    add(FeatureKind::Box { size: [60.0, 40.0, 8.0] }, Op::Join, [20.0, 70.0, 0.0]);
    let hole = |head| FeatureKind::Hole { diameter: 3.4, depth: 5.0, through: true, head, segments: 48 };
    add(hole(HoleHead::Counterbore { diameter: 6.1, depth: 3.2 }), Op::Cut, [28.0, 78.0, 8.0]);
    add(hole(HoleHead::Countersink { diameter: 6.6, angle: 90.0 }), Op::Cut, [72.0, 78.0, 8.0]);
    add(hole(HoleHead::NutTrap { across_flats: 5.8, depth: 2.6 }), Op::Cut, [28.0, 102.0, 8.0]);
    add(
        FeatureKind::Text {
            text: "SHIM".into(),
            size: 8.0,
            height: 1.0,
            font: TextFont::Sans,
            align: TextAlign::Center,
        },
        Op::Cut,
        [50.0, 86.0, 7.4],
    );
    add(
        FeatureKind::Template {
            part: Template::GridfinityBin { units_x: 1, units_y: 1, height_units: 3, wall: 1.2, stacking_lip: true },
        },
        Op::New,
        [110.0, 70.0, 0.0],
    );
    d.name = "demo".into();
    std::fs::write(&out, io::threemf(&evaluate(&d), "demo", Some(&d)).unwrap()).unwrap();
}
