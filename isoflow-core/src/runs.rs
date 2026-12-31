//! Dimension strings, divided where issued drawings divide them. A straight run is measured between turns, branches,
//! welded valves and free ends. Bolted faces and supports get a second string inside that length, because the overall
//! length alone does not place them, and theirs alone does not give the overall length.
use super::*;
use crate::graph::Graph;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Why a dimension starts or ends at a place.
#[derive(Clone, Copy, PartialEq, PartialOrd)]
enum Why {
    /// The weld of an outlet, wanted only beside a bolted face.
    Stub,
    Support,
    /// Centre of a flanged valve: divides the overall string only.
    Centre,
    /// Bolted face, cut or end of a reducer: divides the second string only.
    Face,
    /// End, turn, branch or welded valve: divides both.
    Node,
}
#[derive(Clone, Copy)]
struct Stop {
    paper: V,
    /// Measured length from the start of the run. Gaps without dimension count for none, so that the parts of a
    /// string add up to its overall length.
    way: f64,
    why: Why,
    /// Nothing worth measuring follows: a gap without dimension, or half a valve body.
    silent: bool,
    gap: bool,
}
pub(super) struct Span {
    pub a: V,
    pub b: V,
    pub length: f64,
    /// An overall length, drawn outside the string that divides it.
    pub overall: bool,
}
pub(super) struct Run {
    pub spans: Vec<Span>,
    /// The whole straight, on paper and in the plant, for the box of a run that follows no plant axis.
    pub ends: [V; 2],
    pub along: Point,
    /// Pipes of the run, and the fall they share: that of the whole straight, as its elevations say.
    pub pipes: Vec<usize>,
    pub fall: Option<Point>,
}
/// Straight piece of a part: a pipe from end to end, an elbow from its corner to one weld.
struct Leg {
    part: usize,
    real: [Point; 2],
    paper: [V; 2],
    joint: [Option<usize>; 2],
    /// Part of a turn or branch: no length of its own.
    fitting: bool,
    /// Drawn on another sheet.
    away: bool,
}
/// An angle valve turns within its body. The pipe ends at its weld, and its legs are measured by themselves.
/// A control or relief valve comes as an instrument and is measured alike.
/// Some exporters put the centre on one end: that is no turn.
pub(super) fn alone(c: &Component) -> bool {
    (c.kind.starts_with("VALVE") || c.kind.starts_with("INSTRUMENT"))
        && corner(c).is_some_and(|q| c.ports.iter().all(|t| dist(t.point, q) > graph::TOL_MM))
}
/// Has a valve body: a valve, or an instrument that works one.
fn valve(c: &Component) -> bool {
    c.kind == "VALVE"
        || c.kind == "INSTRUMENT"
            && c.skey
                .as_deref()
                .is_some_and(|k| ["CV", "MV", "SV"].iter().any(|v| k.starts_with(v)))
}
/// Shorter than this a plate between flanges is measured with its joint, as a gasket is.
const PLATE: f64 = 50.;

