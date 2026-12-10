//! Text as 2D outlines, from fonts bundled in the binary (no system font lookups, so a
//! document looks the same on every machine).

use serde::{Deserialize, Serialize};
use ttf_parser::{Face, OutlineBuilder};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum TextFont {
    /// Inter Bold: clean, sturdy strokes that print well small.
    #[default]
    Sans,
    /// JetBrains Mono Bold: even widths, for labels and numbers.
    Mono,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum TextAlign {
    Left,
    #[default]
    Center,
    Right,
}

static SANS: &[u8] = include_bytes!("../fonts/Inter-Bold.otf");
static MONO: &[u8] = include_bytes!("../fonts/JetBrainsMono-Bold.ttf");

/// Longest text accepted, in characters.
pub const MAX_CHARS: usize = 200;

/// Curves are split into this many straight pieces.
const CURVE_STEPS: usize = 8;

struct Pen {
    contours: Vec<Vec<[f64; 2]>>,
    at: [f64; 2],
    scale: f64,
    offset: [f64; 2],
}

impl Pen {
    fn pt(&self, x: f32, y: f32) -> [f64; 2] {
        [self.offset[0] + f64::from(x) * self.scale, self.offset[1] + f64::from(y) * self.scale]
    }
    fn push(&mut self, p: [f64; 2]) {
        if let Some(c) = self.contours.last_mut() {
            c.push(p);
        }
        self.at = p;
    }
}

impl OutlineBuilder for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.contours.push(Vec::new());
        let p = self.pt(x, y);
        self.push(p);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let p = self.pt(x, y);
        self.push(p);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (a, b, c) = (self.at, self.pt(x1, y1), self.pt(x, y));
        for i in 1..=CURVE_STEPS {
            let t = i as f64 / CURVE_STEPS as f64;
            let u = 1.0 - t;
            self.push([
                u * u * a[0] + 2.0 * u * t * b[0] + t * t * c[0],
                u * u * a[1] + 2.0 * u * t * b[1] + t * t * c[1],
            ]);
        }
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (a, b, c, d) = (self.at, self.pt(x1, y1), self.pt(x2, y2), self.pt(x, y));
        for i in 1..=CURVE_STEPS {
            let t = i as f64 / CURVE_STEPS as f64;
            let u = 1.0 - t;
            let (w0, w1, w2, w3) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
            self.push([
                w0 * a[0] + w1 * b[0] + w2 * c[0] + w3 * d[0],
                w0 * a[1] + w1 * b[1] + w2 * c[1] + w3 * d[1],
            ]);
        }
    }
    fn close(&mut self) {
        if let Some(c) = self.contours.last_mut() {
            if c.len() > 1 && c.first() == c.last() {
                c.pop();
            }
        }
    }
}

/// Outlines of `text` with capitals `size` mm tall. The first line's baseline is y = 0; lines
/// stack downwards; `align` places each line left of, around or right of x = 0. Fill non-zero.
pub fn outline(text: &str, font: TextFont, size: f64, align: TextAlign) -> Vec<Vec<[f64; 2]>> {
    let face = Face::parse(match font {
        TextFont::Sans => SANS,
        TextFont::Mono => MONO,
    }, 0)
    .expect("bundled font parses");
    let cap = face.capital_height().filter(|h| *h > 0).map_or(f64::from(face.units_per_em()) * 0.7, f64::from);
    let scale = size / cap;
    let line_gap = f64::from(face.height() + face.line_gap()) * scale;
    let mut pen = Pen { contours: Vec::new(), at: [0.0; 2], scale, offset: [0.0; 2] };
    for (row, line) in text.lines().enumerate() {
        let glyphs: Vec<_> = line.chars().map(|c| face.glyph_index(c).or_else(|| face.glyph_index('?'))).collect();
        let advance = |g: Option<ttf_parser::GlyphId>| g.and_then(|g| face.glyph_hor_advance(g)).map_or(0.0, f64::from);
        let width: f64 = glyphs.iter().map(|g| advance(*g)).sum::<f64>() * scale;
        let mut x = match align {
            TextAlign::Left => 0.0,
            TextAlign::Center => -width / 2.0,
            TextAlign::Right => -width,
        };
        let y = -(row as f64) * line_gap;
        for g in glyphs {
            if let Some(id) = g {
                pen.offset = [x, y];
                face.outline_glyph(id, &mut pen);
            }
            x += advance(g) * scale;
        }
    }
    pen.contours.retain(|c| c.len() >= 3);
    pen.contours
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(c: &[Vec<[f64; 2]>]) -> ([f64; 2], [f64; 2]) {
        let mut lo = [f64::MAX; 2];
        let mut hi = [f64::MIN; 2];
        for p in c.iter().flatten() {
            for i in 0..2 {
                lo[i] = lo[i].min(p[i]);
                hi[i] = hi[i].max(p[i]);
            }
        }
        (lo, hi)
    }

    #[test]
    fn capitals_are_size_tall_and_centred() {
        for font in [TextFont::Sans, TextFont::Mono] {
            let c = outline("HI", font, 10.0, TextAlign::Center);
            let (lo, hi) = bounds(&c);
            assert!((lo[1]).abs() < 0.05 && (hi[1] - 10.0).abs() < 0.1, "{font:?} {lo:?} {hi:?}");
            assert!((lo[0] + hi[0]).abs() < 1.5, "{font:?} roughly centred: {lo:?} {hi:?}");
        }
    }

    #[test]
    fn lines_stack_down_and_blank_text_is_empty() {
        let (lo, _) = bounds(&outline("A\nB", TextFont::Sans, 10.0, TextAlign::Left));
        assert!(lo[1] < -10.0);
        assert!(outline("   ", TextFont::Sans, 10.0, TextAlign::Left).is_empty());
    }
}
