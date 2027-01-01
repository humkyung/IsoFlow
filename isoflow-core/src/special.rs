use super::*;
/// Function letters of an instrument tag, such as `TI` of `TI-0101`.
pub(super) fn letters(c: &Component) -> Option<&str> {
    let tag = attr(&c.attributes, "TAG")
        .filter(|t| !t.trim().is_empty())
        .or(attr(&c.attributes, "ITEM-CODE"))?
        .trim();
    let n = tag
        .find(|v: char| !v.is_ascii_uppercase())
        .unwrap_or(tag.len());
    (1..=4).contains(&n).then(|| &tag[..n])
}
/// `ty` is the symbol to draw and `out` where a part with one end points to.
pub(super) fn draw(
    s: &mut Sheet,
    c: &Component,
    at: &(impl Fn(Point) -> V + ?Sized),
    reverse: bool,
    out: V,
    ty: &str,
    warnings: &mut Vec<Warning>,
) -> Option<V> {
    let key = c.skey.as_deref().unwrap_or("").trim();
    let pts = c.ports.iter().map(|p| at(p.point)).collect::<Vec<_>>();
    let mut x = *pts.first()?;
    let mut y = pts.get(1).copied().unwrap_or(x);
    if matches!(ty, "STUB" | "PAD") {
        y = x;
        x = at(c.centre?)
    }
    if reverse && ty == "PLUG" {
        std::mem::swap(&mut x, &mut y)
    }
    let m = (x + y) * 0.5;
    let mut anchor = m;
    let k = s.k;
    let u = if (y - x).len() < 0.01 {
        V(1., 0.)
    } else {
        (y - x).unit()
    } * k;
    let n = u.normal();
    let p = |a: f64, b: f64| x + (y - x) * a + n * b;
    let col = INK;
    let center = c.centre.map(at).unwrap_or(m);
    let valve = matches!(ty, "ANGLE" | "ANGLE-I" | "3WAY" | "RELIEF");
    if valve {
        anchor = center
    }
    writeln!(
        s.svg,
        "<g data-rest='{}' data-key='{2}' data-mid='{1}' data-type='{ty}'><title>{2} {ty}</title>",
        c.line,
        anchor.xy(),
        escape(key)
    )
    .unwrap();
    match ty {
        "ANGLE" | "ANGLE-I" | "3WAY" | "RELIEF" => {
            // Each leg is a triangle from the corner to its end, as on issued sheets.
            for &q in &pts {
                let d = (q - center).unit();
                let l = (q - center).len().min(14. * k);
                let z = d.normal() * (l * 0.27).min(3.3 * k);
                let b = center + d * l;
                s.line(q, b, 0.94, INK);
                s.path(&[center, b + z, b - z, center], 0.68, col, "white");
            }
            if ty == "RELIEF" {
                // Spring over the body, away from both nozzles.
                let d = pts.iter().fold(V(0., 0.), |v, &q| v - (q - center).unit());
                let d = if d.len() < 0.1 { V(0., -1.) } else { d.unit() } * k;
                let zig = (0..=8)
                    .map(|i| {
                        let side = [0., 1., 0., -1.][i % 4];
                        center + d * (1.5 + i as f64) + d.normal() * (1.8 * side)
                    })
                    .collect::<Vec<_>>();
                s.path(&zig, 0.55, col, "none");
                s.keep(center + d * 6., 3.5)
            } else if ty != "ANGLE" {
                let t = center + V(0., -9.) * k;
                s.line(center, t, 0.5, col);
                s.circle(t, 3., col, "white");
                s.mid(t, 3., "I", col);
                s.keep(t, 3.)
            }
        }
        "STUB" | "PAD" => {
            s.line(x, y, 1.06, INK);
            s.line(x - n * 5., x + n * 5., 0.75, col);
            if ty == "PAD" {
                s.line(p(0.12, -4.), p(0.12, 4.), 1.1, col)
            }
            s.circle(x, 1., INK, INK);
            s.wall(x, y)
        }
        "PLUG" => {
            s.line(x, m, 1., INK);
            for a in [0.15, 0.27, 0.39] {
                s.line(p(a, -2.), p(a + 0.08, 2.), 0.55, col)
            }
            s.path(
                &[
                    p(0.47, -3.3),
                    p(0.8, -3.3),
                    y,
                    p(0.8, 3.3),
                    p(0.47, 3.3),
                    p(0.47, -3.3),
                ],
                0.7,
                col,
                "white",
            )
        }
        "FIG8" | "SPACER" => {
            s.line(x, m - u * 3.1, 0.88, INK);
            s.line(m + u * 3.1, y, 0.88, INK);
            let text = attr(&c.attributes, "TEXT")
                .unwrap_or("")
                .trim()
                .to_ascii_uppercase();
            let t = m + n * 6.5;
            let closed = text == "CLOSED";
            let open = text == "OPEN" || text.starts_with("OPEN SPACER");
            s.line(m + n * 3.1, t, 0.6, col);
            s.circle(m, 3.1, col, if closed { col } else { "white" });
            if !closed && !open {
                s.mid(m, 2.8, "NA", col);
                warnings.push(Warning::of(
                    "state",
                    c,
                    format!("{} line {} state unspecified", key, c.line),
                ))
            }
            if ty == "FIG8" {
                s.circle(t, 3.1, col, if open { col } else { "white" })
            } else {
                s.line(t - u * 2., t + u * 2., 1., col)
            }
            s.keep(t, 3.2);
        }
        "LAP" => {
            for d in [-1., 1.] {
                s.path(
                    &[p(0., d * 2.), p(0.9, d * 2.), p(0.9, d * 5.), p(1., d * 5.)],
                    0.74,
                    col,
                    "none",
                )
            }
        }
        "RETURN" => {
            s.path(&[x, x + n * 7., y + n * 7., y], 0.8, INK, "none");
            s.path(
                &[
                    p(0.15, 5.),
                    p(0.85, 5.),
                    p(0.85, 9.),
                    p(0.15, 9.),
                    p(0.15, 5.),
                ],
                0.6,
                col,
                "white",
            );
            anchor = m + n * 7.;
            s.wall(x + n * 7., y + n * 7.)
        }
        "DIAL" => {
            // It stands on the end of its pipe and goes on from there.
            let d = (if pts.len() > 1 { y } else { out } - x).unit() * k;
            let t = x + d * 11.;
            s.line(x, t, 0.9, col);
            s.circle(t, 5.6, col, "white");
            match letters(c) {
                Some(tag) => s.mid(t, 4.6, tag, col),
                None => s.line(t, t + V(2.4, -2.4) * k, 0.55, col),
            }
            s.wall(x, t);
            s.keep(t, 5.6);
            anchor = t
        }

        "HOSE" | "EXP" => {
            let path = (0..=48)
                .map(|j| {
                    let t = j as f64 / 48.;
                    p(
                        t,
                        if ty == "HOSE" {
                            (t * std::f64::consts::TAU * 2.).sin() * 2.5
                        } else {
                            ((t * 6.).fract() - 0.5).abs() * 10. - 2.5
                        },
                    )
                })
                .collect::<Vec<_>>();
            s.line(x, path[0], 0.7, col);
            s.path(&path, 0.85, col, "none");
            s.line(path[48], y, 0.7, col);
            for t in [0., 1.] {
                s.line(p(t, -3.), p(t, 3.), 0.7, col)
            }
        }
        "SPRINKLER" | "NOZZLE" | "OUT" => {
            s.line(x, m, 0.87, INK);
            s.path(
                &[p(0.5, -3.), p(0.5, 3.), y, p(0.5, -3.)],
                0.64,
                col,
                "white",
            );
            if ty != "OUT" {
                for j in [-1., 0., 1.] {
                    s.line(y, y + u * 3. + n * (j * 3.), 0.46, col)
                }
            }
            if ty == "SPRINKLER" {
                s.line(y - n * 4., y + n * 4., 0.6, col)
            }
        }
        "RED-TEE" | "ELBOLET" | "LAT" => {
            let (r, h) = if c.ports[0].bore >= c.ports[1].bore {
                (4., 2.)
            } else {
                (2., 4.)
            };
            s.path(
                &[p(0., r), p(1., h), p(1., -h), p(0., -r), p(0., r)],
                0.65,
                col,
                "white",
            );
            for &t in pts.iter().skip(2) {
                s.line(m, t, 0.93, INK);
                s.wall(m, t)
            }
            if ty != "RED-TEE" {
                s.line(p(0., -5.), p(0., 5.), 0.8, col)
            }
        }
        "ISO" => {
            s.line(x, y, 1., INK);
            for t in [0.35, 0.65] {
                s.line(p(t, -5.), p(t, 5.), 0.65, col)
            }
            s.line(m - n * 4., m + n * 4., 1.3, col)
        }
        "BELL" => {
            for d in [-1., 1.] {
                s.path(
                    &[
                        p(0., 1.5 * d),
                        p(0.5, 1.5 * d),
                        p(0.78, 2.5 * d),
                        p(1., 5. * d),
                    ],
                    0.7,
                    col,
                    "none",
                )
            }
            s.line(p(1., -5.), p(1., 5.), 0.5, col)
        }
        "TRAP" => {
            s.line(x, m - u * 5., 0.91, INK);
            s.line(m + u * 5., y, 0.91, INK);
            s.path(
                &[m - u * 5., m + n * 4., m + u * 5., m - n * 4., m - u * 5.],
                0.65,
                col,
                "white",
            );
            s.mid(m, 3.4, "T", col)
        }
        _ => {
            s.path(&[x, center, y], 0.9, INK, "none");
            anchor = center;
            let color = if ty == "OTHER" { WARN } else { col };
            let tag = match ty {
                "OTHER" => key,
                "DISC" => "RD",
                "FILTER" => "STR",
                _ => ty,
            };
            s.circle(center, 4.6, color, "white");
            s.mid(center, 2.8, tag, color);
        }
    }
    s.keep(anchor, 4.6);
    s.svg.push_str("</g>");
    Some(anchor)
}
