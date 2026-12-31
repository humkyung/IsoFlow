//! Dimension strings. Flanges, gaskets and couplings on a straight run are measured together with their pipe,
//! as on issued drawings: a fitter needs the length between turns, branches and valves, not every flange.
use super::*;
use crate::graph::Graph;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Records on one string in order, and the port left open at each end.
pub(super) struct Run {
    pub ids: Vec<usize>,
    pub ends: [(usize, usize); 2],
}
fn joins(c: &Component) -> bool {
    c.ports.len() == 2
        && !c.undimensioned()
        && matches!(
            c.kind.as_str(),
            "PIPE" | "FLANGE" | "GASKET" | "COUPLING" | "LAPJOINT-STUBEND" | "REDUCER-CONCENTRIC"
        )
}
fn along(c: &Component) -> Point {
    let d = diff(c.ports[1].point, c.ports[0].point);
    let l = dist(d, [0.; 3]).max(1e-9);
    d.map(|v| v / l)
}
pub(super) fn split(p: &Pipeline, g: &Graph, ids: &BTreeSet<usize>) -> Vec<Run> {
    let cs = &p.components;
    let mut next: HashMap<(usize, usize), (usize, usize)> = HashMap::new();
    for j in &g.joints {
        let parts: Vec<_> = j
            .iter()
            .copied()
            .filter(|(i, _)| cs[*i].kind != "WELD")
            .collect();
        let [(a, x), (b, y)] = parts[..] else {
            continue;
        };
        let straight = a != b
            && ids.contains(&a)
            && ids.contains(&b)
            && joins(&cs[a])
            && joins(&cs[b])
            // Two pipes meeting at a weld are two cuts, and each keeps its own length.
            && (cs[a].kind != "PIPE" || cs[b].kind != "PIPE")
            && along(&cs[a])
                .iter()
                .zip(along(&cs[b]))
                .map(|(u, v)| u * v)
                .sum::<f64>()
                .abs()
                > 0.9999;
        if straight {
            next.insert((a, x), (b, y));
            next.insert((b, y), (a, x));
        }
    }
    let mut done = BTreeSet::new();
    let mut out = vec![];
    for &i in ids {
        // A chain of couplings holds several runs: take them one by one until this record is in one.
        while joins(&cs[i]) && !done.contains(&i) {
            // Walk to one end, or to a run already taken, then collect towards the other.
            let mut start = (i, 0);
            let mut seen = BTreeSet::from([i]);
            while let Some(&(b, y)) = next.get(&start) {
                if done.contains(&b) || !seen.insert(b) {
                    break;
                }
                start = (b, 1 - y)
            }
            let mut run = vec![start.0];
            let mut last = (start.0, 1 - start.1);
            let mut pipes = usize::from(cs[start.0].kind == "PIPE");
            while let Some(&(b, y)) = next.get(&last) {
                // A flange between two pipes would otherwise chain them into one length.
                let pipe = cs[b].kind == "PIPE";
                if run.contains(&b) || done.contains(&b) || (pipe && pipes == 1) {
                    break;
                }
                pipes += usize::from(pipe);
                run.push(b);
                last = (b, 1 - y)
            }
            done.extend(run.iter().copied());
            out.push(Run {
                ids: run,
                ends: [start, last],
            })
        }
    }
    // Dimension every other two-ended part on its own.
    for &i in ids {
        let c = &cs[i];
        if !done.contains(&i)
            && c.ports.len() >= 2
            && !c.undimensioned()
            && !is_bend(c)
            // The length of a closing part is of no use to a fitter.
            && !matches!(c.kind.as_str(), "TEE" | "CROSS" | "WELD" | "CAP" | "FLANGE-BLIND")
        {
            out.push(Run {
                ids: vec![i],
                ends: [(i, 0), (i, 1)],
            })
        }
    }
    out
}
/// Branch centres on the pipes of a run, by distance from its start. One that sits on an end divides nothing.
pub(super) fn outlets(p: &Pipeline, g: &Graph, run: &Run, from: Point, to: Point) -> Vec<Point> {
    let mut at: BTreeMap<i64, Point> = BTreeMap::new();
    for (&o, host) in &g.olet_hosts {
        if let (true, Some(q)) = (run.ids.contains(host), p.components[o].centre) {
            if dist(from, q) > 1. && dist(q, to) > 1. {
                at.insert((dist(from, q) * 1000.).round() as i64, q);
            }
        }
    }
    at.into_values().collect()
}
