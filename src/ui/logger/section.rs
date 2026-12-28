//! The plate and rule share one terminal row. Rasterizing them together leaves
//! the title as selectable terminal text. The transcript never sees graphics.
use base64::{Engine, engine::general_purpose::STANDARD};
use std::{env, fmt::Write};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SectionGraphics {
    #[default]
    Text,
    Kitty,
}

impl SectionGraphics {
    pub fn detect() -> Self {
        match env::var("SILANTUI_GRAPHICS").as_deref() {
            Ok("kitty") => return Self::Kitty,
            Ok("off") => return Self::Text,
            _ => {}
        }
        let term = env::var("TERM").unwrap_or_default();
        if env::var_os("TMUX").is_some() || term.starts_with("screen") || term.starts_with("tmux") {
            return Self::Text;
        }
        if matches!(term.as_str(), "xterm-kitty" | "xterm-ghostty")
            || matches!(env::var("TERM_PROGRAM").as_deref(), Ok("ghostty" | "kitty"))
        {
            Self::Kitty
        } else {
            Self::Text
        }
    }
}

const CELL: usize = 16;
// Box drawing strokes (│, ╶, ╴) run through the middle of the edge cells.
const HALF: usize = CELL / 2;
const HEIGHT: usize = 2 * CELL;
const TOP: f32 = 1.5;
const BASE: f32 = HEIGHT as f32 - TOP;
const RADIUS: f32 = 5.;
const STROKE: f32 = 1.4;
const COVERAGE: f32 = (STROKE + 1.) / 2.;

// The upper edge rolls into a diagonal, then flattens onto the baseline.
// Past the foot, both edges coincide and form a single horizontal stroke.
struct Plate {
    shoulder: f32,
    foot: f32,
}

impl Plate {
    fn new(width: usize) -> Self {
        // The diagonal runs 3 units right for every 4 down. Each fillet
        // extends its horizontal tangent by radius * tan(angle / 2).
        let foot = width as f32 - TOP;
        let shoulder = foot - (BASE - TOP) * 0.75 - RADIUS;
        Self { shoulder, foot }
    }

    fn distance(&self, x: f32, y: f32) -> f32 {
        if x < self.shoulder {
            let u = HALF as f32 + RADIUS - x;
            let v = TOP + RADIUS - y.min(HEIGHT as f32 - y);
            return u.max(0.).hypot(v.max(0.)) + u.max(v).min(0.) - RADIUS;
        }
        if x >= self.foot {
            return (y - BASE).abs();
        }

        // Project onto the diagonal to select the two tangent arcs.
        let a = (x - self.shoulder, y - TOP - RADIUS);
        let b = (x - self.foot, y - BASE + RADIUS);
        let upper = if 0.6 * a.0 + 0.8 * a.1 < 0. {
            a.0.hypot(a.1) - RADIUS
        } else if 0.6 * b.0 + 0.8 * b.1 > 0. {
            RADIUS - b.0.hypot(b.1)
        } else {
            0.8 * a.0 - 0.6 * a.1 - RADIUS
        };
        upper.max(y - BASE)
    }

    fn pixel(&self, x: f32, y: f32) -> [u8; 4] {
        let d = self.distance(x, y);
        if d >= COVERAGE {
            return [0; 4];
        }
        let light = 1. - y / HEIGHT as f32;
        let rim = (d + COVERAGE).clamp(0., 1.);
        let tint = ((self.foot - x) / (3 * CELL) as f32).clamp(0., 1.);
        let mut rgba = [0; 4];
        for i in 0..3 {
            let body = [18., 42., 51.][i] + light * [6., 12., 14.][i];
            let line = [71., 86., 107.][i] + tint * [4., 52., 33.][i];
            rgba[i] = (body + rim * (line - body)).round() as u8;
        }
        rgba[3] = (255. * (COVERAGE - d).min(1.)).round() as u8;
        rgba
    }
}

fn raster(width: usize, tab_width: usize) -> Vec<u8> {
    let end = width - HALF;
    let tab_width = tab_width.min(end);
    let plate = Plate::new(tab_width);
    let mut pixels = Vec::with_capacity(width * HEIGHT * 4);
    for row in 0..HEIGHT {
        for col in 0..tab_width {
            pixels.extend(plate.pixel(col as f32 + 0.5, row as f32 + 0.5));
        }
        let rule = plate.pixel(tab_width as f32 + 0.5, row as f32 + 0.5);
        pixels.extend(rule.into_iter().cycle().take(4 * (end - tab_width)));
        pixels.extend([0; 4 * HALF]);
    }
    pixels
}

pub(super) fn backplate(cols: usize, tab_cols: usize) -> String {
    let width = cols * CELL;
    let data = STANDARD.encode(miniz_oxide::deflate::compress_to_vec_zlib(
        &raster(width, tab_cols * CELL),
        3,
    ));
    // Place behind the title on the current row without advancing the cursor.
    let mut out = format!("\x1b_Ga=T,f=32,o=z,s={width},v={HEIGHT},c={cols},r=1,z=-1,C=1,q=2,");
    let mut chunks = data.as_bytes().chunks(4096).peekable();
    while let Some(bytes) = chunks.next() {
        let more = chunks.peek().is_some();
        write!(
            out,
            "m={};{}\x1b\\",
            u8::from(more),
            std::str::from_utf8(bytes).unwrap()
        )
        .unwrap();
        if more {
            out.push_str("\x1b_G");
        }
    }
    out
}
