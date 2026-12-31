use crate::{Pipeline, Point, Warning};
use std::collections::HashMap;

/// Joint members are (component index, port index) within one pipeline.
#[derive(Default, Debug)]
pub struct Graph {
    pub joints: Vec<Vec<(usize, usize)>>,
    pub terminals: HashMap<usize, usize>,
    pub olet_hosts: HashMap<usize, usize>,
    pub warnings: Vec<Warning>,
}
pub const TOL_MM: f64 = 0.001;
/// How far an outlet's centre may lie beside the axis of its header.
const OFF_AXIS_MM: f64 = 0.5;
type Cell = (i64, i64, i64);
fn close(a: Point, b: Point) -> bool {
    a.iter().zip(b).map(|(x, y)| (x - y).powi(2)).sum::<f64>() <= TOL_MM * TOL_MM
}
/// Another line is said to continue at this point.
pub fn continues(p: &Pipeline, at: Point) -> bool {
    p.components.iter().any(|c| {
        c.kind.starts_with("END-CONNECTION-")
            && c.location.as_ref().is_some_and(|q| close(q.point, at))
    })
}
pub fn build(p: &Pipeline) -> Graph {
    let mut g = Graph::default();
    let mut bins: HashMap<Cell, Vec<usize>> = HashMap::new();
    for (i, c) in p.components.iter().enumerate() {
        if c.kind == "WELD" && c.ports.len() == 2 && close(c.ports[0].point, c.ports[1].point) {
            continue;
        }
        if c.ports.is_empty() && c.location.is_none() {
            g.warnings.push(Warning::of(
                "connection",
                c,
                format!("line {}: no ports for {}", c.line, c.kind),
            ))
        }
        for (j, port) in c.ports.iter().enumerate() {
            let [x, y, z] = port.point.map(|v| (v / TOL_MM).floor() as i64);
            let mut hits = vec![];
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        let cell = (
                            x.saturating_add(dx),
                            y.saturating_add(dy),
                            z.saturating_add(dz),
                        );
                        for &id in bins.get(&cell).into_iter().flatten() {
                            let (a, b) = g.joints[id][0];
                            let first = &p.components[a].ports[b];
                            if close(first.point, port.point) {
                                if g.joints[id].iter().any(|(owner, _)| *owner == i) {
                                    g.warnings.push(Warning::of(
                                        "connection",
                                        c,
                                        format!(
                                            "line {}: coincident ports on one component",
                                            c.line
                                        ),
                                    ));
                                    continue;
                                }
                                if (first.bore - port.bore).abs() > 1e-6 {
                                    g.warnings.push(Warning::of(
                                        "bore",
                                        c,
                                        format!("line {}: bore mismatch at joint {id}", c.line),
                                    ));
                                    continue;
                                }
                                hits.push(id)
                            }
                        }
                    }
                }
            }
            if let [id] = hits.as_slice() {
                g.joints[*id].push((i, j))
            } else {
                if hits.len() > 1 {
                    g.warnings.push(Warning::of(
                        "connection",
                        c,
                        format!("line {}: ambiguous joint", c.line),
                    ))
                }
                bins.entry((x, y, z)).or_default().push(g.joints.len());
                g.joints.push(vec![(i, j)])
            }
        }
    }
    for (id, ports) in g.joints.iter().enumerate() {
        if ports.len() > 2 {
            g.warnings.push(Warning::of(
                "connection",
                &p.components[ports[0].0],
                format!("joint {id}: {} coincident ports", ports.len()),
            ))
        }
    }
    for (i, c) in p.components.iter().enumerate() {
        if c.kind.starts_with("END-CONNECTION-") {
            if let Some(loc) = &c.location {
                let matches: Vec<_> = g
                    .joints
                    .iter()
                    .enumerate()
                    .filter_map(|(id, j)| {
                        let (a, b) = j[0];
                        let port = &p.components[a].ports[b];
                        // The adjoining part may be there too, drawn for reference.
                        let ends = j.iter().filter(|m| !p.components[m.0].dotted()).count() <= 1;
                        (ends
                            && close(loc.point, port.point)
                            && (loc.bore == 0.0 || (port.bore - loc.bore).abs() <= 1e-6))
                            .then_some(id)
                    })
                    .collect();
                if let [id] = matches.as_slice() {
                    if g.terminals.contains_key(id) {
                        g.warnings.push(Warning::of(
                            "connection",
                            c,
                            format!("line {}: duplicate termination", c.line),
                        ));
                    } else {
                        g.terminals.insert(*id, i);
                    }
                } else if !p.components.iter().any(|o| {
                    // A line that starts on another line's header ends at the centre of its outlet, not at a port.
                    (o.kind == "OLET" || o.dotted())
                        && o.centre.is_some_and(|q| close(q, loc.point))
                }) {
                    g.warnings.push(Warning::of(
                        "connection",
                        c,
                        format!("line {}: unmatched or ambiguous termination", c.line),
                    ));
                }
            }
        }
        if c.kind == "OLET" {
            let Some(at) = c.centre else {
                g.warnings.push(Warning::of(
                    "connection",
                    c,
                    format!("line {}: missing olet centre", c.line),
                ));
                continue;
            };
            let within = |off: f64| -> Vec<usize> {
                let on = |h: &crate::Component| {
                    if h.kind != "PIPE" || h.ports.len() != 2 {
                        return false;
                    }
                    let (a, b) = (h.ports[0].point, h.ports[1].point);
                    let v: Point = std::array::from_fn(|k| b[k] - a[k]);
                    let t = (0..3).map(|k| (at[k] - a[k]) * v[k]).sum::<f64>()
                        / v.iter().map(|x| x * x).sum::<f64>();
                    let d = (0..3)
                        .map(|k| (at[k] - a[k] - t * v[k]).powi(2))
                        .sum::<f64>();
                    (0.0..=1.0).contains(&t) && d <= off * off
                };
                (0..p.components.len())
                    .filter(|&j| on(&p.components[j]))
                    .collect()
            };
            // On a sloped header a centre written to a hundredth of a millimetre is not quite on the line.
            let mut hosts = within(TOL_MM);
            if hosts.is_empty() {
                hosts = within(OFF_AXIS_MM)
            }
            // Some exporters cut the header at every outlet, and an outlet may sit on a cap or a turn.
            // Parts that all end at the outlet's centre are joined there, so any of them can carry it.
            let ends_here = |j: usize| {
                p.components[j]
                    .ports
                    .iter()
                    .any(|port| close(port.point, at))
            };
            let host = match hosts.as_slice() {
                [host] => Some(*host),
                [] => (0..p.components.len())
                    .find(|&j| j != i && p.components[j].kind != "WELD" && ends_here(j)),
                many => many.iter().all(|&j| ends_here(j)).then(|| many[0]),
            };
            if let Some(host) = host {
                g.olet_hosts.insert(i, host);
            } else if !(hosts.is_empty() && (c.dotted() || continues(p, at))) {
                // Otherwise the header belongs to another pipeline and is absent by design.
                g.warnings.push(Warning::of(
                    "connection",
                    c,
                    format!("line {}: unmatched or ambiguous olet host", c.line),
                ));
            }
        }
    }
    g
}
