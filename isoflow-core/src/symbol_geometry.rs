//! Draws a symbol of the set into the line. Its coordinates are millimetres on paper; the anchors say which of its points
//! meet the ends of the part. It keeps its size, pipe fills what is left, and only where a part is shorter on paper than
//! the symbol does the symbol shrink. Dimensions, cuts and materials never depend on it.
use super::*;
use crate::symbol_catalog::{Axis, Definition, Figure, Fill, Side};

/// Turns points of the symbol into points on the sheet.
struct Frame {
    origin: V,
    /// Paper directions of the axes, as long as one millimetre of the symbol.
    x: V,
    y: V,
    /// Upper axis of the operator: along the spindle, which is seldom square to the pipe on paper.
    z: V,
}
impl Frame {
    fn at(&self, [a, b]: [f64; 2], operator: bool) -> V {
        self.origin + self.x * a + if operator { self.z } else { self.y } * b
    }
}
fn dot(a: V, b: V) -> f64 {
    a.0 * b.0 + a.1 * b.1
}
/// The square direction that looks to the same side as `d`.
fn towards(u: V, d: V) -> V {
    let n = u.normal();
    if dot(n, d) < 0. {
        n * (-1.)
    } else {
        n
    }
}
/// Square to the pipe and up on the sheet; to the right where the pipe runs up or down.
fn upper(u: V) -> V {
    let n = u.normal();
    if n.1.abs() < 1e-6 {
        V(n.0.abs(), 0.)
    } else {
        towards(u, V(0., -1.))
    }
}
pub(super) fn draw(
    s: &mut Sheet,
    c: &Component,
    def: &Definition,
    rule: &str,
    st: &Stand,
    warnings: &mut Vec<Warning>,
) -> Mark {
    let (mut a, mut b) = (st.x, st.y);
    let mut ink = INK;
    match def.axis {
        Axis::Ports => {}
        Axis::Flow => match attr(&c.attributes, "FLOW") {
            Some("1") => {}
            Some("2") => std::mem::swap(&mut a, &mut b),
            // The direction is not known: show what it is, but not as if it had been checked.
            _ => {
                ink = WARN;
                warnings.push(Warning::of(
                    "flow",
                    c,
                    format!(
                        "{} line {} verify flow",
                        c.skey.as_deref().unwrap_or(""),
                        c.line
                    ),
                ))
            }
        },
        Axis::Bore => {
            if c.ports[0].bore < c.ports[1].bore {
                std::mem::swap(&mut a, &mut b)
            }
        }
    }
    let corner = c.centre.map(st.at);
    let branch = c
        .ports
        .iter()
        .find(|t| t.role == "BRANCH1-POINT")
        .map(|t| (st.at)(t.point));
    // Share of a leg that the symbol may fill.
    let share = |from: V, to: V, needs: f64| ((to - from).len() / needs.abs().max(1e-9)).min(1.);
    let along = (b - a).unit();
    let mut legs: Vec<(V, [f64; 2])> = vec![(a, def.arrive)];
    let mut tip = None;
    let frame = match def.topology {
        Topology::Inline => {
            legs.push((b, def.leave));
            let k = share(a, b, def.leave[0] - def.arrive[0]);
            // Seen along the pipe the spindle would vanish in it.
            let stem = st.stem.filter(|d| dot(*d, along.normal()).abs() > 0.43);
            let y = match def.side {
                // Turned with the pipe, never mirrored: y is up where the pipe runs to the right.
                Side::None => along.normal() * (-1.),
                Side::Up => upper(along),
                Side::Spindle => stem.map_or(upper(along), |d| towards(along, d)),
                Side::Flat => st.flat.map_or(upper(along), |d| towards(along, d)),
            };
            let middle = (def.arrive[0] + def.leave[0]) / 2.;
            let f = Frame {
                origin: (a + b) * 0.5 - along * (middle * k),
                x: along * k,
                y: y * k,
                z: stem.unwrap_or(y) * k,
            };
            tip = def
                .spindle
                .map(|p| (f.at([p[0], 0.], false), f.at(p, true)));
            f
        }
        Topology::Angle => {
            legs.push((b, def.leave));
            let q = corner.unwrap_or((a + b) * 0.5);
            let k = share(q, a, def.arrive[0]).min(share(q, b, def.leave[1]));
            let y = (b - q).unit() * k;
            Frame {
                origin: q,
                x: (q - a).unit() * k,
                y,
                z: y,
            }
        }
        Topology::Tee => {
            legs.push((b, def.leave));
            let q = corner.unwrap_or((a + b) * 0.5);
            let t = branch.unwrap_or(q);
            legs.push((t, def.tee));
            let k = share(q, a, def.arrive[0])
                .min(share(q, b, def.leave[0]))
                .min(share(q, t, def.tee[1]));
            let y = (t - q).unit() * k;
            Frame {
                origin: q,
                x: along * k,
                y,
                z: y,
            }
        }
        Topology::End => {
            if st.turned {
                std::mem::swap(&mut a, &mut b);
                legs[0].0 = a
            }
            let along = (b - a).unit();
            // With one end given nothing follows, so the symbol keeps its size.
            let k = if c.ports.len() > 1 {
                let far = reach(def) - def.arrive[0];
                share(a, b, far)
            } else {
                1.
            };
            let y = along.normal() * (-k);
            Frame {
                origin: a - along * (def.arrive[0] * k),
                x: along * k,
                y,
                z: y,
            }
        }
    };
    let k = frame.x.len();
    let label = match def.topology {
        Topology::Inline => (a + b) * 0.5,
        Topology::End => a,
        _ => frame.origin,
    };
    writeln!(
        s.svg,
        "<g data-symbol='{}' data-version='{}' data-rule='{rule}' data-mid='{}'>",
        def.id,
        def.version,
        label.xy()
    )
    .unwrap();
    for (end, anchor) in legs {
        let p = frame.at(anchor, false);
        if (end - p).len() > 0.02 {
            s.line(end, p, PIPE, INK)
        }
    }
    let (mut body, mut operator): (Vec<V>, Vec<V>) = (vec![], vec![]);
    for shape in &def.shapes {
        let w = (shape.width * k).max(0.1);
        let fill = |f: &Fill| match f {
            Fill::None => "none",
            Fill::Paper => "white",
            Fill::Ink => ink,
        };
        let seen = if shape.operator {
            &mut operator
        } else {
            &mut body
        };
        match &shape.figure {
            Figure::Path { points, fill: f } => {
                let pts: Vec<V> = points
                    .iter()
                    .map(|p| frame.at(*p, shape.operator))
                    .collect();
                s.path(&pts, w, ink, fill(f));
                seen.extend(pts)
            }
            Figure::Circle {
                centre,
                radius,
                fill: f,
            } => {
                // Stays round where the axes are not square.
                let (m, r) = (frame.at(*centre, shape.operator), radius * k);
                writeln!(
                    s.svg,
                    "<circle cx='{:.3}' cy='{:.3}' r='{r:.3}' fill='{}' stroke='{ink}' stroke-width='{w:.3}'/>",
                    m.0,
                    m.1,
                    fill(f)
                )
                .unwrap();
                seen.extend([V(r, r), V(r, -r), V(-r, r), V(-r, -r)].map(|d| m + d))
            }
            Figure::Text {
                at,
                height,
                text,
                paper,
            } => {
                // Upright and never too small to read.
                let (m, h) = (frame.at(*at, shape.operator), (height * k).max(1.5));
                s.mid(m, h, text, if *paper { "white" } else { ink });
                let d = V(width(text, h) / 2., h / 2.);
                seen.extend([m + d, m - d])
            }
        }
    }
    s.svg.push_str("</g>");
    if let Some((foot, tip)) = tip {
        s.wall(foot, tip)
    }
    let u = frame.x.unit();
    let side = match def.topology {
        Topology::Tee => frame.y * (-1.),
        // The number goes to the side the operator leaves free.
        _ if tip.is_some() => frame.z * (-1.),
        _ => upper(u),
    }
    .unit();
    let all = body.iter().chain(&operator);
    let clear = all.map(|p| dot(*p - label, side)).fold(0., f64::max) + 0.3;
    for pts in [body, operator] {
        if let Some(q) = cover(&pts, u) {
            s.block(q);
            s.large.push(q)
        }
    }
    Mark {
        label,
        side,
        clear,
        body: 0.,
    }
}
/// Farthest point of a symbol along the pipe.
fn reach(def: &Definition) -> f64 {
    def.shapes
        .iter()
        .flat_map(|s| match &s.figure {
            Figure::Path { points, .. } => points.iter().map(|p| p[0]).collect::<Vec<_>>(),
            Figure::Circle { centre, radius, .. } => vec![centre[0] + radius],
            Figure::Text { at, .. } => vec![at[0]],
        })
        .fold(def.arrive[0] + 0.5, f64::max)
}
/// The smallest box along `u` around the points: labels keep clear of it.
fn cover(pts: &[V], u: V) -> Option<Quad> {
    let n = u.normal();
    let range = |d: V| {
        pts.iter()
            .map(|p| dot(*p, d))
            .fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)))
    };
    if pts.is_empty() {
        return None;
    }
    let ((x0, x1), (y0, y1)) = (range(u), range(n));
    let centre = u * ((x0 + x1) / 2.) + n * ((y0 + y1) / 2.);
    Some(Quad::at(centre, u, (x1 - x0) / 2., (y1 - y0) / 2.))
}
#[cfg(test)]
mod tests {
    use super::*;
    /// Labels and dimensions are placed around the areas a symbol reserves, so nothing of it may stick out of them.
    #[test]
    fn a_symbol_reserves_all_it_covers() {
        let set = Catalog::parse(include_str!("../schema/example.json")).unwrap();
        for def in (0..set.len().1).map(|i| set.own(i)) {
            for (a, b) in [(V(0., 0.), V(18., 9.)), (V(40., 30.), V(40., 4.))] {
                let mut s = Sheet::default();
                // The ends are given on paper; only the branch and the corner are asked for by their place in the plant.
                let c = Component {
                    centre: Some([0.; 3]),
                    ports: [("END-POINT", 0.), ("END-POINT", 0.), ("BRANCH1-POINT", 1.)]
                        .map(|(role, x)| crate::Port {
                            role: role.into(),
                            point: [x, 0., 0.],
                            bore: 4.,
                        })
                        .into(),
                    ..Default::default()
                };
                let (m, out) = ((a + b) * 0.5, (b - a).unit().normal() * 9.);
                // An elbow turns at its corner, the others run straight through.
                let corner = match def.topology {
                    Topology::Angle => V(b.0 + 0.5, a.1 - 3.),
                    _ => m,
                };
                let stand = Stand {
                    at: &|q: Point| corner + out * q[0],
                    x: a,
                    y: b,
                    stem: Some(V(0., -1.)),
                    flat: None,
                    turned: false,
                    welded: [false, false],
                };
                let mark = draw(&mut s, &c, def, "r", &stand, &mut vec![]);
                let points: Vec<V> = s
                    .svg
                    .split("points='")
                    .skip(1)
                    // Pipe that leads up to the symbol keeps labels away as a line.
                    .filter(|t| !t.contains(&format!("stroke-width='{PIPE}'")))
                    .flat_map(|t| t.split('\'').next().unwrap().split(' '))
                    .map(|p| {
                        let (x, y) = p.split_once(',').unwrap();
                        V(x.parse().unwrap(), y.parse().unwrap())
                    })
                    .collect();
                assert!(points.len() > 3);
                for p in points {
                    let spot = Quad::at(p, V(1., 0.), 0.01, 0.01);
                    assert!(
                        s.quads.iter().any(|q| q.hits(&spot, 0.)),
                        "{} {p:?}",
                        def.id
                    );
                    // The leader of the item number starts outside the symbol.
                    assert!(dot(p - mark.label, mark.side) < mark.clear, "{}", def.id);
                }
            }
        }
    }
}
