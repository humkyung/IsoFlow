//! Records without ports: supports, flow arrows, bolts and marked ends. They sit on the pipe they belong to.
use super::*;
pub(super) fn known(c: &Component) -> bool {
    c.ports.is_empty()
        && matches!(
            c.kind.as_str(),
            "BOLT" | "FLOW-ARROW" | "SUPPORT" | "END-POSITION-OPEN" | "END-POSITION-CLOSED"
        )
}
pub(super) fn host(p: &Pipeline, c: &Component) -> Option<usize> {
    let q = c.location.as_ref()?.point;
    let master = attr(&c.attributes, "MASTER-COMPONENT-IDENTIFIER");
    p.components
        .iter()
        .enumerate()
        .filter(|(_, h)| is_line(h) && h.kind != "WELD")
        .min_by_key(|(_, h)| {
            let d = dist(q, layout::foot(q, h));
            let preferred = match c.kind.as_str() {
                "BOLT" => h.kind.contains("FLANGE") || h.kind == "GASKET",
                _ => h.kind == "PIPE",
            };
            (
                master.is_some() && master != attr(&h.attributes, "COMPONENT-IDENTIFIER"),
                (d * 1000.).round() as u64,
                !preferred,
            )
        })
        .map(|(i, _)| i)
}
/// Paper position and pipe direction of a point on `host`, and how far off the pipe it lies in the plant.
fn seat(
    p: &Pipeline,
    g: &graph::Graph,
    j: usize,
    q: Point,
    lay: &layout::Layout,
) -> Option<(f64, V, V)> {
    let at = |q: Point| lay.at(q);
    let h = &p.components[j];
    let start = h.ports[0].point;
    let feet = lay.feet.get(&j).map_or(&[][..], |v| v);
    let foot = layout::foot(q, h);
    if let Some(&t) = feet.iter().find(|t| dist(**t, foot) <= 1.) {
        let u = (at(h.ports[1].point) - at(start)).unit();
        return Some((dist(q, foot), at(t), u));
    }
    let mut segs = vec![];
    if let Some(m) = h.centre {
        segs.extend(h.ports.iter().map(|t| (m, t.point)))
    } else {
        let mut seq = vec![start];
        if h.kind == "PIPE" {
            for (&o, &host) in &g.olet_hosts {
                if host == j {
                    seq.extend(p.components[o].centre)
                }
            }
        }
        seq.extend(feet);
        seq.extend(h.ports.iter().skip(1).map(|t| t.point));
        seq.sort_by(|a, b| dist(start, *a).total_cmp(&dist(start, *b)));
        segs.extend(seq.windows(2).map(|w| (w[0], w[1])));
    }
    segs.into_iter()
        .filter_map(|(a, b)| {
            let v = diff(b, a);
            let l = dist(a, b);
            if l < 1e-7 {
                return None;
            }
            let t =
                (diff(q, a).iter().zip(v).map(|(x, y)| x * y).sum::<f64>() / (l * l)).clamp(0., 1.);
            let d = dist(q, std::array::from_fn(|i| a[i] + v[i] * t));
            let delta = at(b) - at(a);
            // Off the very end of a pipe, where the next fitting is.
            let room = (2.4 / delta.len().max(1e-6)).min(0.5);
            Some((d, at(a) + delta * t.clamp(room, 1. - room), delta.unit()))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
}
/// Draws the records of a sheet. Returns the names of supports with their place and direction.
pub(super) fn draw(
    s: &mut Sheet,
    p: &Pipeline,
    g: &graph::Graph,
    page: &layout::Page,
    lay: &layout::Layout,
    warnings: &mut Vec<Warning>,
) -> Vec<(V, V, Vec<String>)> {
    let (at, turn) = (|q: Point| lay.at(q), lay.turn);
    let mut names: Vec<(V, V, Vec<String>)> = vec![];
    for &i in &page.ids {
        let c = &p.components[i];
        if !known(c) {
            continue;
        }
        let k = c.kind.as_str();
        let get = |key: &str| attr(&c.attributes, key).unwrap_or("");
        let note = |t: String| Warning::of("accessory", c, t);
        let warn = || note(format!("{} line {} unresolved", k, c.line));
        let Some(j) = host(p, c).filter(|j| page.ids.contains(j)) else {
            warnings.push(warn());
            continue;
        };
        let q = c.location.as_ref().unwrap().point;
        let seat = seat(p, g, j, q, lay);
        let (d, a, u) = seat.unwrap_or((dist(q, p.components[j].ports[0].point), at(q), V(1., 0.)));
        if d > 1.0 {
            warnings.push(note(format!("{k} line {} offset {:.1}", c.line, d)));
        }
        if k == "FLOW-ARROW" && (seat.is_none() || !matches!(get("FLOW"), "1" | "2" | "3")) {
            warnings.push(warn());
            continue;
        }
        write!(
            s.svg,
            "<g id='aux-{}' data-kind='{k}' data-host='{}'><title>{k} {}</title>",
            c.line,
            p.components[j].line,
            escape(&match k {
                "BOLT" => format!(
                    "{} x DIA {} L {}",
                    get("BOLT-QUANTITY"),
                    get("BOLT-DIA"),
                    get("BOLT-LENGTH")
                ),
                "SUPPORT" => format!("{} {}", get("NAME"), get("SUPPORT-DIRECTION")),
                _ => get("FLOW").to_owned(),
            })
        )
        .unwrap();
        match k {
            // A solid head on the pipe itself.
            "FLOW-ARROW" => {
                for (sign, shown) in [(1., "13"), (-1., "23")] {
                    if shown.contains(get("FLOW")) {
                        let v = u * sign;
                        let foot = if get("FLOW") == "3" {
                            a + v * 0.3
                        } else {
                            a - v * 1.7
                        };
                        let n = v.normal() * 1.15;
                        s.path(
                            &[foot + v * 3.4, foot + n, foot - n, foot + v * 3.4],
                            0.1,
                            INK,
                            INK,
                        )
                    }
                }
                s.block(place::Quad::at(a, u, 1.9, 1.2))
            }
            "SUPPORT" => {
                let dir = match get("SUPPORT-DIRECTION") {
                    "NORTH" => [0., 1., 0.],
                    "SOUTH" => [0., -1., 0.],
                    "EAST" => [1., 0., 0.],
                    "WEST" => [-1., 0., 0.],
                    "UP" => [0., 0., 1.],
                    _ => [0., 0., -1.],
                };
                let v = project(dir, turn).unit();
                // Along the pipe on paper it would be hidden by it: show it beside.
                let v = if (v.0 * u.1 - v.1 * u.0).abs() < 0.3 {
                    u.normal()
                } else {
                    v
                };
                let z = v.normal();
                let foot = a + v * 2.9;
                s.path(
                    &[a + v * 0.3, foot + z * 1.4, foot - z * 1.4, a + v * 0.3],
                    0.22,
                    INK,
                    "white",
                );
                s.line(foot + z * 2., foot - z * 2., 0.3, INK);
                for i in -1..=1 {
                    let b = foot + z * (i as f64 * 1.3);
                    s.line(b, b + v * 0.8 - z * 0.5, THIN, INK)
                }
                s.block(place::Quad::at(a + v * 2., v, 1.8, 2.));
                let name = [get("NAME"), get("ITEM-CODE")]
                    .into_iter()
                    .find(|t| !t.is_empty())
                    .unwrap_or("");
                let name = fit(name, H, 40.).0;
                let foot = a + v * 4.;
                match names.iter_mut().find(|t| (t.0 - foot).len() < 1.2) {
                    _ if name.is_empty() => {}
                    // Shoe, clamp and pad in one place share an arrow.
                    Some(t) if t.2.contains(&name) => {}
                    Some(t) => t.2.push(name),
                    None => names.push((foot, v, vec![name])),
                }
            }
            // Listed with the material of their joint.
            "BOLT" => {}
            // A cap or blind already shows that the end is closed.
            _ if p.components[j].ports.len() != 2 || p.components[j].kind != "PIPE" => {}
            _ => {
                s.circle(a, 1.1, INK, "white");
                if k.ends_with("CLOSED") {
                    for j in [-1., 1.] {
                        let b = V(0.75, 0.75 * j);
                        s.line(a - b, a + b, 0.22, INK)
                    }
                }
                s.block(place::Quad::at(a, u, 1.2, 1.2))
            }
        }
        s.svg.push_str("</g>\n");
    }
    names
}
