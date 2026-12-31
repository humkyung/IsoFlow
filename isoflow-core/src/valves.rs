use super::*;
// Alias ISOGEN Symbol Keys pp. 82-85. Keep PCF family and connection suffix separate.
fn family(key: &str) -> &str {
    match key.get(2..) {
        Some("**" | "FL" | "BW" | "SW" | "SC" | "CP" | "PL" | "CL" | "GL") => &key[..2],
        _ => "",
    }
}
pub(super) fn draw(s: &mut Sheet, c: &Component, x: V, y: V, warnings: &mut Vec<String>) {
    let key = c.skey.as_deref().unwrap_or("").trim().to_ascii_uppercase();
    let k = family(&key);
    let m = (x + y) * 0.5;
    let mut u = (y - x).unit();
    if matches!(k, "CK" | "VC") {
        match attr(&c.attributes, "FLOW") {
            Some("2") => u = u * (-1.),
            Some("1") => {}
            _ => warnings.push(format!("{} line {} verify flow", key, c.line)),
        }
    }
    let n = u.normal();
    let z = if n.1 > 0. { n * (-1.) } else { n };
    let h = 8f64.min((y - x).len() * 0.48);
    let a = m - u * h;
    let b = m + u * h;
    writeln!(
        s.svg,
        "<g data-valve='{}' data-mid='{}'>",
        escape(&key),
        m.xy()
    )
    .unwrap();
    s.line(x, m - (y - x).unit() * h, 0.8, INK);
    s.line(m + (y - x).unit() * h, y, 0.8, INK);
    let bar = |s: &mut Sheet, p: V| s.line(p + n * 5., p - n * 5., 0.68, INK);
    if matches!(k, "CK" | "VC") {
        let flow = attr(&c.attributes, "FLOW");
        if matches!(flow, Some("1" | "2")) {
            s.path(&[a + n * 5., a - n * 5., b, a + n * 5.], 0.68, INK, "white");
            bar(s, b);
            if k == "CK" {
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
            bar(s, a);
            bar(s, b);
            s.line(a, b, 0.8, INK);
            s.circle(m, 4., WARN, "white");
            s.mid(m, 3.4, "CK", WARN)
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
        s.lines.push((m, tip));
        s.line(m, tip, 0.62, INK);
        if k != "VN" {
            s.line(tip - u * 4., tip + u * 4., 0.65, INK)
        }
        match k {
            "VT" | "VV" => {}
            "VG" | "VY" => {
                s.circle(m, 2.25, INK, INK);
                if k == "VG" && description(c).to_ascii_uppercase().contains("GATE") {
                    warnings.push(format!("{key}: GLOBE / GATE text"))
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
            "VR" => {
                for d in [3., 5., 7.] {
                    let t = m + z * d;
                    s.line(t - u * 2. - z, t + u * 2. + z, 0.55, INK)
                }
            }
            _ => {
                warnings.push(format!("VALVE {key} unverified"));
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
            draw(&mut sheet, &c, V(0., 0.), V(20., 0.), &mut w);
            assert_eq!(w.is_empty(), f != "0");
            results.push(sheet.svg)
        }
        assert_ne!(results[0], results[1]);
    }
}
