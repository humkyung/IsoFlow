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
pub(super) fn split(p: &Pipeline, g: &Graph) -> Vec<Page> {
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
    for (&i, &j) in hosts {
        if let Some(q) = cs[i].centre {
            connect(i, j, q)
        }
    }
    let mut todo: BTreeSet<_> = (0..cs.len())
        .filter(|&i| is_line(&cs[i]) && cs[i].kind != "WELD")
        .collect();
    // Keep welds in the traversal but don't charge them a BOM or callout row.
    for (i, c) in cs.iter().enumerate() {
        if c.kind == "WELD" && adj[i].len() >= 2 {
            todo.insert(i);
        }
    }
    let mut pages = vec![];
    let mut owner = vec![usize::MAX; cs.len()];
    while let Some(&seed) = todo.iter().next() {
        let mut page = Page::default();
        let mut bom = BTreeSet::new();
        let mut cuts = 0;
        let mut count = 0;
        let mut pending = vec![seed];
        while let Some(i) = pending.pop() {
            if !todo.contains(&i) {
                continue;
            }
            let c = &cs[i];
            let pipe = c.kind == "PIPE";
            if c.kind != "WELD" {
                let key = (
                    description(c),
                    qty(c.ports[0].bore),
                    attr(&c.attributes, "ITEM-CODE")
                        .or(c.skey.as_deref())
                        .unwrap_or(""),
                );
                if count >= 11 || (pipe && cuts == 6) || (bom.len() == 7 && !bom.contains(&key)) {
                    continue;
                }
                bom.insert(key);
                cuts += usize::from(pipe);
                count += 1;
            }
            todo.remove(&i);
            page.ids.insert(i);
            owner[i] = pages.len();
            pending.extend(adj[i].iter().rev().filter(|j| todo.contains(j)));
        }
        pages.push(page)
    }
    // Single small drawings keep their original sheet even with disconnected runs.
    let parts: Vec<_> = cs
        .iter()
        .enumerate()
        .filter(|(i, c)| owner[*i] != usize::MAX && c.kind != "WELD")
        .map(|(i, _)| i)
        .collect();
    if parts.is_empty() {
        return vec![];
    }
    if parts.len() <= 7 && parts.iter().filter(|&&i| cs[i].kind == "PIPE").count() <= 6 {
        pages = vec![Page::default()];
        for (i, id) in owner.iter_mut().enumerate() {
            if *id != usize::MAX {
                *id = 0;
                pages[0].ids.insert(i);
            }
        }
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
        let near = if accessories::known(c) {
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
// Keep exact direction vectors; only their display magnitude changes.
fn span(kind: &str, l: f64) -> f64 {
    if l < 0.2 {
        return l * 0.04;
    }
    match kind {
        "PIPE" => 18. + 16. * (1. + l / 280.).ln(),
        "ELBOW" | "BEND" => 12.,
        "TEE" | "CROSS" | "OLET" => 10.,
        "GASKET" => 6.,
        "FLANGE" => 14.,
        "WELD" => 0.01,
        "VALVE" => 26.,
        _ => 14. + 5. * (1. + l / 400.).ln(),
    }
}
pub(super) fn layout(p: &Pipeline, g: &Graph, page: &Page) -> (usize, impl Fn(Point) -> V, bool) {
    let cs = &p.components;
    let mut adj: BTreeMap<Key, Vec<(Key, Point)>> = BTreeMap::new();
    let mut aliases = BTreeMap::new();
    for j in &g.joints {
        let (i, k) = j[0];
        let base = key(cs[i].ports[k].point);
        for &(a, b) in j {
            aliases.insert(key(cs[a].ports[b].point), base);
        }
    }
    let id = |q: Point| *aliases.get(&key(q)).unwrap_or(&key(q));
    for &i in &page.ids {
        let c = &cs[i];
        if !is_line(c) {
            continue;
        }
        let first = c.ports[0].point;
        adj.entry(id(first)).or_default();
        let mut add = |a: Point, b: Point| {
            let (u, v) = (id(a), id(b));
            if u == v {
                return;
            }
            let l = dist(a, b);
            let d = diff(b, a).map(|x| x * span(&c.kind, l) / l);
            adj.entry(u).or_default().push((v, d));
            adj.entry(v).or_default().push((u, d.map(|x| -x)));
        };
        if let Some(q) = c.centre {
            for port in &c.ports {
                add(q, port.point)
            }
        } else if c.kind == "PIPE" && c.ports.len() == 2 {
            let mut seq = vec![first, c.ports[1].point];
            for (&branch, &host) in &g.olet_hosts {
                if host == i {
                    if let Some(q) = cs[branch].centre {
                        seq.push(q)
                    }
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
    let mut coords = BTreeMap::<Key, Point>::new();
    let mut closed = false;
    let mut shift = 0.;
    for &root in adj.keys() {
        if coords.contains_key(&root) {
            continue;
        }
        coords.insert(root, [shift, 0., 0.]);
        let mut queue = VecDeque::from([root]);
        while let Some(a) = queue.pop_front() {
            for &(b, v) in &adj[&a] {
                let q = std::array::from_fn(|k| coords[&a][k] + v[k]);
                if let Some(prev) = coords.get(&b) {
                    if dist(*prev, q) > 0.05 {
                        closed = true
                    }
                } else {
                    coords.insert(b, q);
                    queue.push_back(b)
                }
            }
        }
        shift = coords.values().map(|q| q[0]).fold(shift, f64::max) + 35.;
    }
    // A closed loop cannot safely absorb independent changes in edge length.
    if closed {
        for (k, q) in &mut coords {
            *q = k.map(|x| x as f64 / 10000.)
        }
    }
    let pts = coords.values().copied().collect::<Vec<_>>();
    let (turn, scale, off) = view(&pts);
    let map = move |q: Point| {
        let k = key(q);
        let v = *aliases.get(&k).unwrap_or(&k);
        let x = coords
            .get(&v)
            .copied()
            .or_else(|| {
                coords
                    .iter()
                    .min_by(|(a, _), (b, _)| {
                        let gap = |k: &&Key| dist(q, k.map(|x| x as f64 / 10000.));
                        gap(a).total_cmp(&gap(b))
                    })
                    .map(|(_, p)| *p)
            })
            .unwrap_or_default();
        project(x, turn) * scale + off
    };
    (turn, map, closed)
}
