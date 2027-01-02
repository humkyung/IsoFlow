//! A built-in symbol as a drawing of a symbol set, for a person who wants to change it. It is drawn by the code of the
//! sheet on a part that runs to the right, and what that code puts on paper is written down. So there is no second copy of
//! a symbol that could come to look different.
use super::*;
use crate::symbol_catalog::Fill;
use serde_json::{json, Value};

/// One stroke as the sheet was asked for it.
#[derive(Debug, Clone)]
pub(super) enum Stroke {
    Path {
        points: Vec<V>,
        width: f64,
        fill: Fill,
    },
    Circle {
        centre: V,
        radius: f64,
        fill: Fill,
    },
    Text {
        at: V,
        height: f64,
        text: String,
        fill: Fill,
    },
}
pub(super) fn fill(color: &str) -> Fill {
    match color {
        "none" => Fill::None,
        "white" => Fill::Paper,
        _ => Fill::Ink,
    }
}
impl Stroke {
    fn points(&self) -> Vec<V> {
        match self {
            Stroke::Path { points, .. } => points.clone(),
            Stroke::Circle { centre, .. } => vec![*centre],
            Stroke::Text { at, .. } => vec![*at],
        }
    }
}
/// Width of the line round a circle, which the sheet does not let a symbol choose.
const ROUND: f64 = 0.22;
/// Nearer than this is the same place.
const SAME: f64 = 0.01;
fn same(a: V, b: V) -> bool {
    (a - b).len() < SAME
}
/// Whether the picture depends on more than the symbol: the state of a blind, the letters of an instrument, two sizes, or
/// the top of the sheet, to which an operator without a spindle looks.
pub(super) fn varies(form: Form) -> bool {
    matches!(
        form,
        Form::Reducer | Form::Special("FIG8" | "SPACER" | "DIAL" | "ANGLE-I" | "3WAY" | "OTHER")
    )
}
/// What the sheet draws for the part, on a stage without slant: the pipe runs to the right, the branch or the second leg
/// goes down, and so an operator that looks to the top of the sheet stays clear of it.
fn strokes(
    b: &'static symbol::Builtin,
    kind: &str,
    t: Topology,
    stem: V,
) -> Result<(Component, Vec<Stroke>, f64), String> {
    let c = preview::sample_part(kind, t);
    let length = if t == Topology::Inline { 200. } else { 100. };
    let scale = layout::span(&c, length) / length;
    let at = |q: Point| V(q[0], -q[2]) * scale;
    let (x, y) = match t {
        Topology::End => (V(0., 0.), V(preview::CLOSING, 0.)),
        _ => (at(c.ports[0].point), at(c.ports[1].point)),
    };
    let plain = Catalog::default();
    let mut choice = plain.resolve(&c).ok_or("no symbol")?;
    choice.draw = Draw::Builtin(b);
    let mut s = Sheet {
        strokes: Some(vec![]),
        ..Default::default()
    };
    let stand = Stand {
        at: &at,
        x,
        y,
        stem: Some(stem),
        flat: Some(V(0., -1.)),
        turned: false,
        welded: [true, false],
    };
    sign(&mut s, &c, &mut choice, &plain, &stand, &mut vec![])?;
    Ok((c, s.strokes.unwrap_or_default(), x.len()))
}
/// How far a shape covers the axis from the centre towards `dir`. None if it does not.
fn covers(s: &Stroke, dir: V) -> Option<f64> {
    match s {
        Stroke::Circle {
            centre,
            radius,
            fill,
        } => (*fill != Fill::None && same(*centre, V(0., 0.))).then_some(*radius),
        Stroke::Path { points, fill, .. } if *fill != Fill::None => {
            let side = |p: V| dir.0 * p.1 - dir.1 * p.0;
            let along = |p: V| dir.0 * p.0 + dir.1 * p.1;
            let crossings = |w: &[V]| {
                let (a, b) = (side(w[0]), side(w[1]));
                // Where an edge meets the axis; one that lies on it has no single place.
                ((a <= 0.) != (b <= 0.)).then(|| along(w[0] + (w[1] - w[0]) * (a / (a - b))))
            };
            let mut at: Vec<f64> = points.windows(2).filter_map(crossings).collect();
            at.sort_by(f64::total_cmp);
            let end = *at.last()?;
            // Nothing between the centre and the far edge is left open.
            let inside = |d: f64| at.iter().filter(|e| **e > d).count() % 2 == 1 || d.abs() < SAME;
            (1..20).all(|i| inside(end * i as f64 / 20.)).then_some(end)
        }
        _ => None,
    }
}
/// Without the points that lie on the line between their neighbours: a person who drags a corner wants to find it.
fn corners(points: &[V]) -> Vec<V> {
    let mut out: Vec<V> = vec![];
    for (i, &p) in points.iter().enumerate() {
        if let (Some(&a), Some(&b)) = (out.last(), points.get(i + 1)) {
            let (d, e) = (p - a, b - p);
            if (d.0 * e.1 - d.1 * e.0).abs() < 1e-6 && d.0 * e.0 + d.1 * e.1 > 0. {
                continue;
            }
        }
        out.push(p)
    }
    out
}
fn round(v: f64) -> f64 {
    // No minus zero, which would be written as one.
    (v * 100.).round() / 100. + 0.
}
/// The symbol as a definition, at the size it has on the sheet. None for the question mark, which is no symbol.
pub(super) fn definition(b: &'static symbol::Builtin, kind: &str, t: Topology) -> Option<Value> {
    if b.form == Form::Unknown {
        return None;
    }
    let (c, mut seen, l) = strokes(b, kind, t, V(0., -1.)).ok()?;
    let (_, tilted, _) = strokes(b, kind, t, V(0.5, -(0.75f64.sqrt()))).ok()?;
    // What leans with the spindle belongs to the operator.
    let mut leans: Vec<bool> = seen
        .iter()
        .zip(&tilted)
        .map(|(a, b)| a.points().iter().zip(b.points()).any(|(p, q)| !same(*p, q)))
        .collect();
    let right = V(1., 0.);
    let down = V(0., 1.);
    // Every end with the way the pipe leaves and how far from the centre it meets the symbol.
    let mut legs: Vec<(&str, V, f64)> = match t {
        Topology::Inline => vec![("arrive", right * (-1.), l), ("leave", right, l)],
        Topology::Angle => vec![("arrive", right * (-1.), l), ("leave", down, l)],
        Topology::Tee => vec![
            ("arrive", right * (-1.), l),
            ("leave", right, l),
            ("tee", down, l),
        ],
        Topology::End => vec![("arrive", right, 0.)],
    };
    // Pipe that only leads up to the symbol is not part of it: the sheet brings its own up to the anchors. What is left of
    // a symbol in line has to lie as it did around its middle, so there both ends are cut alike or not at all.
    let ends: Vec<V> = legs.iter().map(|&(_, d, l)| d * l).collect();
    let plain = |s: &Stroke| match s {
        Stroke::Path { points, fill, .. } if *fill == Fill::None => Some(points.clone()),
        _ => None,
    };
    let lead = |s: &Stroke, leg: usize| {
        let p = plain(s).filter(|p| p.len() == 2)?;
        let (_, d, l) = legs[leg];
        let inner = if same(p[0], ends[leg]) {
            p[1]
        } else if same(p[1], ends[leg]) {
            p[0]
        } else {
            return None;
        };
        let far = inner.len();
        (same(inner, d * far) && (0.5..l).contains(&far)).then_some(far)
    };
    // From one end through the centre to the other, hidden by what is drawn over it.
    let through = |i: usize| {
        let p = plain(&seen[i])?;
        let on = |q: V| (q.0.abs() < SAME) || (q.1.abs() < SAME);
        if legs.len() != 2
            || !same(p[0], ends[0])
            || !same(*p.last()?, ends[1])
            || !p.iter().all(|q| on(*q))
        {
            return None;
        }
        seen[i + 1..].iter().find_map(|s| {
            let cut = [covers(s, legs[0].1)?, covers(s, legs[1].1)?];
            (cut.iter().zip(&legs).all(|(c, l)| (0.5..l.2).contains(c))).then_some(cut)
        })
    };
    let mut cut: Vec<Option<(usize, f64)>> = vec![None; legs.len()];
    if t != Topology::End {
        for (i, s) in seen.iter().enumerate() {
            if let Some([a, b]) = through(i) {
                (cut[0], cut[1]) = (Some((i, a)), Some((i, b)))
            }
            for (leg, cut) in cut.iter_mut().enumerate() {
                if let Some(far) = lead(s, leg) {
                    *cut = Some((i, far))
                }
            }
        }
        let alike = || match (cut[0], cut[1]) {
            (Some(a), Some(b)) => (a.1 - b.1).abs() < SAME,
            _ => false,
        };
        if t == Topology::Inline && !alike() {
            cut.fill(None)
        }
    }
    let gone: BTreeSet<usize> = cut.iter().flatten().map(|c| c.0).collect();
    if gone.len() < seen.len() {
        for (leg, cut) in legs.iter_mut().zip(&cut) {
            if let Some((_, far)) = cut {
                leg.2 = *far
            }
        }
        let mut i = 0;
        seen.retain(|_| {
            i += 1;
            !gone.contains(&(i - 1))
        });
        let mut i = 0;
        leans.retain(|_| {
            i += 1;
            !gone.contains(&(i - 1))
        });
    }
    // y points to the upper side of a part in line, and along the branch or the second leg of the others.
    let up = if matches!(t, Topology::Inline | Topology::End) {
        -1.
    } else {
        1.
    };
    let point = |p: V| [round(p.0), round(p.1 * up)];
    let mut anchors = serde_json::Map::new();
    for (name, d, far) in &legs {
        anchors.insert((*name).into(), json!(point(*d * *far)));
    }
    let mut side = if c.kind == "REDUCER-ECCENTRIC" {
        "flat"
    } else {
        "none"
    };
    // The spindle ends where its line does.
    let tip = seen
        .iter()
        .zip(&leans)
        .filter(|(_, leans)| **leans)
        .filter_map(|(s, _)| plain(s).filter(|p| p.len() == 2 && p[0].len() < SAME))
        .map(|p| p[1].len())
        .fold(0., f64::max);
    if tip >= 0.5 {
        side = "spindle";
        anchors.insert("spindle".into(), json!([0., round(tip)]));
    }
    let axis = match b.form {
        Form::Valve("CK" | "VC") => "flow",
        Form::Reducer => "bore",
        _ => "ports",
    };
    let word = |f: Fill| match f {
        Fill::None => "none",
        Fill::Paper => "paper",
        Fill::Ink => "ink",
    };
    let shapes: Vec<Value> = seen
        .iter()
        .zip(&leans)
        .filter_map(|(s, leans)| {
            let mut v = match s {
                Stroke::Path {
                    points,
                    width,
                    fill,
                } => {
                    let mut p: Vec<[f64; 2]> = corners(points).iter().map(|p| point(*p)).collect();
                    p.dedup();
                    let closed = p.len() > 3 && p.first() == p.last();
                    if closed {
                        p.pop();
                    }
                    if p.len() < 2 {
                        return None;
                    }
                    json!({"type":"polyline","points":p,"closed":closed,"width":width.clamp(0.05, 1.5),"fill":word(*fill)})
                }
                Stroke::Circle {
                    centre,
                    radius,
                    fill,
                } => {
                    json!({"type":"circle","centre":point(*centre),"radius":round(*radius),"width":ROUND,"fill":word(*fill)})
                }
                Stroke::Text {
                    at,
                    height,
                    text,
                    fill,
                } => {
                    if text.is_empty() {
                        return None;
                    }
                    json!({"type":"text","at":point(*at),"height":round(*height),"text":text,"fill":word(*fill)})
                }
            };
            if *leans && tip >= 0.5 {
                v["part"] = json!("operator")
            }
            Some(v)
        })
        .collect();
    (!shapes.is_empty()).then(|| {
        json!({
            "id": b.id.replace('.', "-"),
            "version": 1,
            "kinds": [c.kind],
            "topology": t.name(),
            "anchors": anchors,
            "direction": {"axis": axis, "side": side},
            "shapes": shapes,
        })
    })
}
