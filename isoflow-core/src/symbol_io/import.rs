//! Symbols of a file as drawings of a symbol set.
use super::{
    hides,
    records::{self, Format, Step, Symbol},
    round, Place, Problem, Pt,
    Severity::{Error, Loss, Note},
    OFF_AXIS, TO_LEAVE, TO_UP,
};
use crate::{
    digest, symbol,
    symbol::Topology::{self, Angle, End, Inline, Tee},
    symbol_catalog::Catalog,
};
use serde_json::{json, Value};

#[derive(Debug, Default, Clone, Copy)]
pub struct Options {
    /// None: told by the file itself.
    pub format: Option<Format>,
    /// Units of the file for a millimetre on paper. None: the one the file seems to use.
    pub unit: Option<f64>,
}
/// Longest list of symbols that is read. The open samples hold some 250.
const MAX_SYMBOLS: usize = 1000;
/// Steps of one symbol. What lies under a shape is looked for point by point, which takes long for thousands.
const MAX_STEPS: usize = 1000;
/// Length of a valve of the engine, which a symbol of the file is compared with to find its unit.
const USUAL: f64 = 6.72;
/// A reducer is turned by its larger end, and a cap is drawn from its closed end.
const REDUCERS: [&str; 2] = ["REDUCER-CONCENTRIC", "REDUCER-ECCENTRIC"];
const CAP: &str = "CAP";

