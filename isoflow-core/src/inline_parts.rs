use super::*;
/// `stem` is the direction of the spindle on paper, if the PCF gives one.
pub(super) fn draw(
    s: &mut Sheet,
    c: &Component,
    x: V,
    y: V,
    reverse: bool,
    stem: Option<V>,
) -> bool {
    let key = c.skey.as_deref().unwrap_or("").trim();
    let kind = c.kind.as_str();
    let form = if matches!(kind, "CAP" | "INSTRUMENT") {
        crate::symbol::generic(key)
    } else {
        None
    };
    let k = form.as_deref().unwrap_or(key);
    if !matches!(
        (kind, k),
        ("CAP", "KA**")
            | ("PIPE-FIXED", "FPPL" | "FPFL")
            | ("INSTRUMENT", "II**" | "OP" | "SV**" | "CV**" | "MV**")
    ) || !(1..=2).contains(&c.ports.len())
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
    let u = (y - x).unit() * s.k;
    let n = u.normal();
    let l = (y - x).len() / s.k;
    let color = INK;
    let tag = attr(&c.attributes, "ITEM-CODE").unwrap_or("");
    writeln!(
        s.svg,
        "<g data-p0='{kind}' data-key='{0}'><title>{kind} {0} {1}</title>",
        escape(key),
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
            s.keep(center, r);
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
                    // Issued sheets draw the plate as a box with two lines across the flow.
                    let h = 3.8_f64.min(l * 0.36);
                    let at = |a: f64, b: f64| m + u * (h * a) + n * b;
                    s.path(
                        &[
                            at(-1., -4.),
                            at(1., -4.),
                            at(1., 4.),
                            at(-1., 4.),
                            at(-1., -4.),
                        ],
                        0.68,
                        color,
                        "white",
                    );
                    for a in [-0.3, 0.3] {
                        s.line(at(a, -4.), at(a, 4.), 0.68, color)
                    }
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
                    let z = match stem {
                        // Seen along the pipe the spindle would vanish in it.
                        Some(d) if (d.0 * n.1 - d.1 * n.0).abs() < 0.9 * s.k => d * s.k,
                        _ if n.1 > 0. => n * (-1.),
                        _ => n,
                    };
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
                    } else if k == "MV**" {
                        s.circle(t, 2.9, color, "white");
                        s.mid(t, 3.1, "M", color)
                    } else {
                        let r = 2.7 * s.k;
                        s.rect(t - V(r, r), 2. * r, 2. * r, color);
                        s.mid(t, 3.1, "S", "white")
                    }
                    s.keep(t, 4.);
                }
            }
            s.keep(m, 5.);
        }
    }
    s.svg.push_str("</g>");
    true
}
