use super::*;
// Alias ISOGEN Symbol Keys pp. 82-85. Keep PCF family and connection suffix separate.
fn family(key: &str) -> &str {
    match key.get(2..) {
        Some("**" | "FL" | "BW" | "SW" | "SC" | "CP" | "PL" | "CL" | "GL") => &key[..2],
        _ => "",
    }
}
/// `stem` is the direction of the spindle on paper, if the PCF gives one.
pub(super) fn draw(
    s: &mut Sheet,
    c: &Component,
    x: V,
    y: V,
    stem: Option<V>,
    warnings: &mut Vec<Warning>,
) {
    let key = c.skey.as_deref().unwrap_or("").trim().to_ascii_uppercase();
    let k = family(&key);
    let m = (x + y) * 0.5;
    let along = (y - x).unit() * s.k;
    let mut u = along;
    if matches!(k, "CK" | "VC") {
        match attr(&c.attributes, "FLOW") {
            Some("2") => u = u * (-1.),
            Some("1") => {}
            _ => warnings.push(Warning::of(
                "flow",
                c,
                format!("{} line {} verify flow", key, c.line),
            )),
        }
    }
    let n = u.normal();
    let z = match stem {
        // Seen along the pipe the spindle would vanish in it.
        Some(d) if (d.0 * n.1 - d.1 * n.0).abs() < 0.9 * s.k => d * s.k,
        _ if n.1 > 0. => n * (-1.),
        _ => n,
    };
    let h = 8f64.min((y - x).len() * 0.42 / s.k);
    let a = m - u * h;
    let b = m + u * h;
    writeln!(
        s.svg,
        "<g data-valve='{}' data-mid='{}'>",
        escape(&key),
        m.xy()
    )
    .unwrap();
    s.line(x, m - along * h, 1.06, INK);
    s.line(m + along * h, y, 1.06, INK);
    let bar = |s: &mut Sheet, p: V| s.line(p + n * 5., p - n * 5., 0.68, INK);
    if matches!(k, "CK" | "VC") {
        // Without a flow the body stands from the first end to the second in the warning colour. It gets no arrow, because
        // that would state a direction nobody gave.
        let known = matches!(attr(&c.attributes, "FLOW"), Some("1" | "2"));
        let col = if known { INK } else { WARN };
        s.path(&[a + n * 5., a - n * 5., b, a + n * 5.], 0.68, col, "white");
        s.line(b + n * 5., b - n * 5., 0.68, col);
        if known && k == "CK" {
            let t = m + u * 1.2;
            s.line(a, t, 0.6, INK);
            s.path(
                &[t - u * 2.3 + n * 1.4, t, t - u * 2.3 - n * 1.4],
                0.6,
                INK,
                "none",
            )
        }
    } else {
        if k == "VY" {
            bar(s, a);
            bar(s, b);
            s.line(a, b, 0.7, INK);
            s.line(m - u * 2.5 + n * 4., m + u * 2.5 - n * 4., 0.74, INK)
        } else {
            s.path(
                &[a + n * 5., a - n * 5., b + n * 5., b - n * 5., a + n * 5.],
                0.68,
                INK,
                "white",
            )
        }
        let tip = m + z * 9.;
        s.wall(m, tip);
        s.line(m, tip, 0.62, INK);
        if k != "VN" {
            s.line(tip - u * 4., tip + u * 4., 0.65, INK)
        }
        match k {
            "VT" | "VV" => {}
            "VG" | "VY" => {
                s.circle(m, 2.25, INK, INK);
                if k == "VG" && description(c).to_ascii_uppercase().contains("GATE") {
                    warnings.push(Warning::of(
                        "mismatch",
                        c,
                        format!("{key}: GLOBE / GATE text"),
                    ))
                }
            }
            "VB" => s.circle(m, 2.6, INK, "white"),
            "VP" => s.path(
                &[
                    m - z * 3.,
                    m + z * 2. + u * 2.4,
                    m + z * 2. - u * 2.4,
                    m - z * 3.,
                ],
                0.6,
                INK,
                INK,
            ),
            "VN" => s.path(
                &[m - u * 1.5, tip, m + u * 1.5, m - u * 1.5],
                0.6,
                INK,
                "white",
            ),
            // Diaphragm valve: a dome over the body.
            "VD" => {
                let dome = (0..=12)
                    .map(|i| {
                        let t = std::f64::consts::PI * i as f64 / 12.;
                        m + u * (h * 0.8 * t.cos()) + z * (4.2 * t.sin())
                    })
                    .collect::<Vec<_>>();
                s.path(&dome, 0.6, INK, "none")
            }
            "VR" => {
                for d in [3., 5., 7.] {
                    let t = m + z * d;
                    s.line(t - u * 2. - z, t + u * 2. + z, 0.55, INK)
                }
            }
            _ => {
                warnings.push(Warning::of("symbol", c, format!("VALVE {key} unverified")));
                s.circle(m, 2., WARN, "white")
            }
        }
    }
    s.svg.push_str("</g>");
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn family_suffix() {
        assert_eq!(family("VG**"), "VG");
        assert_eq!(family("VTFL"), "VT");
        assert_eq!(family("VXYZ"), "");
    }
    #[test]
    fn reverse_check() {
        let mut c = Component {
            skey: Some("CK**".into()),
            ..Default::default()
        };
        let mut results = vec![];
        for f in ["1", "2", "0"] {
            c.attributes = vec![("FLOW".into(), f.into())];
            let mut sheet = Sheet::default();
            let mut w = vec![];
            draw(&mut sheet, &c, V(0., 0.), V(20., 0.), None, &mut w);
            assert_eq!(w.is_empty(), f != "0");
            results.push(sheet.svg)
        }
        assert_ne!(results[0], results[1]);
    }
    /// A check valve whose flow is not given still looks like one. It has no arrow, because the direction is not known.
    #[test]
    fn check_without_flow() {
        let body = |key: &str, flow: &str| {
            let c = Component {
                skey: Some(key.into()),
                attributes: vec![("FLOW".into(), flow.into())],
                ..Default::default()
            };
            let mut sheet = Sheet::default();
            let mut w = vec![];
            draw(&mut sheet, &c, V(0., 0.), V(20., 0.), None, &mut w);
            (sheet.svg, w.len())
        };
        let cone = |s: &str| {
            let line = s.lines().find(|l| l.contains("fill='white'")).unwrap();
            line.split('\'').nth(1).unwrap().to_owned()
        };
        for key in ["CKFL", "CK**", "VC**"] {
            let (known, _) = body(key, "1");
            for flow in ["", "0", "3"] {
                let (svg, warnings) = body(key, flow);
                assert_eq!(warnings, 1, "{key} {flow}");
                assert_eq!(cone(&svg), cone(&known), "{key} {flow}");
                // The pipe on both sides, the cone and the bar behind it.
                assert_eq!(svg.matches("<polyline").count(), 4, "{key} {flow}");
                assert!(svg.contains(WARN) && !svg.contains("<text"), "{key} {flow}");
            }
        }
    }
}
