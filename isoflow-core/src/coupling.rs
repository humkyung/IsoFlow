use super::*;
pub(super) fn draw(s: &mut Sheet, c: &Component, x: V, y: V, reverse: bool) -> bool {
    let k = c.skey.as_deref().unwrap_or("").trim();
    let kind = c.kind.as_str();
    if !matches!(
        (kind, k),
        ("COUPLING", "COSW" | "COCP" | "NRSC") | ("FLANGE-BLIND", "FLBL")
    ) || c.ports.len() != 2
        || (y - x).len() < 0.01
    {
        return false;
    }
    let (x, y) = if reverse && k == "FLBL" {
        (y, x)
    } else {
        (x, y)
    };
    let m = (x + y) * 0.5;
    let u = (y - x).unit();
    let n = u.normal();
    let l = (y - x).len();
    let color = "#095d89";
    writeln!(
        s.svg,
        "<g data-p1='{kind}' data-key='{k}' data-mid='{}'><title>{kind} {k}</title>",
        m.xy()
    )
    .unwrap();
    let v = |a: f64, b: f64| x + u * (l * a) + n * b;
    match k {
        "FLBL" => {
            // Face against the connected port. No pipe continues through the plate.
            let a = v(0.68, 0.);
            s.line(x, a, 0.95, INK);
            s.line(x - n * 6., x + n * 6., 0.75, color);
            s.path(
                &[a - n * 6., y - n * 6., y + n * 6., a + n * 6., a - n * 6.],
                0.55,
                color,
                color,
            );
            s.occupied.push((a, 6.));
        }
        "NRSC" => {
            s.line(x, y, 1.06, INK);
            for t in [0.1, 0.21, 0.79, 0.9] {
                s.line(v(t - 0.045, -2.25), v(t + 0.045, 2.25), 0.58, color)
            }
        }
        _ => {
            s.path(
                &[v(0., 3.), v(1., 3.), v(1., -3.), v(0., -3.), v(0., 3.)],
                0.65,
                color,
                "white",
            );
            s.line(x, y, 0.55, INK);
            for t in [0.22, 0.78] {
                if k == "COSW" {
                    s.line(v(t, -3.), v(t, 3.), 0.72, color)
                } else {
                    for d in [-0.055, 0.055] {
                        s.line(v(t + d - 0.05, -3.), v(t + d + 0.05, 3.), 0.48, color)
                    }
                }
            }
            s.occupied.push((m, 3.6));
        }
    }
    s.svg.push_str("</g>");
    true
}
