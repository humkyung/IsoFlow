#[path = "accessories.rs"]
mod accessories;
#[path = "annotate.rs"]
mod annotate;
#[path = "coupling.rs"]
mod coupling;
#[path = "inline_parts.rs"]
mod inline_parts;
#[path = "layout.rs"]
mod layout;
#[path = "leaders.rs"]
mod leaders;
#[path = "special.rs"]
mod special;
#[path = "valves.rs"]
mod valves;
use crate::{graph, Component, Pipeline, Point};
use std::{
    fmt::Write,
    ops::{Add, Mul, Sub},
};
const INK: &str = "#142d42";
const TEAL: &str = "#006d76";
const DIM: &str = "#36596f";
const WARN: &str = "#af411f";
#[derive(Clone, Copy, Default, Debug)]
struct V(f64, f64);
impl Add for V {
    type Output = V;
    fn add(self, b: V) -> V {
        V(self.0 + b.0, self.1 + b.1)
    }
}
impl Sub for V {
    type Output = V;
    fn sub(self, b: V) -> V {
        V(self.0 - b.0, self.1 - b.1)
    }
}
impl Mul<f64> for V {
    type Output = V;
    fn mul(self, k: f64) -> V {
        V(self.0 * k, self.1 * k)
    }
}
impl V {
    fn len(self) -> f64 {
        self.0.hypot(self.1)
    }
    fn unit(self) -> V {
        self * (1. / self.len().max(1e-12))
    }
    fn normal(self) -> V {
        V(-self.1, self.0)
    }

