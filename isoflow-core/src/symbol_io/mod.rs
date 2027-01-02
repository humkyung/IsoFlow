//! Symbols of ISOGEN symbol files: fixed-column ASCII (records 501 and 502) in and out, the same records of an IDF in.
//! What is read becomes drawings of a symbol set (`symbol_catalog`), so there is one format inside. Nothing is guessed
//! without a word: what the files say and a set cannot hold is reported with its line, column and slot.
//!
//! No public description of the files was at hand. The columns and actions were taken from open samples and are written
//! down in the README; an action that they do not explain is refused instead of drawn as a line.
mod export;
mod import;
mod records;
pub use export::export;
pub use import::{import, Options};
pub use records::Format;

use crate::symbol_catalog::{Definition, Figure, Fill};
use serde_json::{json, Value};

/// Where something stands in the file, each counted from 1. `slot` is one of the four triplets of a 502, 0 for a 501.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Place {
    pub line: usize,
    pub column: usize,
    pub slot: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Severity {
    /// Worth knowing; the symbol looks the same.
    Note,
    /// The symbol comes out different.
    Loss,
    /// The symbol cannot be used.
    Error,
}
#[derive(Debug, Clone)]
pub(crate) struct Problem {
    pub code: &'static str,
    pub severity: Severity,
    pub at: Place,
    /// What stands there, or what it has to do with.
    pub text: String,
}
impl Problem {
    pub fn new(code: &'static str, severity: Severity, at: Place, text: impl Into<String>) -> Self {
        Problem {
            code,
            severity,
            at,
            text: text.into(),
        }
    }
    pub fn json(&self) -> Value {
        let severity = match self.severity {
            Severity::Note => "note",
            Severity::Loss => "loss",
            Severity::Error => "error",
        };
        json!({"code": self.code, "severity": severity, "line": self.at.line, "column": self.at.column, "slot": self.at.slot, "text": self.text})
    }
}
pub(crate) type Pt = [f64; 2];
/// Lays one end of a symbol over another.
pub(crate) type Turn = fn(Pt) -> Pt;
/// Units of a file this program writes. Everything that is read is put on the same grid, so that it can go out again as it is.
pub(crate) const UNITS_PER_MM: f64 = 100.;
/// An end that lies this far off the axis, in millimetres, is a slip of the draughtsman and not a part with an offset.
pub(crate) const OFF_AXIS: f64 = 0.15;

pub(crate) fn round(v: f64) -> f64 {
    // No minus zero, which would be written as one.
    (v * UNITS_PER_MM).round() / UNITS_PER_MM + 0.
}
/// How a leg that is drawn towards the corner comes to lie on the second leg of an angle, or the others of a tee.
pub(crate) const TO_LEAVE: Turn = |p| [-p[0], -p[1]];
pub(crate) const TO_UP: Turn = |p| [p[1], -p[0]];

/// Whether a shape would hide strokes that were drawn before it if it was filled. The files know lines only and show both;
/// paper under a shape is right where it only keeps other pipes from showing through.
pub(crate) fn hides(shape: &[Pt], earlier: &[Vec<Pt>]) -> bool {
    // An open line is filled up to the way back to its beginning.
    let shape: Vec<Pt> = shape.iter().chain(shape.first()).copied().collect();
    let inside = |p: Pt| {
        let mut odd = false;
        for w in shape.windows(2) {
            let (a, b) = (w[0], w[1]);
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let l = dx * dx + dy * dy;
            let t = if l == 0. {
                0.
            } else {
                (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l).clamp(0., 1.)
            };
            // On the edge itself the line of the shape covers it anyway.
            if (a[0] + t * dx - p[0]).hypot(a[1] + t * dy - p[1]) < 0.05 {
                return false;
            }
            if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (p[1] - a[1]) / dy * dx {
                odd = !odd
            }
        }
        odd
    };
    earlier.iter().flat_map(|s| s.windows(2)).any(|w| {
        (1..8).any(|i| {
            let t = i as f64 / 8.;
            inside([
                w[0][0] + (w[1][0] - w[0][0]) * t,
                w[0][1] + (w[1][1] - w[0][1]) * t,
            ])
        })
    })
}
/// The strokes of a drawing as the files can hold them. None for letters.
pub(crate) fn strokes(d: &Definition) -> Vec<Option<(Vec<Pt>, Fill)>> {
    d.shapes
        .iter()
        .map(|s| match &s.figure {
            Figure::Path { points, fill } => Some((points.clone(), *fill)),
            Figure::Circle {
                centre,
                radius,
                fill,
            } => Some((
                crate::symbol_catalog::arc(*centre, *radius, 0., 360., true),
                *fill,
            )),
            Figure::Text { .. } => None,
        })
        .collect()
}
