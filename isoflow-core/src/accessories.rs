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
fn flow(s: &mut Sheet, x: V, u: V, f: &str) {
    let color = "#0063c2";
    s.line(x - u * 6., x + u * 6., 0.8, color);
    for sign in [-1., 1.] {
        if f == "3" || (f == "1" && sign > 0.) || (f == "2" && sign < 0.) {
            let tip = x + u * (6. * sign);
            let b = x + u * (1.6 * sign);
            s.path(
                &[tip, b + u.normal() * 1.8, b - u.normal() * 1.8, tip],
                0.35,
                color,
                color,
            );
        }
    }
}
pub(super) fn draw(
    s: &mut Sheet,
    p: &Pipeline,
    g: &graph::Graph,
    page: &layout::Page,
    at: &impl Fn(Point) -> V,
    turn: usize,
    warnings: &mut Vec<String>,
) {
    for &i in &page.ids {
        let c = &p.components[i];
        if !known(c) {
            continue;
        }
        let k = c.kind.as_str();
        let get = |key: &str| attr(&c.attributes, key).unwrap_or("");
        let warn = || format!("{} line {} unresolved", k, c.line);
        let Some(j) = host(p, c).filter(|j| page.ids.contains(j)) else {
            warnings.push(warn());
            continue;
        };
        let h = &p.components[j];
        let q = c.location.as_ref().unwrap().point;
        let start = h.ports[0].point;
        let mut segs = vec![];
        if let Some(m) = h.centre {
            for (idx, t) in h.ports.iter().enumerate() {
                segs.push(if idx == 0 { (t.point, m) } else { (m, t.point) })
            }
        } else {
            let mut seq = vec![start];
            if h.kind == "PIPE" {
                for (&o, &host) in &g.olet_hosts {
                    if host == j {
                        seq.extend(p.components[o].centre)
                    }
                }
            }
            seq.extend(h.ports.iter().skip(1).map(|t| t.point));
            seq.sort_by(|a, b| dist(start, *a).total_cmp(&dist(start, *b)));
            segs.extend(seq.windows(2).map(|w| (w[0], w[1])));
        }
        let best = segs
            .into_iter()
            .filter_map(|(a, b)| {
                let v = diff(b, a);
                let l = dist(a, b);
                if l < 1e-7 {
                    return None;
                }
                let t = (diff(q, a).iter().zip(v).map(|(x, y)| x * y).sum::<f64>() / (l * l))
                    .clamp(0., 1.);
                let d = dist(q, std::array::from_fn(|i| a[i] + v[i] * t));
                let delta = at(b) - at(a);
                Some((d, at(a) + delta * t, delta.unit()))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        let (d, a, u) = best.unwrap_or((dist(q, start), at(start), V(1., 0.)));
        if d > 1.0 {
            warnings.push(format!("{k} line {} offset {:.1}", c.line, d));
        }
        if k == "FLOW-ARROW" && (best.is_none() || !matches!(get("FLOW"), "1" | "2" | "3")) {
            warnings.push(warn());
            continue;
        }
        let n = u.normal();
        let dir = match get("SUPPORT-DIRECTION") {
            "NORTH" => [0., 1., 0.],
            "SOUTH" => [0., -1., 0.],
            "EAST" => [1., 0., 0.],
            "WEST" => [-1., 0., 0.],
            "UP" => [0., 0., 1.],
            _ => [0., 0., -1.],
        };
        let pref = if k == "SUPPORT" {
            project(dir, turn).unit()
        } else {
            n
        };
        let r = if k == "FLOW-ARROW" { 6.3 } else { 4. };
        let mut x = a + pref * 10.;
        let mut cost = f64::INFINITY;
        for (idx, v) in [
            pref,
            n,
            n * (-1.),
            (n + u).unit(),
            (n - u).unit(),
            (u - n).unit(),
            (u + n).unit() * (-1.),
            u,
            u * (-1.),
        ]
        .into_iter()
        .enumerate()
        {
            for len in [10., 15., 21., 28., 36.] {
                let b = a + v * len;
                let w = s.label_cost(b, r) + s.edge_cost(a, b) + idx as f64 + len;
                if w < cost {
                    cost = w;
                    x = b
                }
            }
        }
        if s.label_cost(x, r) >= 65. {
            warnings.push(format!("{k} line {} placement review", c.line));
        }
        let v = (x - a).unit();
        let z = v.normal();
        write!(
            s.svg,
            "<g id='aux-{}' data-kind='{k}' data-host='{}'><title>{k} {}</title>",
            c.line,
            h.line,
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
            "FLOW-ARROW" => {
                s.line(a, x, 0.23, "#639cc4");
                flow(s, x, u, get("FLOW"))
            }
            "SUPPORT" => {
                s.line(a, x, 0.48, TEAL);
                s.path(
                    &[
                        x - v * 3.,
                        x + z * 3. + v * 2.,
                        x - z * 3. + v * 2.,
                        x - v * 3.,
                    ],
                    0.5,
                    TEAL,
                    "white",
                );
                s.line(x + v * 2. + z * 4., x + v * 2. - z * 4., 0.6, TEAL);
                for i in -1..=1 {
                    let b = x + v * 2. + z * (i as f64 * 2.);
                    s.line(b, b + v * 1.6 - z, 0.35, TEAL)
                }
            }
            "BOLT" => {
                let color = "#a54b0c";
                s.line(a, x, 0.35, color);
                let pts = (0..=6)
                    .map(|i| {
                        let t = i as f64 * std::f64::consts::PI / 3.;
                        x + V(t.cos(), t.sin()) * 3.9
                    })
                    .collect::<Vec<_>>();
                s.path(&pts, 0.55, color, "#fff5df");
                s.mid(x, 2.8, get("BOLT-QUANTITY"), color);
            }
            _ => {
                s.line(a, x, 0.3, DIM);
                s.circle(x, 3., DIM, "white");
                if k.ends_with("CLOSED") {
                    for j in [-1., 1.] {
                        let b = V(2., 2. * j);
                        s.line(x - b, x + b, 0.55, DIM)
                    }
                }
            }
        }
        s.svg.push_str("</g>");
        s.labels.push((x, r));
        s.lines.push((a, x));
    }
}
