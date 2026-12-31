use super::*;
pub(super) fn draw(s: &mut Sheet, c: &Component, x: V, y: V, reverse: bool) -> bool {
    let k = c.skey.as_deref().unwrap_or("");
    let kind = c.kind.as_str();
    if !matches!(
        (kind, k),
        ("CAP", "KA**")
            | ("PIPE-FIXED", "FPPL" | "FPFL")
            | ("INSTRUMENT", "II**" | "OP" | "SV**" | "CV**")
    ) || c.ports.len() != 2
        || (y - x).len() < 0.01
    {
        return false;
    }
    let (x, y) = if reverse && kind == "CAP" {
        (y, x)
    } else {
        (x, y)
    };
    let m = (x + y) * 0.5;
    let u = (y - x).unit();
    let n = u.normal();
    let l = (y - x).len();
    let color = "#095d89";
    let tag = attr(&c.attributes, "ITEM-CODE").unwrap_or("");
    writeln!(
        s.svg,
        "<g data-p0='{kind}' data-key='{k}'><title>{kind} {k} {}</title>",
        escape(tag)
    )
    .unwrap();
    match kind {
        "CAP" => {
            let r = 4.0_f64.min(l * 0.7);
            let center = y - u * r;
            s.line(x, x + n * r, 0.65, INK);
            s.line(x, x - n * r, 0.65, INK);
            let mut pts = vec![x + n * r];
            for i in 0..=24 {
                let a = std::f64::consts::PI * i as f64 / 24.;
                pts.push(center + n * (a.cos() * r) + u * (a.sin() * r))
            }
            pts.push(x - n * r);
            s.path(&pts, 0.87, color, "white");
            s.occupied.push((center, r));
        }
        "PIPE-FIXED" => {
            s.line(x, y, 1.06, INK);
            for (a, d) in [(x, u), (y, u * (-1.))] {
                if k == "FPFL" {
                    for t in [0., 1.5] {
                        let b = a + d * t;
                        s.line(b - n * 5., b + n * 5., 0.67, color)
                    }
                } else {
                    let b = a + d * 1.2;
                    s.line(b - n * 2.2, b + n * 2.2, 0.6, color)
                }
            }
        }
        _ => {
            s.line(x, y, 0.86, INK);
            match k {
                "II**" => {
                    s.circle(m, 4.6, color, "white");
                    s.mid(m, 3.1, "I", color)
                }
                "OP" => {
                    for sign in [-1., 1.] {
                        s.line(m + n * (1.35 * sign), m + n * (5. * sign), 1.2, color)
                    }
                    s.circle(m + n * 6.2, 1.3, color, "white")
                }
                _ => {
                    let h = 5.0_f64.min(l * 0.43);
                    let a = m - u * h;
                    let b = m + u * h;
                    s.path(
                        &[
                            a + n * 3.6,
                            a - n * 3.6,
                            b + n * 3.6,
                            b - n * 3.6,
                            a + n * 3.6,
                        ],
                        0.6,
                        color,
                        "white",
                    );
                    let z = if n.1 > 0. { n * (-1.) } else { n };
                    let t = m + z * 7.;
                    s.line(m, t, 0.55, color);
                    if k == "CV**" {
                        let pts = (0..=16)
                            .map(|i| {
                                let a = std::f64::consts::PI * i as f64 / 16.;
                                t + u * (4. * a.cos()) + z * (3. * a.sin())
                            })
                            .chain([t + u * 4.])
                            .collect::<Vec<_>>();
                        s.path(&pts, 0.55, color, "white")
                    } else {
                        s.rect(t - V(2.7, 2.7), 5.4, 5.4, color);
                        s.mid(t, 3.1, "S", color)
                    }
                    s.occupied.push((t, 4.));
                }
            }
            s.occupied.push((m, 5.));
        }
    }
    s.svg.push_str("</g>");
    true
}