/// A run of the pen, in millimetres from the origin of the file.
#[derive(Debug, Clone)]
struct Stroke {
    points: Vec<Pt>,
    from: Vec<Place>,
    operator: bool,
}
impl Stroke {
    fn map(&self, f: impl Fn(Pt) -> Pt) -> Self {
        Stroke {
            points: self.points.iter().map(|p| f(*p)).collect(),
            ..self.clone()
        }
    }
    fn closed(&self) -> bool {
        self.points.len() > 3 && self.points.first() == self.points.last()
    }
}
#[derive(Debug, Default)]
struct Body {
    first: Option<Pt>,
    last: Option<Pt>,
    strokes: Vec<Stroke>,
    /// Where a branch meets the body.
    branches: Vec<Pt>,
    spindle: Option<Pt>,
}
/// Follow the pen. An action that is not known stops the symbol: a line in its place would look like a drawing.
/// The last point is where the symbol ends; one that `stands` on another need not have an end.
fn body(s: &Symbol, unit: f64, stands: bool, problems: &mut Vec<Problem>) -> Body {
    let k = s.scale / 100. / unit;
    let at = |t: &Step| [t.x * k, t.y * k];
    let mut out = Body::default();
    let error = |code, t: &Step| Problem::new(code, Error, t.at, t.action.to_string());
    let ends = [("start", s.steps.first()), ("end", s.steps.last())];
    for (code, t) in &ends[..2 - stands as usize] {
        if let Some(t) = t.filter(|t| t.action != 1) {
            problems.push(error(code, t))
        }
    }
    out.first = s.steps.first().map(at);
    out.last = s.steps.last().map(at);
    // Whether the pen stands where the next line begins.
    let mut down = false;
    for t in &s.steps {
        match t.action {
            1 => {
                out.strokes.push(Stroke {
                    points: vec![at(t)],
                    from: vec![t.at],
                    operator: false,
                });
                down = true
            }
            2 if down => {
                let s = out.strokes.last_mut().expect("the pen is down");
                if s.points.last() != Some(&at(t)) {
                    s.points.push(at(t));
                    s.from.push(t.at)
                }
            }
            // No sample goes on with a line from a point for a branch or a spindle.
            2 => problems.push(error("pen", t)),
            3 => {
                out.branches.push(at(t));
                down = false
            }
            6 if out.spindle.is_none() => {
                out.spindle = Some(at(t));
                down = false
            }
            _ => problems.push(error("action", t)),
        }
    }
    out.strokes.retain(|s| s.points.len() > 1);
    out
}
/// The symbol that stands on a spindle point, drawn upwards from it, and how high it reaches.
fn operator(s: &Symbol, unit: f64) -> Result<(Vec<Stroke>, f64), ()> {
    let mut problems = vec![];
    let b = body(s, unit, true, &mut problems);
    let (Some(o), Some(last), true) = (b.first, b.last, problems.is_empty()) else {
        return Err(());
    };
    // It is drawn to the right, which is away from the pipe.
    let up = |p: Pt| [o[1] - p[1], p[0] - o[0]];
    let strokes: Vec<Stroke> = b
        .strokes
        .iter()
        .map(|s| Stroke {
            operator: true,
            ..s.map(up)
        })
        .collect();
    let end = up(last)[1];
    let far = strokes
        .iter()
        .flat_map(|s| &s.points)
        .fold(0f64, |m, p| m.max(p[1]));
    Ok((strokes, if end >= 0.5 { end } else { far }))
}
/// A drawing before it is checked.
struct Draft {
    topology: Topology,
    kinds: Vec<&'static str>,
    anchors: Value,
    axis: &'static str,
    side: &'static str,
    strokes: Vec<Stroke>,
    notes: Vec<Problem>,
}
fn kinds(t: Topology, take: impl Fn(&str) -> bool) -> Vec<&'static str> {
    symbol::KNOWN
        .iter()
        .filter(|k| k.1 == t && take(k.0))
        .map(|k| k.0)
        .collect()
}
/// Every way in which the body can stand for a part. Which one is right depends on the kind, and that is for a person to
/// say when the key does not.
fn drafts(s: &Symbol, b: &Body, top: Option<&(Vec<Stroke>, f64)>) -> Vec<Draft> {
    let (Some(a), Some(l)) = (b.first, b.last) else {
        return vec![];
    };
    let head = Place {
        line: s.line,
        column: 1,
        slot: 0,
    };
    let (long, off) = (l[0] - a[0], l[1] - a[1]);
    let p = |x: f64, y: f64| json!([round(x), round(y)]);
    let mut out = vec![];
    let dropped = |notes: &mut Vec<Problem>| {
        if top.is_some() {
            notes.push(Problem::new("operator", Loss, head, s.spindle.clone()))
        }
    };
    let straight = off.abs() <= OFF_AXIS;
    // The small end of an eccentric reducer lies towards its flat side.
    let flat = !straight && s.orientation == 2;
    if long >= 0.5 && (straight || flat) {
        // On the grid, or every point of a symbol of odd length would be half a step beside it.
        let middle = a[0] + round(long / 2.);
        let up = if flat && off < 0. { -1. } else { 1. };
        let place = |p: Pt| [p[0] - middle, (p[1] - a[1]) * up];
        let mut strokes: Vec<Stroke> = b.strokes.iter().map(|s| s.map(place)).collect();
        let mut anchors = json!({"arrive": p(a[0] - middle, 0.), "leave": p(l[0] - middle, 0.)});
        let mut notes = vec![];
        let mut side = if flat { "flat" } else { "none" };
        if let (Some(foot), Some((top, tip))) = (b.spindle.map(place), top) {
            if flat || foot[1] + tip < 0.5 {
                dropped(&mut notes)
            } else {
                anchors["spindle"] = p(foot[0], foot[1] + tip);
                side = "spindle";
                strokes.extend(
                    top.iter()
                        .map(|s| s.map(|p| [p[0] + foot[0], p[1] + foot[1]])),
                )
            }
        }
        if flat {
            notes.push(Problem::new(
                "leave",
                Note,
                head,
                format!("{:.2}", off.abs()),
            ))
        }
        if !b.branches.is_empty() {
            notes.push(Problem::new("branch", Note, head, ""))
        }
        let axis = ["ports", "flow", "bore"]
            .get(s.orientation as usize)
            .copied()
            .unwrap_or("ports");
        for reducer in [false, true] {
            out.push(Draft {
                topology: Inline,
                kinds: kinds(Inline, |k| REDUCERS.contains(&k) == reducer),
                anchors: anchors.clone(),
                axis: if reducer { "bore" } else { axis },
                side,
                strokes: strokes.clone(),
                notes: notes.clone(),
            })
        }
    }
    let mut notes = vec![];
    dropped(&mut notes);
    // One leg towards the corner. The other ends get the same. Files that do not use the flag put the spindle there.
    let corner = b
        .spindle
        .is_some_and(|p| (p[0] - l[0]).hypot(p[1] - l[1]) <= OFF_AXIS);
    if (s.orientation == 3 || corner) && long >= 0.5 && straight && b.branches.is_empty() {
        let leg: Vec<Stroke> = b
            .strokes
            .iter()
            .map(|s| s.map(|p| [p[0] - l[0], p[1] - l[1]]))
            .collect();
        let with = |turns: &[fn(Pt) -> Pt]| {
            let more = turns.iter().flat_map(|f| leg.iter().map(move |s| s.map(f)));
            leg.iter().cloned().chain(more).collect::<Vec<_>>()
        };
        out.push(Draft {
            topology: Angle,
            kinds: kinds(Angle, |_| true),
            anchors: json!({"arrive": p(-long, 0.), "leave": p(0., long)}),
            axis: "ports",
            side: "none",
            strokes: with(&[TO_UP]),
            notes: notes.clone(),
        });
        out.push(Draft {
            topology: Tee,
            kinds: kinds(Tee, |_| true),
            anchors: json!({"arrive": p(-long, 0.), "leave": p(long, 0.), "tee": p(0., long)}),
            axis: "ports",
            side: "none",
            strokes: with(&[TO_LEAVE, TO_UP]),
            notes: notes.clone(),
        })
    }
    // Or the whole of it, with the place of its branch.
    if let ([t], true) = (&b.branches[..], straight) {
        let (x, y) = (t[0] - a[0], t[1] - a[1]);
        if x >= 0.5 && long - x >= 0.5 && y.abs() >= 0.5 {
            out.push(Draft {
                topology: Tee,
                kinds: kinds(Tee, |_| true),
                anchors: json!({"arrive": p(-x, 0.), "leave": p(long - x, 0.), "tee": p(0., y.abs())}),
                axis: "ports",
                side: "none",
                strokes: b
                    .strokes
                    .iter()
                    .map(|s| s.map(|q| [q[0] - t[0], (q[1] - a[1]) * y.signum()]))
                    .collect(),
                notes: notes.clone(),
            })
        }
    }
    for cap in [false, true] {
        let place = |p: Pt| {
            if cap {
                [l[0] - p[0], p[1] - l[1]]
            } else {
                [p[0] - a[0], p[1] - a[1]]
            }
        };
        out.push(Draft {
            topology: End,
            kinds: kinds(End, |k| (k == CAP) == cap),
            anchors: json!({"arrive": [0., 0.]}),
            axis: "ports",
            side: "none",
            strokes: b.strokes.iter().map(|s| s.map(place)).collect(),
            notes: notes.clone(),
        })
    }
    out
}
impl Draft {
    fn json(&self, name: &str) -> Value {
        let mut before: Vec<Vec<Pt>> = vec![];
        let shapes: Vec<Value> = self
            .strokes
            .iter()
            .map(|s| {
                let closed = s.closed();
                let paper = closed && !hides(&s.points, &before);
                before.push(s.points.clone());
                let points: Vec<Value> = s.points[..s.points.len() - closed as usize]
                    .iter()
                    .map(|p| json!([round(p[0]), round(p[1])]))
                    .collect();
                let mut o = json!({"type": "polyline", "points": points, "closed": closed, "fill": if paper { "paper" } else { "none" }, "width": 0.35});
                if s.operator {
                    o["part"] = "operator".into()
                }
                o
            })
            .collect();
        json!({
            "id": name, "version": 1, "kinds": self.kinds, "topology": self.topology.name(), "anchors": self.anchors,
            "direction": {"axis": self.axis, "side": self.side}, "shapes": shapes,
        })
    }
    /// What the engine itself says about the drawing, at the place in the file that it comes from.
    fn check(&self, d: &Value) -> Option<Problem> {
        let set = json!({"schemaVersion": 1, "setId": "import", "revision": 1, "baseVersion": "import", "rules": [], "definitions": [d]});
        let fault = Catalog::parse(&set.to_string()).err()?.into_iter().next()?;
        let mut at = Place::default();
        let parts: Vec<&str> = fault.path.split('/').collect();
        if let Some(s) = parts
            .iter()
            .position(|p| *p == "shapes")
            .and_then(|i| parts.get(i + 1)?.parse::<usize>().ok())
            .and_then(|i| self.strokes.get(i))
        {
            let point = parts
                .iter()
                .position(|p| *p == "points")
                .and_then(|i| parts.get(i + 1)?.parse::<usize>().ok());
            at = s.from.get(point.unwrap_or(0)).copied().unwrap_or_default()
        }
        let code = match fault.code {
            "count" => "count",
            "number" => "size",
            _ => "unusable",
        };
        Some(Problem::new(code, Error, at, fault.message))
    }
}
/// `VV` stands for every valve of that kind and is `VV**` in a set, `PL` is a key by itself.
pub(crate) fn rule_key(key: &str) -> String {
    let whole = symbol::KNOWN.iter().any(|k| k.2.contains(&key));
    if key.len() == 2 && !whole {
        format!("{key}**")
    } else {
        key.into()
    }
}
/// A unit that makes the symbols of the file about as large as the engine draws its own.
fn usual_unit(symbols: &[&Symbol]) -> f64 {
    let mut sizes: Vec<f64> = symbols
        .iter()
        .filter_map(|s| {
            let size = |f: fn(&Step) -> f64| {
                let v = s.steps.iter().map(f);
                v.clone().fold(f64::MIN, f64::max) - v.fold(f64::MAX, f64::min)
            };
            let drawn = s.steps.iter().any(|t| t.action == 2);
            let far = size(|t| t.x).max(size(|t| t.y)) * s.scale / 100.;
            (drawn && far > 0. && far.is_finite()).then_some(far)
        })
        .collect();
    sizes.sort_by(f64::total_cmp);
    let Some(middle) = sizes.get(sizes.len() / 2) else {
        return super::UNITS_PER_MM;
    };
    let want = (middle / USUAL).log10();
    (-3..6)
        .flat_map(|e| [1., 2., 2.5, 5.].map(|m: f64| m * 10f64.powi(e)))
        .min_by(|a, b| {
            (a.log10() - want)
                .abs()
                .total_cmp(&(b.log10() - want).abs())
        })
        .unwrap_or(super::UNITS_PER_MM)
}
/// Read a file. Everything that can be used is in `items`, with what has to be known about it.
pub fn import(bytes: &[u8], o: Options) -> Value {
    let mut file = records::read(bytes, o.format);
    let at = |line| Place {
        line,
        column: 1,
        slot: 0,
    };
    if file.symbols.len() > MAX_SYMBOLS {
        let first = file.symbols[MAX_SYMBOLS].line;
        let n = file.symbols.len().to_string();
        file.problems
            .push(Problem::new("limit", Error, at(first), n));
        file.symbols.truncate(MAX_SYMBOLS)
    }
    let key = |s: &Symbol| {
        if s.new.is_empty() {
            s.base.clone()
        } else {
            s.new.clone()
        }
    };
    // Symbols that stand on others. They are no parts of a line.
    let stands = |s: &Symbol| {
        let k = key(s);
        k.len() == 4 && k.ends_with("SP") && k.as_bytes()[..2].iter().all(u8::is_ascii_digit)
            || file.symbols.iter().any(|o| !k.is_empty() && o.spindle == k)
    };
    let parts: Vec<&Symbol> = file.symbols.iter().filter(|s| !stands(s)).collect();
    let usual = file.unit.unwrap_or_else(|| usual_unit(&parts));
    let unit = o.unit.unwrap_or(usual);
    let items: Vec<Value> = file
        .symbols
        .iter()
        .map(|s| {
            let name = key(s);
            let rule = rule_key(&name);
            let role = if stands(s) { "spindle" } else { "symbol" };
            let mut problems = s.problems.clone();
            let b = body(s, unit, role == "spindle", &mut problems);
            if b.strokes.is_empty() && role == "symbol" && problems.is_empty() {
                problems.push(Problem::new("empty", Error, at(s.line), ""))
            }
            if s.steps.len() > MAX_STEPS {
                let n = s.steps.len().to_string();
                problems.push(Problem::new("count", Error, at(s.line), n))
            }
            let mut known = symbol::kinds_of(&rule);
            if known.is_empty() && !s.new.is_empty() && !s.base.is_empty() {
                known = symbol::kinds_of(&rule_key(&s.base))
            }
            if role == "symbol" && known.is_empty() && symbol::geometric(&name) {
                problems.push(Problem::new("fixed", Error, at(s.line), name.clone()))
            }
            let mut drawings = vec![];
            if role == "symbol" && !problems.iter().any(|p| p.severity == Error) {
                if !(0..=3).contains(&s.orientation) {
                    problems.push(Problem::new("orientation", Loss, at(s.line), s.orientation.to_string()))
                }
                if s.flags.iter().any(|f| *f != 0) {
                    let text = s.flags.map(|f| f.to_string()).join(", ");
                    problems.push(Problem::new("flags", Note, at(s.line), text))
                }
                let mut top = None;
                if b.spindle.is_some() && !s.spindle.is_empty() {
                    let found = file.symbols.iter().find(|o| key(o) == s.spindle);
                    top = found
                        .filter(|o| o.problems.iter().all(|p| p.severity != Error))
                        .and_then(|o| operator(o, unit).ok());
                    if top.is_none() {
                        problems.push(Problem::new("spindle", Loss, at(s.line), s.spindle.clone()))
                    }
                }
                if let Some(other) = file.symbols.iter().find(|o| o.line != s.line && key(o) == name) {
                    problems.push(Problem::new("duplicate", Loss, at(s.line), other.line.to_string()))
                }
                let id = rule.trim_end_matches('*').to_ascii_lowercase();
                let mut refused = None;
                for d in drafts(s, &b, top.as_ref()) {
                    let made = d.json(&id);
                    match d.check(&made) {
                        None => drawings.push(json!({"definition": made, "notes": d.notes.iter().map(Problem::json).collect::<Vec<_>>()})),
                        Some(p) => refused = refused.or(Some(p)),
                    }
                }
                if let (true, Some(mut p)) = (drawings.is_empty(), refused) {
                    if p.at.line == 0 {
                        p.at = at(s.line)
                    }
                    problems.push(p)
                }
                // Drawn, but not as the part its key says: without a word it would only be missing.
                let fits = |d: &Value| known.iter().any(|k| d["definition"]["kinds"].as_array().is_some_and(|l| l.contains(&json!(k))));
                if !known.is_empty() && !drawings.is_empty() && !drawings.iter().any(fits) {
                    drawings.clear();
                    problems.push(Problem::new("ends", Error, at(s.line), ""))
                }
            }
            json!({
                "line": s.line, "role": role, "key": rule, "base": s.base, "spindle": s.spindle, "kinds": known,
                "drawings": drawings, "problems": problems.iter().map(Problem::json).collect::<Vec<_>>(),
            })
        })
        .collect();
    json!({
        "format": file.format.name(), "unit": unit, "usualUnit": usual, "sha256": digest::sha256(bytes), "skipped": file.skipped,
        "items": items, "problems": file.problems.iter().map(Problem::json).collect::<Vec<_>>(),
    })
}