fn welded_gap(c: &Component) -> bool {
    c.ports.len() == 2 && dist(c.ports[0].point, c.ports[1].point) > graph::TOL_MM
}
fn unit(a: Point, b: Point) -> Point {
    let l = dist(a, b).max(1e-9);
    diff(b, a).map(|v| v / l)
}
fn cos(u: Point, v: Point) -> f64 {
    u.iter().zip(v).map(|(x, y)| x * y).sum()
}
/// The corner of a part that turns or branches.
fn corner(c: &Component) -> Option<Point> {
    let q = c.centre?;
    let bent = c.ports.len() != 2
        || cos(unit(q, c.ports[0].point), unit(q, c.ports[1].point)).abs() < 0.9999;
    bent.then_some(q)
}
#[derive(Clone, Copy, PartialEq)]
enum Sort {
    Pipe,
    Flange,
    Gasket,
    /// Thin plate between flanges.
    Plate,
    /// Valve, strainer, instrument and the like.
    Item,
    Plain,
}
fn sort(c: &Component) -> Sort {
    match c.kind.as_str() {
        "PIPE" | "PIPE-FIXED" => Sort::Pipe,
        "FLANGE" | "LAPJOINT-STUBEND" => Sort::Flange,
        "GASKET" => Sort::Gasket,
        "COUPLING" | "REDUCER-CONCENTRIC" | "REDUCER-ECCENTRIC" | "WELD" => Sort::Plain,
        _ if corner(c).is_some() => Sort::Plain,
        _ if c.ports.len() == 2 && dist(c.ports[0].point, c.ports[1].point) < PLATE => Sort::Plate,
        _ => Sort::Item,
    }
}
pub(super) fn split(
    p: &Pipeline,
    g: &Graph,
    ids: &BTreeSet<usize>,
    feet: &BTreeMap<usize, Vec<Point>>,
    at: &impl Fn(Point) -> V,
    turn: usize,
) -> Vec<Run> {
    let cs = &p.components;
    let mut port = HashMap::new();
    for (id, j) in g.joints.iter().enumerate() {
        for &m in j {
            port.insert(m, id);
        }
    }
    let measured = |c: &Component| {
        is_line(c)
            && !c.dotted()
            && (!c.undimensioned() || c.kind == "GASKET")
            // The length of a closing part is of no use to a fitter.
            && !matches!(c.kind.as_str(), "CAP" | "FLANGE-BLIND")
            // Some exporters give a weld its gap as a length: the run goes on through it.
            && (c.kind != "WELD" || welded_gap(c))
    };
    let mut legs: Vec<Leg> = vec![];
    for &i in ids {
        let c = &cs[i];
        if !measured(c) {
            continue;
        }
        if let Some(q) = corner(c) {
            for (k, t) in c.ports.iter().enumerate() {
                legs.push(Leg {
                    part: i,
                    real: [q, t.point],
                    paper: [at(q), at(t.point)],
                    joint: [None, Some(port[&(i, k)])],
                    fitting: !alone(c),
                    away: false,
                })
            }
        } else if let [a, b] = &c.ports[..] {
            legs.push(Leg {
                part: i,
                real: [a.point, b.point],
                paper: [at(a.point), at(b.point)],
                joint: [Some(port[&(i, 0)]), Some(port[&(i, 1)])],
                fitting: c.kind == "WELD",
                away: false,
            })
        }
    }
    // A run that ends in a turn on another sheet is still measured to the corner of that turn.
    let shown: BTreeSet<usize> = legs.iter().flat_map(|l| l.joint).flatten().collect();
    for &id in &shown {
        for &(i, k) in &g.joints[id] {
            let c = &cs[i];
            if ids.contains(&i) || !measured(c) || alone(c) {
                continue;
            }
            if let Some(q) = corner(c) {
                let t = c.ports[k].point;
                let edge = at(t);
                legs.push(Leg {
                    part: i,
                    real: [q, t],
                    paper: [edge + project(diff(q, t), turn).unit() * layout::BEND, edge],
                    joint: [None, Some(id)],
                    fitting: true,
                    away: true,
                })
            }
        }
    }
    legs.retain(|l| dist(l.real[0], l.real[1]) > 1e-6);
    let mut meet: BTreeMap<usize, Vec<(usize, usize)>> = BTreeMap::new();
    for (n, l) in legs.iter().enumerate() {
        for k in 0..2 {
            if let Some(id) = l.joint[k] {
                meet.entry(id).or_default().push((n, k))
            }
        }
    }
    // The length of an eccentric reducer is the one along the pipe, whatever it steps aside.
    let along: Vec<(usize, Point)> = (0..legs.len())
        .filter(|&n| cs[legs[n].part].kind == "REDUCER-ECCENTRIC")
        .filter_map(|n| {
            // A pipe says best where the line goes, but the reducer may sit between a tee and an elbow.
            let kind = |t: &(usize, usize)| cs[legs[t.0].part].kind.as_str();
            let beside = legs[n]
                .joint
                .iter()
                .flatten()
                .flat_map(|id| &meet[id])
                .filter(|t| kind(t) != "REDUCER-ECCENTRIC")
                .min_by_key(|t| kind(t) != "PIPE")?;
            let [a, b] = legs[n].real;
            let axis = unit(legs[beside.0].real[0], legs[beside.0].real[1]);
            let l = cos(diff(b, a), axis);
            Some((n, std::array::from_fn(|k| a[k] + axis[k] * l)))
        })
        .collect();
    for (n, q) in along {
        legs[n].real[1] = q
    }
    let way = |n: usize| unit(legs[n].real[0], legs[n].real[1]);
    let next: HashMap<(usize, usize), (usize, usize)> = meet
        .values()
        .filter_map(|m| match m[..] {
            [a, b]
                if a.0 != b.0
                    && !alone(&cs[legs[a.0].part])
                    && !alone(&cs[legs[b.0].part])
                    && cos(way(a.0), way(b.0)).abs() > 0.9999 =>
            {
                Some([(a, b), (b, a)])
            }
            _ => None,
        })
        .flatten()
        .collect();
    let mut done = BTreeSet::new();
    let mut out = vec![];
    for n in 0..legs.len() {
        if done.contains(&n) {
            continue;
        }
        // Walk to one end, then collect towards the other.
        let mut start = (n, 0);
        while let Some(&(m, k)) = next.get(&start) {
            if m == n {
                break;
            }
            start = (m, 1 - k)
        }
        let mut chain = vec![start];
        let mut last = (start.0, 1 - start.1);
        while let Some(&(m, k)) = next.get(&last) {
            if m == start.0 {
                break;
            }
            chain.push((m, k));
            last = (m, 1 - k)
        }
        done.extend(chain.iter().map(|t| t.0));
        // In the order of the file, which is the order the line is walked in.
        if legs[chain[0].0].part > legs[chain[chain.len() - 1].0].part {
            chain.reverse();
            for t in &mut chain {
                t.1 = 1 - t.1
            }
        }
        let here = chain.iter().filter(|t| !legs[t.0].away);
        // One leg of a turn or of the header of a tee is a length only where this line ends; a run cut off by the
        // sheet is measured on the other one. A branch that follows no plant axis is always worth its legs: nothing
        // else says how the tee is turned.
        let turned = !notes::skew(diff(legs[n].real[1], legs[n].real[0])).is_empty();
        let ends = |id: usize| {
            let j = &g.joints[id];
            (j.len() == 1 || j.iter().any(|m| cs[m.0].dotted()))
                && j.iter().any(|&(i, k)| {
                    i == legs[n].part
                        && cs[i].kind != "OLET"
                        && (cs[i].ports[k].role == "END-POINT" || turned)
                })
        };
        let single = here.clone().all(|t| legs[t.0].fitting) && here.count() < 2;
        if single && !legs[n].joint.iter().flatten().any(|&id| ends(id)) {
            continue;
        }
        if let Some(mut run) = measure(p, g, &legs, &chain, feet, at) {
            // The box says it all.
            if single && turned {
                run.spans.clear()
            }
            out.push(run)
        }
    }
    out
}
/// Stops of one straight, in order, and the lengths between them.
fn measure(
    p: &Pipeline,
    g: &Graph,
    legs: &[Leg],
    chain: &[(usize, usize)],
    feet: &BTreeMap<usize, Vec<Point>>,
    at: &impl Fn(Point) -> V,
) -> Option<Run> {
    let cs = &p.components;
    let part = |n: usize| &cs[legs[chain[n].0].part];
    let near = |n: usize, s: Sort| n < chain.len() && sort(part(n)) == s;
    let sorts: Vec<Sort> = (0..chain.len())
        .map(|n| match sort(part(n)) {
            Sort::Gasket if (n > 0 && near(n - 1, Sort::Plate)) || near(n + 1, Sort::Plate) => {
                Sort::Plate
            }
            s => s,
        })
        .collect();
    let is = |sorts: &[Sort], n: Option<usize>, s: Sort| n.and_then(|n| sorts.get(n)) == Some(&s);
    // Between two valves a gasket carries no useful length.
    let gap = |n: usize| {
        sorts[n] == Sort::Gasket
            && (part(n).undimensioned()
                || !is(&sorts, n.checked_sub(1), Sort::Flange)
                    && !is(&sorts, Some(n + 1), Sort::Flange))
    };
    let loose = |n: usize| part(n).undimensioned();
    let bolted = |c: &Component| {
        matches!(
            c.kind.as_str(),
            "FLANGE" | "GASKET" | "FLANGE-BLIND" | "LAPJOINT-STUBEND"
        ) || c.skey.as_deref().is_some_and(|k| k.ends_with("FL"))
    };
    // A valve is placed by its centre, where the spindle is; a check valve has none. A flanged one also shows its
    // length in the second string, because it can be taken out.
    let centred = |n: usize| {
        let c = part(n);
        let i = legs[chain[n].0].part;
        let has = valve(c)
            && sorts[n] == Sort::Item
            && !c.skey.as_deref().is_some_and(|k| k.starts_with("CK"));
        let flanged = || {
            let mut met = g
                .joints
                .iter()
                .filter(|j| j.iter().any(|m| m.0 == i))
                .flatten();
            met.any(|m| bolted(&cs[m.0]))
        };
        has.then(|| if flanged() { Why::Centre } else { Why::Node })
    };
    // A flange whose other side is bolted turns its hub to this part.
    let hub = |other: Option<usize>, item: usize| {
        let key = part(item).skey.as_deref().unwrap_or("");
        !key.ends_with("FL") && (is(&sorts, other, Sort::Flange) || is(&sorts, other, Sort::Gasket))
    };
    // Does the second string stop between part n and the next?
    let face = |n: usize| {
        use Sort::*;
        match (sorts[n], sorts[n + 1]) {
            _ if gap(n) || gap(n + 1) => true,
            // A gasket is measured with the flange before it, and behind a valve with the one after it.
            (Gasket, _) => is(&sorts, n.checked_sub(1), Flange),
            (Flange, Gasket) => false,
            (_, Gasket) => true,
            (Flange, Flange) => true,
            (Flange, Item) => !hub(n.checked_sub(1), n + 1),
            (Item, Flange) => !hub(Some(n + 2), n),
            (Item, Item) => bolted(part(n)) && bolted(part(n + 1)),
            _ => false,
        }
    };
    let stop = |way: f64, paper: V, why: Why| Stop {
        way,
        paper,
        why,
        silent: false,
        gap: false,
    };
    let end = |n: usize, k: usize| {
        let (l, from) = chain[n];
        let k = if k == 0 { from } else { 1 - from };
        (legs[l].real[k], legs[l].paper[k])
    };
    let mut stops: Vec<Stop> = vec![];
    let mut push = |s: Stop| match stops.last_mut() {
        Some(o) if !o.gap && s.way - o.way < 1. => {
            *o = Stop {
                why: if s.why > o.why { s.why } else { o.why },
                paper: o.paper,
                ..s
            }
        }
        _ => stops.push(s),
    };
    // Two pipes in line are two cuts, coupled or welded, and each keeps its own length.
    let cut = |n: usize| {
        sorts[n] == Sort::Pipe
            && (sorts[n - 1] == Sort::Pipe
                || part(n - 1).kind == "COUPLING" && is(&sorts, n.checked_sub(2), Sort::Pipe))
    };
    // An eccentric reducer is placed by its larger end.
    let steps = |l: usize, r: usize| {
        let large = |n: usize, k: usize| {
            let c = part(n);
            let k = if k == 0 { chain[n].1 } else { 1 - chain[n].1 };
            c.kind == "REDUCER-ECCENTRIC" && c.ports[k].bore > c.ports[1 - k].bore
        };
        large(l, 1) || large(r, 0)
    };
    let last = chain.len() - 1;
    // Where part n starts, by measured length.
    let mut way = 0.;
    for n in 0..chain.len() {
        let ((a, x), (b, y)) = (end(n, 0), end(n, 1));
        let mid = centred(n);
        let l = if loose(n) { 0. } else { dist(a, b) };
        let outlet = |n: usize| part(n).kind == "OLET";
        let why = if n == 0 {
            Some(Why::Node)
        } else if face(n - 1) || cut(n) || steps(n - 1, n) {
            Some(Why::Face)
        } else {
            (outlet(n - 1) || outlet(n)).then_some(Why::Stub)
        };
        if let Some(why) = why {
            push(Stop {
                silent: n == 0 && mid.is_some() || gap(n),
                gap: loose(n),
                ..stop(way, x, why)
            })
        }
        if let Some(why) = mid {
            push(Stop {
                silent: n == last,
                ..stop(way + l / 2., (x + y) * 0.5, why)
            })
        }
        if sorts[n] == Sort::Pipe {
            let i = legs[chain[n].0].part;
            let mut on: Vec<Stop> = g
                .olet_hosts
                .iter()
                .filter(|(_, &h)| h == i)
                .filter_map(|(&o, _)| cs[o].centre)
                .map(|q| stop(way + dist(a, q), at(q), Why::Node))
                .collect();
            on.extend(
                feet.get(&i)
                    .into_iter()
                    .flatten()
                    .map(|&q| stop(way + dist(a, q), at(q), Why::Support)),
            );
            on.retain(|s| s.way - way > 1. && way + l - s.way > 1.);
            on.sort_by(|s, t| s.way.total_cmp(&t.way));
            on.into_iter().for_each(&mut push)
        }
        way += l
    }
    push(stop(way, end(last, 1).1, Why::Node));
    // A gap at the very end belongs to the part behind it.
    if stops[0].gap && stops.len() > 2 {
        stops.remove(0);
        stops[0].why = Why::Node
    }
    if stops.len() > 2 && stops[stops.len() - 2].gap {
        stops.pop();
        stops.last_mut()?.why = Why::Node
    }
    // Behind an eccentric reducer the pipe is a little aside; the dimension line stays parallel to it.
    let lead = (0..chain.len()).find(|&n| part(n).kind != "REDUCER-ECCENTRIC")?;
    let line = (end(lead, 1).1 - end(lead, 0).1).unit();
    let from = stops[0].paper;
    let on = |q: V| from + line * ((q.0 - from.0) * line.0 + (q.1 - from.1) * line.1);
    let span = |i: usize, j: usize, overall: bool| Span {
        a: on(stops[i].paper),
        b: on(stops[j].paper),
        length: stops[j].way - stops[i].way,
        overall,
    };
    let mut spans = vec![];
    let nodes: Vec<usize> = (0..stops.len())
        .filter(|&i| stops[i].why == Why::Node)
        .collect();
    for w in nodes.windows(2) {
        let within = w[0]..=w[1];
        let joint = |n: usize| matches!(sorts[n], Sort::Flange | Sort::Gasket);
        let bolted = within.clone().any(|k| stops[k].why == Why::Face)
            || w[0] == 0 && joint(0)
            || w[1] + 1 == stops.len() && joint(last);
        let string = |keep: &dyn Fn(Why) -> bool| -> Vec<(usize, usize)> {
            let at: Vec<usize> = within
                .clone()
                .filter(|&k| stops[k].why == Why::Node || keep(stops[k].why))
                .collect();
            at.windows(2)
                .map(|t| (t[0], t[1]))
                .filter(|&(i, j)| (i..j).any(|k| !stops[k].silent))
                .collect()
        };
        let main = string(&|t| t == Why::Centre);
        let mut parts =
            string(&|t| matches!(t, Why::Face | Why::Support) || t == Why::Stub && bolted);
        // What is left after the last support follows from the overall length.
        if parts.last().is_some_and(|t| stops[t.0].why == Why::Support) {
            parts.pop();
        }
        parts.retain(|t| !main.contains(t));
        let divided = !parts.is_empty();
        spans.extend(main.into_iter().map(|(i, j)| span(i, j, divided)));
        spans.extend(parts.into_iter().map(|(i, j)| span(i, j, false)))
    }
    Some(Run {
        ends: [from, on(stops.last()?.paper)],
        along: unit(end(lead, 0).0, end(lead, 1).0).map(|v| v * way),
        pipes: (0..chain.len())
            .filter(|&n| sorts[n] == Sort::Pipe)
            .map(|n| legs[chain[n].0].part)
            .collect(),
        fall: (0..chain.len())
            .all(|n| part(n).kind != "REDUCER-ECCENTRIC")
            .then(|| diff(end(last, 1).0, end(0, 0).0)),
        spans,
    })
}
