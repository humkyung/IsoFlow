//! Symbols of a set as an ASCII file. What the file cannot hold is told before, and what was written is read again at
//! once: a symbol that does not come back the same is left out and said so.
use super::{
    hides,
    import::{import, rule_key, Options},
    records::{Format, UNIT_NOTE},
    round, strokes, Place, Problem, Pt,
    Severity::{Error, Loss, Note},
    Turn, OFF_AXIS, TO_LEAVE, TO_UP, UNITS_PER_MM,
};
use crate::{
    render, symbol,
    symbol::Topology::{self, Angle, End, Inline, Tee},
    symbol_catalog::{Axis, Catalog, Definition, Fault, Fill, Side},
};
use serde_json::{json, Value};

/// Two points nearer than this are the same after the file has rounded them.
const SAME: f64 = 0.011;
const CAP: &str = "CAP";

/// A drawing with nothing in it but what the file can hold.
#[derive(Debug, Clone, PartialEq)]
struct Plain {
    topology: Topology,
    arrive: Pt,
    leave: Pt,
    tee: Pt,
    spindle: Option<Pt>,
    axis: Axis,
    side: Side,
    shapes: Vec<(Vec<Pt>, bool, bool)>,
}
fn near(a: Pt, b: Pt) -> bool {
    (a[0] - b[0]).abs() < SAME && (a[1] - b[1]).abs() < SAME
}
fn alike(a: &[Pt], b: &[Pt]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(p, q)| near(*p, *q))
}
impl Plain {
    /// The drawing and what it loses.
    fn of(d: &Definition) -> (Self, Vec<Problem>) {
        let mut problems = vec![];
        let mut say = |code, severity, text: &str| {
            if !problems.iter().any(|p: &Problem| p.code == code) {
                problems.push(Problem::new(code, severity, Place::default(), text))
            }
        };
        let end = [Inline, End].contains(&d.topology);
        let middle = match d.topology {
            Inline => (d.arrive[0] + d.leave[0]) / 2.,
            End => d.arrive[0],
            _ => 0.,
        };
        // One of odd length lies half a step beside its middle and stays there.
        let middle = if middle.abs() < 0.006 {
            0.
        } else {
            round(middle)
        };
        let move_to = |p: Pt| [round(p[0] - middle), round(p[1])];
        let mut shapes: Vec<(Vec<Pt>, bool, bool)> = vec![];
        let mut before = vec![];
        for (s, drawn) in d.shapes.iter().zip(strokes(d)) {
            let Some((points, fill)) = drawn else {
                say("text", Loss, "");
                continue;
            };
            let mut line: Vec<Pt> = points.into_iter().map(move_to).collect();
            line.dedup();
            if line.len() < 2 {
                say("small", Loss, "");
                continue;
            }
            let closed = line.len() > 3 && line.first() == line.last();
            let over = hides(&line, &before);
            match (fill, closed && !over) {
                (Fill::Ink, _) => say("ink", Loss, ""),
                (Fill::Paper, false) if over => say("hidden", Loss, ""),
                (Fill::Paper, false) | (Fill::None, true) => say("paper", Note, ""),
                _ => {}
            }
            if matches!(s.figure, crate::symbol_catalog::Figure::Circle { .. }) {
                say("curve", Note, "")
            }
            if (s.width - 0.35).abs() > 0.1 {
                say("width", Note, "")
            }
            before.push(line.clone());
            shapes.push((line, closed, s.operator));
        }
        // What stands on the spindle comes last in the file, and so it is read again.
        shapes.sort_by_key(|s| s.2);
        before.clear();
        for (line, paper, _) in &mut shapes {
            *paper &= !hides(line, &before);
            before.push(line.clone())
        }
        if d.side == Side::Up {
            say("side", Loss, "")
        }
        if !end && d.axis != Axis::Ports {
            say("axis", Loss, "")
        }
        let place = |p: Pt, on: bool| if on { move_to(p) } else { [0., 0.] };
        let plain = Plain {
            topology: d.topology,
            arrive: move_to(d.arrive),
            leave: place(d.leave, d.topology != End),
            tee: place(d.tee, d.topology == Tee),
            spindle: d.spindle.map(move_to),
            axis: if end { d.axis } else { Axis::Ports },
            side: if d.side == Side::Up {
                Side::None
            } else {
                d.side
            },
            shapes,
        };
        (plain, problems)
    }
    fn same(&self, o: &Plain) -> bool {
        let ends = [
            (self.arrive, o.arrive),
            (self.leave, o.leave),
            (self.tee, o.tee),
        ];
        let spindle = match (self.spindle, o.spindle) {
            (Some(a), Some(b)) => near(a, b),
            (a, b) => a == b,
        };
        (self.topology, self.axis, self.side) == (o.topology, o.axis, o.side)
            && ends.iter().all(|(a, b)| near(*a, *b))
            && spindle
            && self.shapes.len() == o.shapes.len()
            && self
                .shapes
                .iter()
                .zip(&o.shapes)
                .all(|(a, b)| alike(&a.0, &b.0) && (a.1, a.2) == (b.1, b.2))
    }
    /// The one leg that every end of an angle or a tee repeats. None if they differ.
    fn leg(&self) -> Option<Vec<Vec<Pt>>> {
        let (turns, ends): (&[Turn], &[Pt]) = if self.topology == Angle {
            (&[TO_UP], &[self.leave])
        } else {
            (&[TO_LEAVE, TO_UP], &[self.leave, self.tee])
        };
        let n = turns.len() + 1;
        if self.shapes.is_empty() || !self.shapes.chunks_exact(n).remainder().is_empty() {
            return None;
        }
        let mut legs = self.shapes.chunks(self.shapes.len() / n);
        let first = legs.next()?;
        let equal = turns.iter().zip(ends).zip(legs).all(|((f, e), leg)| {
            near(f(self.arrive), *e)
                && first
                    .iter()
                    .zip(leg)
                    .all(|(a, b)| alike(&a.0.iter().map(|p| f(*p)).collect::<Vec<_>>(), &b.0))
        });
        equal.then(|| first.iter().map(|s| s.0.clone()).collect())
    }
}
/// A record: what the pen does and where, in millimetres.
type Steps = Vec<(u8, Pt)>;
#[derive(Debug, Clone, PartialEq)]
struct Record {
    orientation: u8,
    steps: Steps,
}
fn draw(steps: &mut Steps, lines: &[Vec<Pt>]) {
    for line in lines {
        steps.extend(
            line.iter()
                .enumerate()
                .map(|(i, p)| (1 + (i > 0) as u8, *p)),
        )
    }
}
fn record(orientation: u8, arrive: Pt, lines: &[Vec<Pt>], extra: &[(u8, Pt)], leave: Pt) -> Record {
    let mut steps = vec![(1, arrive)];
    draw(&mut steps, lines);
    steps.extend(extra);
    steps.push((1, leave));
    Record { orientation, steps }
}
/// The record of the body and of what stands on it.
fn records(d: &Plain, kind: &str) -> Result<(Record, Option<Record>), &'static str> {
    let of = |operator: bool| -> Vec<Vec<Pt>> {
        d.shapes
            .iter()
            .filter(|s| s.2 == operator)
            .map(|s| s.0.clone())
            .collect()
    };
    let lines = of(false);
    let far = d
        .shapes
        .iter()
        .flat_map(|s| &s.0)
        .fold(0f64, |m, p| m.max(p[0]));
    match d.topology {
        Inline if d.side == Side::Flat => {
            // The small end keeps its place towards the flat side, which is how the file tells that side. In the
            // samples the flat side is below.
            let turn = |p: Pt| [p[0], -p[1]];
            let ys: Vec<f64> = lines
                .iter()
                .flatten()
                .filter(|p| (p[0] - d.leave[0]).abs() < 0.3)
                .map(|p| p[1])
                .collect();
            let (low, high) = ys
                .iter()
                .fold((f64::MAX, f64::MIN), |(a, b), y| (a.min(*y), b.max(*y)));
            let middle = (low + high) / 2.;
            if ys.is_empty() || middle <= OFF_AXIS {
                return Err("side");
            }
            let lines: Vec<Vec<Pt>> = lines
                .iter()
                .map(|l| l.iter().map(|p| turn(*p)).collect())
                .collect();
            Ok((
                record(2, d.arrive, &lines, &[], turn([d.leave[0], middle])),
                None,
            ))
        }
        Inline => {
            let axis = match d.axis {
                Axis::Ports => 0,
                Axis::Flow => 1,
                Axis::Bore => 2,
            };
            let Some(tip) = d.spindle else {
                return Ok((record(axis, d.arrive, &lines, &[], d.leave), None));
            };
            let foot = [tip[0], 0.];
            let right = |p: Pt| [p[1], foot[0] - p[0]];
            let top: Vec<Vec<Pt>> = of(true)
                .iter()
                .map(|l| l.iter().map(|p| right(*p)).collect())
                .collect();
            Ok((
                record(axis, d.arrive, &lines, &[(6, foot)], d.leave),
                Some(record(0, [0., 0.], &top, &[], right(tip))),
            ))
        }
        Angle | Tee => match d.leg() {
            Some(leg) => Ok((record(3, d.arrive, &leg, &[], [0., 0.]), None)),
            None if d.topology == Tee => {
                Ok((record(0, d.arrive, &lines, &[(3, d.tee)], d.leave), None))
            }
            None => Err("legs"),
        },
        End if kind == CAP => {
            // A cap is drawn from its closed end to the weld.
            let turn = |p: Pt| [-p[0], p[1]];
            let lines: Vec<Vec<Pt>> = lines
                .iter()
                .map(|l| l.iter().map(|p| turn(*p)).collect())
                .collect();
            Ok((record(3, [-far, 0.], &lines, &[], [0., 0.]), None))
        }
        End => Ok((record(0, [0., 0.], &lines, &[], [far, 0.]), None)),
    }
}
fn write(out: &mut String, [new, base, spindle]: [&str; 3], r: &Record) {
    let n = |v: f64| (v * UNITS_PER_MM).round() as i64;
    // Like the samples, without negative numbers.
    let low = |i: usize| r.steps.iter().map(|s| n(s.1[i])).min().unwrap_or(0);
    let (x, y) = (low(0), low(1));
    let numbers = |ns: &[i64]| ns.iter().map(|n| format!("{n:>8}")).collect::<String>();
    out.push_str(&format!(" 501 {new:<5} {base:<4} {spindle:<4} "));
    let mut head = [0; 11];
    (head[0], head[1]) = (100, r.orientation as i64);
    out.push_str(&numbers(&head));
    out.push('\n');
    for part in r.steps.chunks(4) {
        let mut row = [0; 13];
        for (slot, (action, p)) in row.chunks_mut(3).zip(part) {
            slot.copy_from_slice(&[*action as i64, n(p[0]) - x, n(p[1]) - y])
        }
        let all = numbers(&row);
        // The first number ends one column further left than the grid of the others.
        out.push_str(&format!(" 502 {:>9}{}\n", row[0], &all[8..]))
    }
}
/// One rule of the set on its way out.
struct Item {
    kind: String,
    key: String,
    symbol: String,
    version: u32,
    plain: Option<Plain>,
    records: Option<(Record, Option<Record>)>,
    problems: Vec<Problem>,
    /// Name in the file, and the key that tells the kind when the name does not.
    names: [String; 2],
}
impl Item {
    fn fail(&mut self, code: &'static str, text: impl Into<String>) {
        self.problems
            .push(Problem::new(code, Error, Place::default(), text))
    }
    fn goes(&self, lossy: bool) -> bool {
        self.records.is_some()
            && !self
                .problems
                .iter()
                .any(|p| p.severity == Error || p.severity == Loss && !lossy)
    }
}
/// How the key is written. The file has four letters for it and no place for the kind.
fn names(kind: &str, key: &str) -> Result<[String; 2], &'static str> {
    let short = key.trim_end_matches('*');
    if short.len() > 4 || rule_key(short) != key {
        return Err("key");
    }
    if symbol::kinds_of(key).contains(&kind) {
        return Ok([String::new(), short.into()]);
    }
    // For a key of its own, one that is known to belong to the same kind.
    let model = symbol::KNOWN
        .iter()
        .find(|k| k.0 == kind)
        .and_then(|k| k.2.first())
        .map(|k| k.trim_end_matches('*').to_owned());
    Ok(match model {
        Some(m) => [short.into(), m],
        None => [String::new(), short.into()],
    })
}
/// The text of the file with the numbers of the items in it.
fn text(items: &[Item], lossy: bool) -> Result<String, String> {
    let mut out = format!(
        "! ISO symbols, {} {}\n{UNIT_NOTE} {UNITS_PER_MM}\n",
        env!("CARGO_PKG_NAME"),
        env!("CARGO_PKG_VERSION")
    );
    let mut tops: Vec<(String, &Record)> = vec![];
    for i in items.iter().filter(|i| i.goes(lossy)) {
        let Some((body, top)) = &i.records else {
            continue;
        };
        let spindle = match top {
            None => String::new(),
            Some(t) => match tops.iter().find(|o| o.1 == t) {
                Some(o) => o.0.clone(),
                None => {
                    let name = (1..100)
                        .map(|n| format!("{n:02}SP"))
                        .find(|n| {
                            !tops.iter().any(|t| t.0 == *n)
                                && !items.iter().any(|i| i.names.contains(n))
                        })
                        .ok_or("more than 99 operators")?;
                    tops.push((name.clone(), t));
                    name
                }
            },
        };
        write(&mut out, [&i.names[0], &i.names[1], &spindle], body)
    }
    for (name, r) in &tops {
        write(&mut out, ["", name, ""], r)
    }
    Ok(out)
}
fn drawing(d: &Value) -> Option<Definition> {
    let set = json!({"schemaVersion": 1, "setId": "export", "revision": 1, "baseVersion": "export", "rules": [], "definitions": [d]});
    Catalog::parse(&set.to_string())
        .ok()?
        .into_definitions()
        .pop()
}
/// Whether the item comes back from the file as it went in.
fn returns(i: &Item, read: &Value) -> bool {
    let found = read["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["key"] == *i.key);
    let back: Vec<Plain> = found
        .filter_map(|r| {
            let d = r["drawings"].as_array()?.iter().find(|d| {
                d["definition"]["kinds"]
                    .as_array()
                    .is_some_and(|k| k.iter().any(|k| *k == *i.kind))
                    && d["definition"]["topology"].as_str()
                        == i.plain.as_ref().map(|p| p.topology.name())
            })?;
            Some(Plain::of(&drawing(&d["definition"])?).0)
        })
        .collect();
    matches!((&back[..], &i.plain), ([b], Some(p)) if b.same(p))
}
/// Write the symbols that the rules of a set choose. Those that lose something are left out unless `lossy`; `items` tells
/// of each what it loses and whether it is in `text`.
pub fn export(set: &str, lossy: bool) -> Result<Value, Vec<Fault>> {
    let catalog = Catalog::parse(set)?;
    let broken = |message: String| {
        vec![Fault {
            path: String::new(),
            code: "export",
            message,
        }]
    };
    let builtins = render::palette(&Catalog::default()).map_err(broken)?;
    let mut items: Vec<Item> = vec![];
    for c in catalog.chosen() {
        let traced = || {
            let usual = symbol::KNOWN
                .iter()
                .find(|k| k.0 == c.kind)
                .map(|k| k.1.name());
            let all = &builtins
                .symbols
                .iter()
                .find(|s| s.symbol == c.symbol)?
                .drawings;
            let d = all
                .iter()
                .find(|d| usual.is_none() || d["topology"].as_str() == usual)?;
            drawing(d)
        };
        let traced = c.own.is_none().then(traced).flatten();
        let d = c.own.map(|i| &catalog.definitions()[i]).or(traced.as_ref());
        let mut item = Item {
            kind: c.kind.clone(),
            key: c.key.clone(),
            symbol: c.symbol.clone(),
            version: c.version,
            plain: None,
            records: None,
            problems: vec![],
            names: Default::default(),
        };
        match names(&item.kind, &item.key) {
            Ok(n) => item.names = n,
            Err(code) => item.fail(code, c.key.clone()),
        }
        match d {
            None => item.fail("symbol", c.symbol.clone()),
            Some(d) => {
                let (plain, problems) = Plain::of(d);
                item.problems.extend(problems);
                if plain.shapes.iter().all(|s| s.2) {
                    item.fail("empty", "")
                } else {
                    match records(&plain, &item.kind) {
                        Ok(r) => item.records = Some(r),
                        Err(code) => item.fail(code, ""),
                    }
                }
                item.plain = Some(plain)
            }
        }
        items.push(item)
    }
    // The file tells symbols by the key alone: a VTFL of a valve and one of an instrument are the same to it.
    for i in 0..items.len() {
        let twin = items
            .iter()
            .enumerate()
            .find(|(j, o)| *j != i && o.key == items[i].key)
            .map(|(_, o)| o.kind.clone());
        if let Some(kind) = twin {
            items[i].fail("duplicate", kind)
        }
    }
    let read = |t: &str| {
        let o = Options {
            format: Some(Format::Ascii),
            unit: Some(UNITS_PER_MM),
        };
        import(t.as_bytes(), o)
    };
    // Everything is tried, so that the list is the same whether or not losses are accepted.
    let all = read(&text(&items, true).map_err(broken)?);
    for i in &mut items {
        if i.goes(true) && !returns(i, &all) {
            i.fail("mismatch", "")
        }
    }
    let out = text(&items, lossy).map_err(broken)?;
    let back = read(&out);
    if let Some(i) = items.iter().find(|i| i.goes(lossy) && !returns(i, &back)) {
        return Err(broken(format!(
            "{} {} does not come back from the file",
            i.kind, i.key
        )));
    }
    let list: Vec<Value> = items
        .iter()
        .map(|i| {
            json!({
                "kind": i.kind, "key": i.key, "symbolId": i.symbol, "symbolVersion": i.version, "written": i.goes(lossy),
                "problems": i.problems.iter().map(|p| {
                    let mut o = p.json();
                    for k in ["line", "column", "slot"] {
                        o.as_object_mut().expect("an object").remove(k);
                    }
                    o
                }).collect::<Vec<_>>(),
            })
        })
        .collect();
    Ok(json!({"unit": UNITS_PER_MM, "text": out, "items": list}))
}
