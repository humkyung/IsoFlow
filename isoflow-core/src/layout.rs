//! Page partition and non-scale display geometry. Physical PCF points remain immutable.
use super::*;
use crate::graph::Graph;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
#[derive(Default)]
pub(super) struct Page {
    pub ids: BTreeSet<usize>,
    pub links: Vec<(Point, String)>,
}
fn anchor(c: &Component) -> Option<Point> {
    c.location
        .as_ref()
        .map(|q| q.point)
        .or(c.centre)
        .or_else(|| c.ports.first().map(|q| q.point))
}
pub(super) fn foot(q: Point, c: &Component) -> Point {
    if c.ports.len() < 2 {
        return c.ports[0].point;
    }
    let a = c.ports[0].point;
    let v = diff(c.ports[1].point, a);
    let t = diff(q, a).iter().zip(v).map(|(x, y)| x * y).sum::<f64>()
        / v.iter().map(|x| x * x).sum::<f64>().max(1e-15);
    std::array::from_fn(|i| a[i] + t.clamp(0., 1.) * v[i])
}
/// Tables of one sheet: pieces of pipe and rows of material.
const CUTS: usize = 20;
const ROWS: usize = 15;
/// What a set of parts takes from a sheet.
#[derive(Default, Clone)]
struct Load {
    parts: usize,
    cuts: usize,
    rows: BTreeSet<(String, String, String)>,
}
impl Load {
    fn of(c: &Component) -> Load {
        let mut l = Load::default();
        if c.kind == "WELD" {
            return l;
        }
        l.parts = 1;
        if c.in_materials() {
            l.cuts = usize::from(c.kind == "PIPE");
            l.rows.insert(material(c));
        }
        l
    }
    fn plus(&self, o: &Load) -> Load {
        Load {
            parts: self.parts + o.parts,
            cuts: self.cuts + o.cuts,
            rows: self.rows.union(&o.rows).cloned().collect(),
        }
    }
    fn fits(&self, cap: usize) -> bool {
        self.parts <= cap && self.cuts <= CUTS && self.rows.len() <= ROWS
    }
}
/// A branch of at most this many parts is not divided between sheets.
const TAPPING: usize = 8;
/// Sheets of at most `cap` parts, cut at joints. Welds are carried along without being counted.
pub(super) fn split(p: &Pipeline, g: &Graph, cap: usize) -> Vec<Page> {
    let cs = &p.components;
    let mut edges = vec![];
    let mut adj = vec![BTreeSet::new(); cs.len()];
    let mut connect = |i: usize, j: usize, q: Point| {
        if i != j {
            adj[i].insert(j);
            adj[j].insert(i);
            edges.push((i, j, q));
        }
    };
    for ports in &g.joints {
        let (i, k) = ports[0];
        for &(j, _) in &ports[1..] {
            connect(i, j, cs[i].ports[k].point)
        }
    }
    let mut hosts: Vec<_> = g.olet_hosts.iter().collect();
    hosts.sort();
    for &(&i, &j) in &hosts {
        if let Some(q) = cs[i].centre {
            connect(i, j, q)
        }
    }
    // A drain or an instrument tapping stays whole: a match line in the middle of it helps nobody.
    let mut whole: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for (&o, &host) in hosts {
        let mut ids = BTreeSet::from([o]);
        let mut pending = vec![o];
        let count = |ids: &BTreeSet<usize>| ids.iter().filter(|&&i| cs[i].kind != "WELD").count();
        while let Some(i) = pending.pop() {
            if count(&ids) > TAPPING {
                break;
            }
            for &j in &adj[i] {
                if (i, j) != (o, host) && ids.insert(j) {
                    pending.push(j)
                }
            }
        }
        if count(&ids) <= TAPPING
            && !ids.contains(&host)
            && !ids.iter().any(|i| whole.contains_key(i))
        {
            for &i in &ids {
                whole.insert(i, ids.clone());
            }
        }
    }
    let mut todo: BTreeSet<_> = (0..cs.len())
        .filter(|&i| is_line(&cs[i]) && cs[i].kind != "WELD")
        .collect();
    // Sheets of similar weight, instead of a full one and a scrap.
    let cap = match todo.len().div_ceil(cap) {
        0 | 1 => cap,
        n => todo.len().div_ceil(n) + 2,
    };
    for (i, c) in cs.iter().enumerate() {
        if c.kind == "WELD" && adj[i].len() >= 2 {
            todo.insert(i);
        }
    }
    let mut sets: Vec<(Load, BTreeSet<usize>)> = vec![];
    while let Some(&seed) = todo.iter().next() {
        let mut load = Load::default();
        let mut ids = BTreeSet::new();
        let mut pending = VecDeque::from([seed]);
        while let Some(i) = pending.pop_front() {
            if !todo.contains(&i) {
                continue;
            }
            let group: Vec<usize> = match whole.get(&i) {
                Some(all) => all.iter().copied().filter(|j| todo.contains(j)).collect(),
                None => vec![i],
            };
            let next = group
                .iter()
                .fold(load.clone(), |l, &j| l.plus(&Load::of(&cs[j])));
            // The first ones are taken in any case, or this would never end.
            if !next.fits(cap) && !ids.is_empty() {
                continue;
            }
            load = next;
            for j in group {
                todo.remove(&j);
                ids.insert(j);
                // Neighbours before what lies further on, so that a header and its drains stay together.
                pending.extend(adj[j].iter().filter(|j| todo.contains(j)));
            }
        }
        sets.push((load, ids))
    }
    // Leftovers and unconnected runs share a sheet where they fit.
    let mut i = 0;
    while i < sets.len() {
        let mut j = i + 1;
        while j < sets.len() {
            let sum = sets[i].0.plus(&sets[j].0);
            if sum.fits(cap) {
                let (_, ids) = sets.remove(j);
                sets[i].0 = sum;
                sets[i].1.extend(ids)
            } else {
                j += 1
            }
        }
        i += 1
    }
    let mut owner = vec![usize::MAX; cs.len()];
    let mut pages = vec![];
    for (_, ids) in sets {
        for &i in &ids {
            owner[i] = pages.len()
        }
        pages.push(Page {
            ids,
            ..Default::default()
        })
    }
    let parts: Vec<_> = (0..cs.len())
        .filter(|&i| owner[i] != usize::MAX && cs[i].kind != "WELD")
        .collect();
    if parts.is_empty() {
        return vec![];
    }
    let terminals: BTreeMap<_, _> = g
        .terminals
        .iter()
        .map(|(&j, &i)| (i, g.joints[j][0].0))
        .collect();
    for (i, c) in cs.iter().enumerate() {
        if owner[i] != usize::MAX {
            continue;
        }
        let near = if crate::symbol::accessory(c) {
            accessories::host(p, c)
        } else {
            None
        }
        .or_else(|| {
            terminals
                .get(&i)
                .copied()
                .filter(|&j| owner[j] != usize::MAX)
        })
        .or_else(|| {
            let q = anchor(c)?;
            if !c.kind.starts_with("END-CONNECTION-") {
                return None;
            }
            // The continuation at an outlet's centre stays on the sheet that draws the outlet.
            parts
                .iter()
                .copied()
                .find(|&i| cs[i].centre.is_some_and(|t| dist(t, q) < 0.002))
        })
        .or_else(|| {
            let q = anchor(c)?;
            parts
                .iter()
                .copied()
                .min_by(|&a, &b| dist(q, foot(q, &cs[a])).total_cmp(&dist(q, foot(q, &cs[b]))))
        });
        let page = near.map_or(0, |j| owner[j]);
        owner[i] = page;
        pages[page].ids.insert(i);
    }
    let mut link = 0;
    for (a, b, q) in edges {
        let (i, j) = (owner[a], owner[b]);
        if i == j {
            continue;
        }
        link += 1;
        pages[i]
            .links
            .push((q, format!("M{link:02}  /  TO SHEET {:02}", j + 1)));
        pages[j]
            .links
            .push((q, format!("M{link:02}  /  TO SHEET {:02}", i + 1)));
    }
    pages
}
type Key = [i64; 3];
fn key(p: Point) -> Key {
    p.map(|v| (v * 10000.).round() as i64)
}
/// Paper length of an elbow leg, from its corner to the weld.
pub(super) const BEND: f64 = 5.2;
/// Shortest pipe on paper.
const PIECE: f64 = 9.;
/// Paper length of a leg of a part, whatever its real size: symbols are read, not measured.
/// Only pipes are stretched to fill the sheet.
pub(super) fn span(c: &Component, l: f64) -> f64 {
    if l < 0.2 {
        return l * 0.04;
    }
    match c.kind.as_str() {
        "ELBOW" | "BEND" => BEND,
        "TEE" | "CROSS" => 4.6,
        "OLET" | "TEE-STUB" => 3.6,
        "GASKET" => 1.5,
        "FLANGE" | "LAPJOINT-STUBEND" | "CAP" => 3.4,
        "FLANGE-BLIND" => 2.,
        "WELD" => 0.01,
        "VALVE" => 8.4,
        "INSTRUMENT" => 9.,
        "VALVE-ANGLE" | "INSTRUMENT-ANGLE" => 6.,
        "COUPLING" | "MISC-COMPONENT" if l < 60. => 5.,
        _ if c.centre.is_some() => 4.8,
        _ => 7.,
    }
}
/// A leg between two nodes: its direction, its fixed paper length, and for pipes the share it takes of the stretch.
struct Edge {
    a: usize,
    b: usize,
    d: Point,
    fixed: f64,
    real: f64,
    pipe: bool,
    /// Factor on the stretch of this pipe alone.
    share: f64,
}
/// How strongly paper length follows real length. A short pipe must stay visible beside one of a hundred metres.
const GROWTH: [fn(f64) -> f64; 4] = [
    |l| (1. + l / 280.).ln(),
    |l| 1.5 * (l / 1000.).powf(0.55),
    |l| 1.7 * (l / 1000.).powf(0.25),
    |l| (1. + l / 1200.).ln() * 1.8,
];
/// Longest stretch: a single pipe does not have to cross the whole sheet.
const STRETCH: f64 = 28.;
/// Middle and half size of the space for the piping; labels go around it.
const MIDDLE: V = V(158., 137.);
const HALF: V = V(124., 103.);
/// Node positions with all pipes at their shortest, and what one unit of stretch adds.
struct Shape {
    base: Vec<Point>,
    flex: Vec<Point>,
}
impl Shape {
    fn bounds(&self, k: f64, turn: usize) -> (V, V) {
        let mut lo = V(f64::INFINITY, f64::INFINITY);
        let mut hi = lo * (-1.);
        for (p, q) in self.base.iter().zip(&self.flex) {
            let v = project(std::array::from_fn(|i| p[i] + k * q[i]), turn);
            lo = V(lo.0.min(v.0), lo.1.min(v.1));
            hi = V(hi.0.max(v.0), hi.1.max(v.1))
        }
        (lo, hi)
    }
    fn room(&self, k: f64, turn: usize) -> f64 {
        let (lo, hi) = self.bounds(k, turn);
        let size = hi - lo;
        (2. * HALF.0 / size.0.max(1e-3)).min(2. * HALF.1 / size.1.max(1e-3))
    }
    /// Largest stretch that fits, and the reduction if even the shortest pipes do not.
    fn fit(&self, turn: usize) -> (f64, f64) {
        if self.room(0., turn) < 1. {
            return (0., self.room(0., turn));
        }
        let (mut lo, mut hi) = (0., STRETCH);
        if self.room(hi, turn) >= 1. {
            return (hi, 1.);
        }
        for _ in 0..18 {
            let mid = (lo + hi) / 2.;
            if self.room(mid, turn) >= 1. {
                lo = mid
            } else {
                hi = mid
            }
        }
        (lo, 1.)
    }
    fn paper(&self, turn: usize) -> (Vec<V>, f64, f64) {
        let (k, s) = self.fit(turn);
        let (lo, hi) = self.bounds(k, turn);
        let off = MIDDLE - (lo + hi) * (s / 2.);
        let pts = self
            .base
            .iter()
            .zip(&self.flex)
            .map(|(p, q)| project(std::array::from_fn(|i| p[i] + k * q[i]), turn) * s + off)
            .collect();
        (pts, k, s)
    }
}
/// Walk the edges from the first node of each cluster. False if a loop does not close.
fn walk(n: usize, edges: &[Edge], length: impl Fn(&Edge) -> f64) -> (Vec<Point>, bool) {
    let mut near = vec![vec![]; n];
    for e in edges {
        let v = e.d.map(|x| x * length(e));
        near[e.a].push((e.b, v));
        near[e.b].push((e.a, v.map(|x| -x)))
    }
    let mut at: Vec<Option<Point>> = vec![None; n];
    let mut sound = true;
    for root in 0..n {
        if at[root].is_some() {
            continue;
        }
        at[root] = Some([0.; 3]);
        let mut queue = VecDeque::from([root]);
        while let Some(a) = queue.pop_front() {
            let p = at[a].unwrap();
            for &(b, v) in &near[a] {
                let q = std::array::from_fn(|k| p[k] + v[k]);
                match at[b] {
                    Some(old) => sound &= dist(old, q) < 0.05,
                    None => {
                        at[b] = Some(q);
                        queue.push_back(b)
                    }
                }
            }
        }
    }
    (at.into_iter().map(Option::unwrap).collect(), sound)
}
/// Lengths of a loop cannot be chosen freely. Keep every direction and give way in length:
/// least squares on the legs, sideways error weighing far more than error in length.
fn relax(edges: &[Edge], start: Vec<Point>, length: impl Fn(&Edge) -> f64) -> Vec<Point> {
    const SIDE: f64 = 400.;
    let weigh = |e: &Edge, v: Point| -> Point {
        let along: f64 = (0..3).map(|k| v[k] * e.d[k]).sum();
        // Fittings give way less than pipes.
        let w = if e.pipe { 1. } else { 25. };
        std::array::from_fn(|k| w * (SIDE * (v[k] - along * e.d[k]) + along * e.d[k]))
    };
    let apply = |x: &[Point]| {
        let mut out = vec![[0.; 3]; x.len()];
        for e in edges {
            let f = weigh(e, diff(x[e.b], x[e.a]));
            for k in 0..3 {
                out[e.b][k] += f[k];
                out[e.a][k] -= f[k]
            }
        }
        out
    };
    let inner = |a: &[Point], b: &[Point]| -> f64 {
        a.iter()
            .zip(b)
            .map(|(p, q)| (0..3).map(|k| p[k] * q[k]).sum::<f64>())
            .sum()
    };
    let mut x = start;
    let mut r = apply(&x);
    for v in &mut r {
        *v = v.map(|t| -t)
    }
    for e in edges {
        let f = weigh(e, e.d.map(|t| t * length(e)));
        for k in 0..3 {
            r[e.b][k] += f[k];
            r[e.a][k] -= f[k]
        }
    }
    let mut d = r.clone();
    let mut rr = inner(&r, &r);
    for _ in 0..x.len() * 12 {
        if rr < 1e-9 {
            break;
        }
        let q = apply(&d);
        let step = rr / inner(&d, &q).max(1e-30);
        for i in 0..x.len() {
            for k in 0..3 {
                x[i][k] += step * d[i][k];
                r[i][k] -= step * q[i][k]
            }
        }
        let next = inner(&r, &r);
        for i in 0..x.len() {
            for k in 0..3 {
                d[i][k] = r[i][k] + next / rr * d[i][k]
            }
        }
        rr = next
    }
    x
}
/// Runs that cross or crowd each other on paper.
fn crowd(pts: &[V], edges: &[Edge]) -> f64 {
    let gap = |p: V, a: V, b: V| {
        let v = b - a;
        let t = ((p - a).0 * v.0 + (p - a).1 * v.1) / (v.0 * v.0 + v.1 * v.1).max(1e-9);
        (p - (a + v * t.clamp(0., 1.))).len()
    };
    let mut cost = 0.;
    for (i, e) in edges.iter().enumerate() {
        let (a, b) = (pts[e.a], pts[e.b]);
        for f in &edges[i + 1..] {
            let (c, d) = (pts[f.a], pts[f.b]);
            if let Some(at) = [f.a, f.b].into_iter().find(|x| *x == e.a || *x == e.b) {
                // Two legs of one part that fall on each other from this side hide a turn or a branch.
                let away = |x: usize, y: usize| (pts[if x == at { y } else { x }] - pts[at]).unit();
                let (u, v) = (away(e.a, e.b), away(f.a, f.b));
                if u.0 * v.0 + u.1 * v.1 > 0.96 && (a - b).len().min((c - d).len()) > 0.5 {
                    cost += 45.
                }
                continue;
            }
            if place::cross(a, b, c, d) {
                cost += 30.;
                continue;
            }
            let near = gap(a, c, d)
                .min(gap(b, c, d))
                .min(gap(c, a, b))
                .min(gap(d, a, b));
            // Parts in one run are near each other anyway; only pipes need elbow room.
            let wide = if e.pipe && f.pipe { 14. } else { 7. };
            if near < wide {
                cost += (wide - near) * if e.pipe && f.pipe { 0.9 } else { 0.5 }
            }
        }
    }
    cost
}
pub(super) struct Layout {
    pub turn: usize,
    /// Below 1 the parts do not fit even with the shortest pipes.
    pub scale: f64,
    /// A loop could only be closed by shortening a part beyond recognition.
    pub squeezed: bool,
    /// Places of the supports on each pipe. They are nodes, so that the lengths between them have room.
    pub feet: BTreeMap<usize, Vec<Point>>,
    index: BTreeMap<Key, usize>,
    pts: Vec<V>,
}
impl Layout {
    /// Paper position of a plant position; the nearest node for a point that is none.
    pub fn at(&self, q: Point) -> V {
        let i = self.index.get(&key(q)).copied().or_else(|| {
            let gap = |k: &Key| dist(q, k.map(|x| x as f64 / 10000.));
            self.index
                .iter()
                .min_by(|a, b| gap(a.0).total_cmp(&gap(b.0)))
                .map(|(_, &i)| i)
        });
        i.map_or(MIDDLE, |i| self.pts[i])
    }
    /// Plant axes on paper.
    pub fn axes(&self) -> [V; 3] {
        [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]].map(|a| project(a, self.turn).unit())
    }
}
pub(super) fn layout(p: &Pipeline, g: &Graph, page: &Page) -> Layout {
    let cs = &p.components;
    let mut index: BTreeMap<Key, usize> = BTreeMap::new();
    let mut real: Vec<Point> = vec![];
    // Points within the joint tolerance are one node.
    for j in &g.joints {
        for &(a, b) in j {
            let q = cs[a].ports[b].point;
            index.insert(key(q), real.len());
        }
        let (i, k) = j[0];
        real.push(cs[i].ports[k].point)
    }
    let mut feet: BTreeMap<usize, Vec<Point>> = BTreeMap::new();
    for &i in page.ids.iter().filter(|&&i| cs[i].kind == "SUPPORT") {
        let Some(j) = accessories::host(p, &cs[i]).filter(|j| page.ids.contains(j)) else {
            continue;
        };
        let (h, q) = (&cs[j], cs[i].location.as_ref().unwrap().point);
        let q = foot(q, h);
        if h.kind == "PIPE" && h.ports.iter().all(|t| dist(t.point, q) > 1.) {
            let on = feet.entry(j).or_default();
            if on.iter().all(|t| dist(*t, q) > 1.) {
                on.push(q)
            }
        }
    }
    let mut used = BTreeSet::new();
    let mut edges: Vec<Edge> = vec![];
    for &i in &page.ids {
        let c = &cs[i];
        if !is_line(c) {
            continue;
        }
        let mut node = |q: Point| {
            let n = *index.entry(key(q)).or_insert_with(|| {
                real.push(q);
                real.len() - 1
            });
            used.insert(n);
            n
        };
        let first = c.ports[0].point;
        node(first);
        let pipe = matches!(c.kind.as_str(), "PIPE" | "PIPE-FIXED");
        let mut add = |a: Point, b: Point| {
            let (u, v) = (node(a), node(b));
            let l = dist(a, b);
            if u != v && l > 0. {
                edges.push(Edge {
                    a: u,
                    b: v,
                    d: diff(b, a).map(|x| x / l),
                    fixed: if pipe && l >= 0.2 { PIECE } else { span(c, l) },
                    real: l,
                    pipe,
                    share: 1.,
                })
            }
        };
        if let Some(q) = c.centre {
            for port in &c.ports {
                add(q, port.point)
            }
        } else if pipe && c.ports.len() == 2 {
            let mut seq = vec![first, c.ports[1].point];
            for (&branch, &host) in &g.olet_hosts {
                if host == i {
                    seq.extend(cs[branch].centre)
                }
            }
            for q in feet.get(&i).into_iter().flatten() {
                if seq.iter().all(|t| dist(*t, *q) > 1.) {
                    seq.push(*q)
                }
            }
            seq.sort_by(|a, b| dist(first, *a).total_cmp(&dist(first, *b)));
            for pair in seq.windows(2) {
                add(pair[0], pair[1])
            }
        } else {
            for port in &c.ports[1..] {
                add(first, port.point)
            }
        }
    }
    // Renumber to the nodes of this sheet.
    let used: Vec<usize> = used.into_iter().collect();
    let slot: BTreeMap<usize, usize> = used.iter().enumerate().map(|(i, &n)| (n, i)).collect();
    index.retain(|_, n| match slot.get(n) {
        Some(&i) => {
            *n = i;
            true
        }
        None => false,
    });
    for e in &mut edges {
        (e.a, e.b) = (slot[&e.a], slot[&e.b])
    }
    let real: Vec<Point> = used.iter().map(|&n| real[n]).collect();
    bridge(&real, &mut edges);
    let shape = |edges: &[Edge], grow: fn(f64) -> f64| {
        let fixed = |e: &Edge| e.fixed * if e.pipe { e.share.max(1.) } else { 1. };
        let flex = |e: &Edge| if e.pipe { grow(e.real) * e.share } else { 0. };
        let (mut base, sound) = walk(real.len(), edges, fixed);
        let (mut more, _) = walk(real.len(), edges, flex);
        if !sound {
            base = relax(edges, base, fixed);
            more = relax(edges, more, flex)
        }
        (Shape { base, flex: more }, sound)
    };
    let judge = |s: &Shape, edges: &[Edge], turn: usize| {
        let (pts, k, scale) = s.paper(turn);
        crowd(&pts, edges) * 0.6 + (1. - scale) * 150. + 30. / (k + 2.) + turn as f64 * 0.2
    };
    let mut best = (f64::INFINITY, 0, GROWTH[0]);
    let mut looped = false;
    for grow in GROWTH {
        let (s, sound) = shape(&edges, grow);
        looped |= !sound;
        for turn in 0..4 {
            let cost = judge(&s, &edges, turn);
            if cost < best.0 - 1e-6 {
                best = (cost, turn, grow)
            }
        }
    }
    // Lengthen or shorten single pipes where that frees crowded runs.
    if !looped && edges.len() < 90 {
        for _ in 0..2 {
            for i in 0..edges.len() {
                if !edges[i].pipe {
                    continue;
                }
                let mut pick = edges[i].share;
                for m in [0.6, 1.6, 2.4] {
                    edges[i].share = m;
                    let cost = judge(&shape(&edges, best.2).0, &edges, best.1);
                    if cost < best.0 - 1. {
                        best.0 = cost;
                        pick = m
                    }
                }
                edges[i].share = pick
            }
        }
    }
    let (_, turn, grow) = best;
    let (s, _) = shape(&edges, grow);
    let k = s.fit(turn).0;
    // A closed loop is as good as any other run unless a pipe had to give way almost entirely.
    let squeezed = looped
        && edges.iter().any(|e| {
            let v: Point = std::array::from_fn(|i| {
                s.base[e.b][i] - s.base[e.a][i] + k * (s.flex[e.b][i] - s.flex[e.a][i])
            });
            (0..3).map(|i| v[i] * e.d[i]).sum::<f64>() < e.fixed * 0.45
        });
    let (pts, _, scale) = s.paper(turn);
    Layout {
        turn,
        scale,
        squeezed,
        feet,
        index,
        pts,
    }
}
/// Runs without a joint between them are set apart in their true direction.
fn bridge(real: &[Point], edges: &mut Vec<Edge>) {
    let n = real.len();
    let mut group: Vec<usize> = (0..n).collect();
    fn top(g: &mut [usize], mut i: usize) -> usize {
        while g[i] != i {
            g[i] = g[g[i]];
            i = g[i]
        }
        i
    }
    for e in edges.iter() {
        let (a, b) = (top(&mut group, e.a), top(&mut group, e.b));
        group[a] = b
    }
    loop {
        let root = top(&mut group, 0);
        let mut best: Option<(f64, usize, usize)> = None;
        for i in 0..n {
            if top(&mut group, i) != root {
                continue;
            }
            for j in 0..n {
                if top(&mut group, j) == root {
                    continue;
                }
                let d = dist(real[i], real[j]);
                if best.is_none_or(|b| d < b.0) {
                    best = Some((d, i, j))
                }
            }
        }
        let Some((d, i, j)) = best else { return };
        edges.push(Edge {
            a: i,
            b: j,
            d: if d > 1e-6 {
                diff(real[j], real[i]).map(|x| x / d)
            } else {
                [1., 0., 0.]
            },
            fixed: if d < 5. { 3. } else { 16. },
            real: d,
            pipe: false,
            share: 1.,
        });
        let b = top(&mut group, j);
        group[b] = root
    }
}
