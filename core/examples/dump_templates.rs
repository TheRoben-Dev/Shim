//! Writes each template as an STL into the given folder, for eyeballing shapes.
use shim_core::templates::Template;

fn main() {
    let dir = std::env::args().nth(1).unwrap_or_else(|| ".".into());
    let parts = [
        (
            "boxlid",
            Template::BoxLid {
                size: [60.0, 40.0, 30.0],
                wall: 2.0,
                floor: 2.0,
                corner: 4.0,
                lid: 2.0,
                lip: 4.0,
                clearance: 0.3,
            },
        ),
        ("gfbin", Template::GridfinityBin { units_x: 2, units_y: 1, height_units: 3, wall: 1.2, stacking_lip: true }),
        ("gfbase", Template::GridfinityBaseplate { units_x: 2, units_y: 2 }),
        (
            "bracket",
            Template::Bracket { width: 20.0, leg_a: 40.0, leg_b: 40.0, thickness: 4.0, hole: 4.5, gusset: true },
        ),
        ("hook", Template::WallHook { width: 20.0, back: 40.0, reach: 30.0, tip: 12.0, thickness: 5.0, hole: 4.5 }),
        ("clip", Template::CableClip { cable: 6.0, width: 10.0, thickness: 2.0, hole: 3.6 }),
        ("fan", Template::FanMount { fan: 40, thickness: 3.0, hole: 3.4 }),
        ("stand", Template::Stand { width: 70.0, depth: 80.0, angle: 65.0, device: 12.0, thickness: 5.0, lip: 8.0 }),
    ];
    for (name, t) in parts {
        let gl = t.solid().to_meshgl64();
        let (np, v, tri) = (gl.num_prop(), gl.vert_properties(), gl.tri_verts());
        let mut s = String::from("solid t\n");
        for f in tri.chunks(3) {
            s += "facet normal 0 0 0\nouter loop\n";
            for &i in f {
                let i = i as usize * np;
                s += &format!("vertex {} {} {}\n", v[i], v[i + 1], v[i + 2]);
            }
            s += "endloop\nendfacet\n";
        }
        std::fs::write(format!("{dir}/{name}.stl"), s + "endsolid t\n").unwrap();
    }
}