    fn xy(self) -> String {
        format!("{:.3},{:.3}", self.0, self.1)
    }
}
fn diff(a: Point, b: Point) -> Point {
    std::array::from_fn(|i| a[i] - b[i])
}
fn dist(a: Point, b: Point) -> f64 {
    diff(a, b).iter().map(|v| v * v).sum::<f64>().sqrt()
}
fn project([x, y, z]: Point, turn: usize) -> V {
    let (x, y) = match turn {
        1 => (-y, x),
        2 => (-x, -y),
        3 => (y, -x),
        _ => (x, y),
    };
    V((x + y) * 3f64.sqrt() / 2., (x - y) / 2. - z)
}
fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
fn attr<'a>(a: &'a [(String, String)], k: &str) -> Option<&'a str> {
    a.iter().find(|v| v.0 == k).map(|v| v.1.as_str())
}
fn qty(x: f64) -> String {
    format!("{x:.3}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .into()
}
#[derive(Default)]
struct Sheet {
    dimension_edges: Vec<(V, V)>,
    labels: Vec<(V, f64)>,
    lines: Vec<(V, V)>,
    pending: Vec<(V, V, f64, f64)>,
    conflicts: usize,
    svg: String,
    occupied: Vec<(V, f64)>,
}
impl Sheet {
    fn path(&mut self, pts: &[V], w: f64, color: &str, fill: &str) {
        let d = pts.iter().map(|p| p.xy()).collect::<Vec<_>>().join(" ");
        writeln!(
            self.svg,
            "<polyline points='{d}' stroke='{color}' stroke-width='{w}' fill='{fill}'/>"
        )
        .unwrap()
    }
    fn line(&mut self, a: V, b: V, w: f64, color: &str) {
        if color == DIM && [0.19, 0.2, 0.32].contains(&w) {
            self.dimension_edges.push((a, b));
        }
        self.path(&[a, b], w, color, "none")
    }
    fn rect(&mut self, p: V, w: f64, h: f64, c: &str) {
        writeln!(
            self.svg,
            "<rect x='{}' y='{}' width='{w}' height='{h}' fill='{c}'/>",
            p.0, p.1
        )
        .unwrap()
    }
    fn circle(&mut self, p: V, r: f64, c: &str, fill: &str) {
        writeln!(self.svg,"<circle cx='{:.3}' cy='{:.3}' r='{r}' fill='{fill}' stroke='{c}' stroke-width='0.34'/>",p.0,p.1).unwrap()
    }
    fn text(&mut self, p: V, h: f64, t: &str, c: &str) {
        writeln!(
            self.svg,
            "<text x='{:.3}' y='{:.3}' font-size='{h}' fill='{c}'>{}</text>",
            p.0,
            p.1,
            escape(t)
        )
        .unwrap()
    }
    fn mid(&mut self, p: V, h: f64, t: &str, c: &str) {
        self.text(
            p + V(-0.30 * h * t.chars().count() as f64, 0.34 * h),
            h,
            t,
            c,
        )
    }
    fn dimension(&mut self, a: V, b: V, offset: f64, value: f64, shift: f64) {
        let mut u = if (b - a).len() < 1e-8 {
            V(1., 0.)
        } else {
            (b - a).unit()
        };
        let delta = u * shift;
        let n = u.normal() * offset;
        let (x, y) = (a + n, b + n);
        for (q, r) in [(a, x), (b, y)] {
            self.line(q + n.unit() * 2., r + n.unit() * 1.6, 0.19, DIM);
            let k = (u + n.unit()).unit() * 1.45;
            self.line(r - k, r + k, 0.32, DIM);
        }
        self.line(x, y, 0.20, DIM);
        if u.0 < -0.001 || (u.0.abs() < 0.001 && u.1 > 0.) {
            u = u * (-1.)
        }
        let m = (x + y) * 0.5 + n.unit() * 3. + delta;
        let label = qty(value);
        let size = ((x - y).len() / ((label.len() as f64) * 0.67)).clamp(2.65, 3.7);
        writeln!(
            self.svg,
            "<g transform='translate({}) rotate({:.3})'>",
            m.xy(),
            u.1.atan2(u.0).to_degrees()
        )
        .unwrap();
        self.mid(V(0., 0.), size, &label, DIM);
        self.svg.push_str("</g>");
        self.occupied.push((m, 5.));
    }
}
pub struct Drawing {
    pub conflicts: usize,
    pub svg: String,
    pub warnings: Vec<String>,
}
fn description(c: &Component) -> &str {
    attr(&c.attributes, "ITEM-DESCRIPTION").unwrap_or(&c.kind)
}
fn is_bend(c: &Component) -> bool {
    matches!(c.kind.as_str(), "ELBOW" | "BEND")
}
fn is_line(c: &Component) -> bool {
    !c.kind.starts_with("END-CONNECTION-") && !c.ports.is_empty()
}
fn view(points: &[Point]) -> (usize, f64, V) {
    let mut best = (0, 0., V(0., 0.));
    let mut max = -1.;
    for turn in 0..4 {
        let mut lo = V(f64::INFINITY, f64::INFINITY);
        let mut hi = lo * (-1.);
        for &p in points {
            let q = project(p, turn);
            lo = V(lo.0.min(q.0), lo.1.min(q.1));
            hi = V(hi.0.max(q.0), hi.1.max(q.1))
        }
        let size = hi - lo;
        let scale = (216. / size.0.max(0.001)).min(153. / size.1.max(0.001));
        let score = scale * (size.0 * size.1).sqrt();
        if score > max + 1e-5 {
            best = (turn, scale, V(154., 143.) - (lo + hi) * (scale / 2.));
            max = score;
        }
    }
    best
}
pub fn render(p: &Pipeline) -> Result<Drawing, String> {
    let mut sheets = render_pages(p)?;
    if sheets.len() != 1 {
        return Err(format!(
            "{} sheets required; use render_pages",
            sheets.len()
        ));
    }
    Ok(sheets.remove(0))
}
pub fn render_pages(p: &Pipeline) -> Result<Vec<Drawing>, String> {
    let graph = graph::build(p);
    let pages = layout::split(p, &graph);
    if pages.is_empty() {
        return Err("no drawable ports".into());
    }
    let mut drawings = Vec::new();
    for (idx, page) in pages.iter().enumerate() {
        let mut warnings = if idx == 0 {
            graph.warnings.clone()
        } else {
            Vec::new()
        };
        let mut sheet = Sheet::default();
        let s = &mut sheet;
        let (turn, at, closed) = layout::layout(p, &graph, page);
        if closed {
            warnings.push("Loop: proportional layout".to_owned())
        }
        let mut joints = std::collections::HashMap::new();
        for j in &graph.joints {
            for port in j {
                joints.insert(*port, j);
            }
        }
        let end = |i: usize, k: usize| {
            let c = &p.components[i];
            for &(a, _) in joints[&(i, k)] {
                let other = &p.components[a];
                if a != i && (is_bend(other) || other.kind == "TEE") {
                    if let Some(t) = other.centre {
                        return (
                            t,
                            if page.ids.contains(&a) {
                                at(t)
                            } else {
                                let q = c.ports[k].point;
                                at(q) + project(diff(t, q), turn).unit() * 9.
                            },
                        );
                    }
                }
            }
            (c.ports[k].point, at(c.ports[k].point))
        };
        s.svg.push_str("<svg xmlns='http://www.w3.org/2000/svg' width='420mm' height='297mm' viewBox='0 0 420 297' font-family='Helvetica' stroke-linejoin='round' stroke-linecap='round'>");
        s.rect(V(0., 0.), 420., 297., "white");
        s.rect(V(8., 8.), 404., 18., INK);
        s.text(V(14., 20.), 6.6, "ISOFLOW  /  PIPING ISOMETRIC", "white");
        s.text(V(255., 20.), 6., &p.reference, "white");
        s.path(
            &[
                V(8., 8.),
                V(412., 8.),
                V(412., 289.),
                V(8., 289.),
                V(8., 8.),
            ],
            0.45,
            INK,
            "none",
        );
        s.line(V(302., 26.), V(302., 262.), 0.36, INK);
        let north = project([0., 1., 0.], turn);
        let a = V(32., 48.);
        let tip = a + north * 12.;
        let base = a - north * 7.;
        s.path(
            &[
                tip,
                base + north.normal() * 3.,
                a,
                base - north.normal() * 3.,
                tip,
            ],
            0.4,
            TEAL,
            "white",
        );
        s.path(&[tip, base + north.normal() * 3., a, tip], 0.3, TEAL, TEAL);
        s.mid(tip + north * 5., 4.5, "N", TEAL);
        for j in &graph.joints {
            let (i, k) = j[0];
            if !page.ids.contains(&i) {
                continue;
            }
            let pt = at(p.components[i].ports[k].point);
            s.occupied.push((pt, 4.));
        }
        let mut rows: Vec<(String, String, String, usize, f64)> = Vec::new();
        let mut cuts = Vec::new();
        let mut marks = vec![];
        let mut terminals: Vec<(Point, &str)> =
            page.links.iter().map(|(q, t)| (*q, t.as_str())).collect();
        for (i, c) in p.components.iter().enumerate() {
            if !page.ids.contains(&i) {
                continue;
            }
            if c.kind.starts_with("END-CONNECTION-") {
                if let Some(q) = &c.location {
                    terminals.push((
                        q.point,
                        attr(&c.attributes, "CONNECTION-REFERENCE")
                            .or_else(|| attr(&c.attributes, "PIPELINE-REFERENCE"))
                            .unwrap_or("?"),
                    ));
                }
                continue;
            }
            if c.kind == "WELD" && !c.ports.is_empty() {
                let q = at(c.ports[0].point);
                if let Some(v) = c.ports.get(1) {
                    s.line(q, at(v.point), 1.0, INK);
                }
                s.circle(q, 0.93, INK, INK);
                continue;
            }
            if accessories::known(c) {
                continue;
            }
            if !is_line(c) {
                warnings.push(format!("{} not drawn", c.kind));
                continue;
            }
            let key = c.skey.as_deref().unwrap_or("");
            let name = description(c);
            let bore = qty(c.ports[0].bore);
            let code = attr(&c.attributes, "ITEM-CODE").unwrap_or(key);
            let pos = rows
                .iter()
                .position(|r| r.0 == name && r.1 == bore && r.2 == code)
                .unwrap_or_else(|| {
                    rows.push((name.into(), bore.clone(), code.into(), 0, 0.));
                    rows.len() - 1
                });
            let row = &mut rows[pos];
            row.3 += 1;
            let a = c.ports[0].point;
            let b = c.ports.get(1).map_or(a, |x| x.point);
            let (x, y) = (at(a), at(b));
            let u = (y - x).unit();
            let n = u.normal();
            let m = (x + y) * 0.5;
            let mut label = m;
            let mut side = n;
            writeln!(
                s.svg,
                "<g id='record-{}'><title>{}</title>",
                c.line,
                escape(name)
            )
            .unwrap();
            if c.ports.len() >= 2 && !is_bend(c) && c.kind != "TEE" && c.kind != "CROSS" {
                let (aa, bb) = (end(i, 0), end(i, 1));
                let offset = if u.0.abs() < 0.01 {
                    if u.1 < 0. {
                        22.
                    } else {
                        -22.
                    }
                } else if u.1 > 0.01 {
                    22.
                } else {
                    -22.
                };
                s.pending.push((aa.1, bb.1, offset, dist(aa.0, bb.0)));
                side = n * (-offset.signum());
                if u.0.abs() < 0.01 {
                    side = V(-1., 0.)
                }
            }
            match c.kind.as_str() {
                "COUPLING" | "FLANGE-BLIND"
                    if coupling::draw(
                        s,
                        c,
                        x,
                        y,
                        c.ports.len() == 2 && joints[&(i, 1)].len() > joints[&(i, 0)].len(),
                    ) => {}
                "CAP" | "PIPE-FIXED" | "INSTRUMENT"
                    if inline_parts::draw(
                        s,
                        c,
                        x,
                        y,
                        c.kind == "CAP"
                            && c.ports.len() == 2
                            && joints[&(i, 1)].len() > joints[&(i, 0)].len(),
                    ) => {}
                "PIPE" => {
                    let l = dist(a, b);
                    row.4 += l;
                    cuts.push((
                        attr(&c.attributes, "COMPONENT-IDENTIFIER")
                            .map_or_else(|| (i + 1).to_string(), String::from),
                        bore,
                        l,
                    ));
                    s.line(x, y, 1.06, INK);
                }
                "ELBOW" | "BEND" => {
                    let ctr = c.centre.ok_or("missing bend centre")?;
                    let t = at(ctr);
                    let r1 = dist(a, ctr);
                    let r2 = dist(b, ctr);
                    if r1.min(r2) < 1e-6 {
                        return Err(format!("degenerate bend at {}", c.line));
                    }
                    let weight = dist(a, b) / (2. * (r1 * r2).sqrt());
                    let mut pts = vec![];
                    for k in 0..=36 {
                        let f = k as f64 / 36.;
                        let h = 1. - f;
                        let w = 2. * weight * h * f;
                        pts.push((x * (h * h) + t * w + y * (f * f)) * (1. / (h * h + w + f * f)))
                    }
                    label = pts[18];
                    side = (t - label).unit();
                    s.path(&pts, 1.06, INK, "none");
                }
                "TEE" | "CROSS" | "OLET" | "VALVE-3WAY" | "VALVE-4WAY" => {
                    let centre = at(c.centre.ok_or("missing branch centre")?);
                    for port in &c.ports {
                        s.line(centre, at(port.point), 1.06, INK);
                        s.circle(at(port.point), 0.85, INK, INK)
                    }
                    s.circle(centre, 1.22, INK, INK);
                    label = centre;
                    side = V(-1., 0.);
                }
                "FLANGE" | "GASKET" => {
                    s.line(x, y, 0.74, INK);
                    let gap = if c.kind == "GASKET" { 0.5 } else { 1.25 };
                    for d in [-gap, gap] {
                        let mid = m + u * d;
                        s.line(mid - n * 6., mid + n * 6., 0.78, INK)
                    }
                }
                "VALVE" => {
                    valves::draw(s, c, x, y, &mut warnings);
                }
                "REDUCER-CONCENTRIC" | "REDUCER-ECCENTRIC" => {
                    let r = c.ports[0].bore / c.ports[1].bore;
                    let l = 4. * r.min(1.);
                    let h = 4. * (1. / r).min(1.);
                    let z = if c.kind.ends_with("-ECCENTRIC") {
                        y + n * (l - h)
                    } else {
                        y
                    };
                    s.lines
                        .extend([(x - n * l, z - n * h), (x + n * l, z + n * h)]);
                    s.path(
                        &[x - n * l, x + n * l, z + n * h, z - n * h, x - n * l],
                        0.62,
                        INK,
                        "white",
                    );
                }
                _ => {
                    if let Some(a) = special::draw(
                        s,
                        c,
                        &at,
                        c.ports.len() == 2 && joints[&(i, 1)].len() > joints[&(i, 0)].len(),
                        &mut warnings,
                    ) {
                        label = a;
                    } else {
                        warnings.push(format!("{} {key} unsupported", c.kind));
                        s.line(x, y, 0.5, WARN);
                        s.circle(m, 3.5, WARN, "white");
                        s.mid(m, 4., "?", WARN)
                    }
                }
            }
            s.svg.push_str("</g>");
            for k in 0..=12 {
                s.occupied.push((x + (y - x) * (k as f64 / 12.), 2.8))
            }
            if let Some(q) = c.centre {
                for pt in &c.ports {
                    s.lines.push((at(q), at(pt.point)))
                }
            } else {
                s.lines.push((x, y))
            }
            if matches!(c.kind.as_str(), "VALVE" | "FLANGE" | "GASKET") {
                s.occupied.push((m, 6.));
            }
            marks.push((label, side, (pos + 1).to_string()));
        }
        for j in &graph.joints {
            let (i, k) = j[0];
            if !page.ids.contains(&i) {
                continue;
            }
            let c = &p.components[i];
            if j.len() == 2 && j.iter().any(|(a, _)| is_bend(&p.components[*a])) {
                s.circle(at(c.ports[k].point), 0.93, INK, INK)
            }
        }
        s.labels.push((V(32., 48.), 16.));

        s.place_dimensions();
        for (i, (pt, _)) in terminals.iter().enumerate() {
            let pos = at(*pt);
            let dir = graph
                .terminals
                .iter()
                .find_map(|(&id, &idx)| {
                    let c = &p.components[idx];
                    if c.location.as_ref()?.point != *pt {
                        return None;
                    }
                    let (a, b) = graph.joints[id][0];
                    let cmp = &p.components[a];
                    let inner = cmp
                        .centre
                        .or_else(|| cmp.ports.get(1 - b.min(1)).map(|t| t.point))?;
                    Some((pos - at(inner)).unit())
                })
                .unwrap_or(V(1., 0.));
            let dir = if i < page.links.len() {
                page.ids
                    .iter()
                    .find_map(|&k| {
                        let c = &p.components[k];
                        if !is_line(c) || c.kind == "WELD" {
                            return None;
                        }
                        let b = c.ports.iter().position(|t| dist(t.point, *pt) < 0.002)?;
                        let v = c
                            .centre
                            .or_else(|| c.ports.get(1 - b.min(1)).map(|x| x.point))?;
                        Some((pos - at(v)).unit())
                    })
                    .unwrap_or(dir)
            } else {
                dir
            };
            s.callout(pos, dir, &letter(i), true);
        }
        s.arrange(&marks);
        let header = |s: &mut Sheet, y: f64, t: &str| {
            s.rect(V(302.3, y), 109.4, 11., "#dfedef");
            s.text(V(307., y + 7.5), 4.3, t, INK)
        };
        accessories::draw(s, p, &graph, page, &at, turn, &mut warnings);
        if rows.len() > 7 || cuts.len() > 6 || terminals.len() > 8 {
            return Err("sheet capacity exceeded; split pipeline before rendering".into());
        }
        header(s, 26., "01   BILL OF MATERIALS");
        for (x, t) in [
            (307., "NO"),
            (317., "NPS"),
            (330., "DESCRIPTION"),
            (387., "QTY"),
        ] {
            s.text(V(x, 44.), 3.25, t, TEAL)
        }
        for (i, (name, bore, _, count, l)) in rows.iter().enumerate() {
            let y = 54. + i as f64 * (56. / rows.len() as f64).min(12.);
            s.line(V(306., y - 6.), V(408., y - 6.), 0.16, "#aac2cb");
            s.text(V(308., y), 3.5, &(i + 1).to_string(), TEAL);
            s.text(V(317., y), 3.5, bore, INK);
            s.text(
                V(330., y),
                3.45,
                &name.chars().take(26).collect::<String>(),
                INK,
            );
            s.text(
                V(387., y),
                3.45,
                &if *l > 0. {
                    format!("{} m", qty(l / 1000.))
                } else {
                    format!("{count} EA")
                },
                INK,
            );
        }
        header(s, 113., "02   PIPE CUT LENGTHS");
        for (x, t) in [(307., "ID"), (327., "NPS"), (364., "LENGTH / mm")] {
            s.text(V(x, 131.), 3.25, t, TEAL)
        }
        for (i, (id, bore, l)) in cuts.iter().enumerate() {
            let y = 140. + i as f64 * (40. / cuts.len() as f64).min(12.);
            s.text(V(308., y), 3.5, id, INK);
            s.text(V(327., y), 3.5, bore, INK);
            s.text(V(364., y), 3.5, &qty(*l), INK)
        }
        s.line(V(307., 179.), V(406., 179.), 0.25, TEAL);
        s.text(V(307., 185.), 3.6, "TOTAL", TEAL);
        s.text(
            V(364., 185.),
            3.6,
            &qty(cuts.iter().map(|c| c.2).sum()),
            TEAL,
        );
        header(s, 190., "03   CONNECTIONS");
        for (i, (q, r)) in terminals.iter().enumerate() {
            let y = 207. + i as f64 * (45. / terminals.len() as f64).min(15.);
            s.text(
                V(307., y),
                3.35,
                &format!("{}   {}", letter(i), r.chars().take(39).collect::<String>()),
                INK,
            );
            if terminals.len() <= 4 {
                s.text(
                    V(315., y + 5.6),
                    3.45,
                    &format!("E {}   N {}   EL {}", qty(q[0]), qty(q[1]), qty(q[2])),
                    DIM,
                )
            }
        }
        if s.conflicts > 0 {
            warnings.push(format!("Review {} annotation placements", s.conflicts))
        }
        if let Some(w) = warnings.first() {
            s.rect(V(305., 249.), 104., 10., "#fff1e8");
            s.text(
                V(308., 256.),
                3.35,
                &format!("CHECK   {}", w.chars().take(44).collect::<String>()),
                WARN,
            )
        }
        s.rect(V(8.3, 262.), 403.4, 26.7, "#eff5f6");
        s.line(V(8., 262.), V(412., 262.), 0.55, INK);
        let page_no = format!("{:02} / {:02}", idx + 1, pages.len());
        for (x, k, v) in [
            (14., "LINE NUMBER", p.reference.as_str()),
            (
                108.,
                "PROJECT",
                attr(&p.attributes, "PROJECT-IDENTIFIER").unwrap_or("-"),
            ),
            (
                185.,
                "PIPING SPEC",
                attr(&p.attributes, "PIPING-SPEC").unwrap_or("-"),
            ),
            (253., "SCALE", "NTS"),
            (308., "SHEET", page_no.as_str()),
            (365., "STATUS", "REVIEW"),
        ] {
            if x > 14. {
                s.line(V(x - 6., 262.), V(x - 6., 289.), 0.24, DIM)
            }
            s.text(V(x, 270.), 3.3, k, TEAL);
            s.text(V(x, 282.), 6., v, INK)
        }
        s.text(
            V(15., 254.),
            3.2,
            "DIMENSIONS IN mm    /    NOMINAL BORE IN INCHES",
            DIM,
        );
        s.svg.push_str("</svg>");
        drawings.push(Drawing {
            svg: sheet.svg,
            warnings,
            conflicts: sheet.conflicts,
        });
    }
    Ok(drawings)
}
fn letter(i: usize) -> String {
    ((b'A' + (i % 26) as u8) as char).to_string()
}
