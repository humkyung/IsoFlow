//! Paper: one A3 sheet per page of a pipeline. Symbols, text and lines have one size on paper whatever the line measures.
#[path = "accessories.rs"]
mod accessories;
#[path = "coupling.rs"]
mod coupling;
#[path = "inline_parts.rs"]
mod inline_parts;
#[path = "layout.rs"]
mod layout;
#[path = "notes.rs"]
mod notes;
#[path = "place.rs"]
mod place;
#[path = "runs.rs"]
mod runs;
#[path = "special.rs"]
mod special;
#[path = "tables.rs"]
mod tables;
#[path = "valves.rs"]
mod valves;
use crate::{graph, Component, Pipeline, Point, Warning};
use place::{Kind, Label, Line, Quad};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fmt::Write,
    ops::{Add, Mul, Sub},
};
const INK: &str = "#16191d";
const WARN: &str = "#b03a1a";
/// Widths of a pipe and of every annotation line.
const PIPE: f64 = 0.55;
const THIN: f64 = 0.18;
/// Text height (em); capitals are 1.9 mm.
const H: f64 = 2.7;
/// Symbols are drawn in units of their own; one is this many millimetres.
const SYMBOL: f64 = 0.42;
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
/// Text and attribute values. Control characters are not allowed in XML 1.0 and would void the whole sheet.
fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\'' => out.push_str("&apos;"),
            '"' => out.push_str("&quot;"),
            c if c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}') => out.push(' '),
            c => out.push(c),
        }
    }
    out
}
/// Advance of a character in em. Rounded Helvetica widths; Hangul and other wide scripts take a full em.
fn advance(c: char) -> f64 {
    match c {
        'i' | 'j' | 'l' => 0.222,
        ' ' | '.' | ',' | '/' | ':' | ';' | '!' | '|' | '\'' | 'I' | 'f' | 't' => 0.278,
        '(' | ')' | '-' | '"' | 'r' | '[' | ']' => 0.345,
        '0'..='9' | '<' | '>' | '+' | '=' | '#' | '_' | '?' => 0.57,
        'm' | 'M' | '%' => 0.86,
        'W' => 0.944,
        'w' => 0.722,
        'A'..='Z' => 0.7,
        'a'..='z' => 0.54,
        c if c as u32 >= 0x1100 => 1.,
        _ => 0.6,
    }
}
fn width(t: &str, h: f64) -> f64 {
    h * t.chars().map(advance).sum::<f64>()
}
/// Shrink a value to its box, then cut it with an ellipsis. Text must never run into the next field.
fn fit(t: &str, h: f64, max: f64) -> (String, f64) {
    let full = width(t, h);
    if full <= max {
        return (t.into(), h);
    }
    let small = (h * max / full).max(h * 0.62);
    if width(t, small) <= max + 1e-6 {
        return (t.into(), small);
    }
    let mut out = String::new();
    for c in t.chars() {
        if width(&out, small) + small * (advance(c) + 0.9) > max {
            break;
        }
        out.push(c)
    }
    (format!("{}...", out.trim_end()), small)
}
/// Break at spaces into at most `lines`; the last line takes the rest and is fitted when drawn.
fn wrap(t: &str, h: f64, max: f64, lines: usize) -> Vec<String> {
    let mut out: Vec<String> = vec![String::new()];
    for word in t.split_whitespace() {
        let last = out.len() - 1;
        let joined = if out[last].is_empty() {
            word.to_owned()
        } else {
            format!("{} {word}", out[last])
        };
        if out.len() == lines || out[last].is_empty() || width(&joined, h) <= max {
            out[last] = joined
        } else {
            out.push(word.to_owned())
        }
    }
    out
}
/// Nominal size as it is spoken: 0.75 is 3/4, 1.5 is 1-1/2.
fn nps(b: f64) -> String {
    let part = [
        (0.125, "1/8"),
        (0.25, "1/4"),
        (0.375, "3/8"),
        (0.5, "1/2"),
        (0.625, "5/8"),
        (0.75, "3/4"),
        (0.875, "7/8"),
    ]
    .into_iter()
    .find(|(v, _)| (b.fract() - v).abs() < 1e-6);
    match part {
        Some((_, t)) if b < 1. => t.into(),
        Some((_, t)) => format!("{}-{t}", b.trunc()),
        None => qty(b),
    }
}
/// `6 x 4` for a part that joins two sizes, the larger first. An outlet is ordered by its header too.
fn size(c: &Component) -> String {
    let mut bores: Vec<f64> = c.ports.iter().map(|p| p.bore).collect();
    if c.kind == "OLET" {
        bores.extend(c.centre_bore)
    }
    // A tee keeps its header before its branch.
    if !matches!(c.kind.as_str(), "TEE" | "CROSS") {
        bores.sort_by(|a, b| b.total_cmp(a))
    }
    let mut out: Vec<String> = vec![];
    for bore in bores {
        let t = nps(bore);
        if !out.contains(&t) {
            out.push(t)
        }
    }
    out.join(" x ")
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
struct Sheet {
    svg: String,
    /// Millimetres per unit of what is drawn now: `SYMBOL` inside a symbol, 1 elsewhere.
    k: f64,
    /// What labels must keep clear of.
    lines: Vec<Line>,
    quads: Vec<Quad>,
    conflicts: usize,
}
impl Default for Sheet {
    fn default() -> Self {
        Sheet {
            svg: String::new(),
            k: 1.,
            lines: vec![],
            quads: vec![],
            conflicts: 0,
        }
    }
}
impl Sheet {
    /// Symbols state their widths for a drawing twice as large.
    fn pen(&self, w: f64) -> f64 {
        if self.k < 1. {
            (w * 520.).round() / 1000.
        } else {
            w
        }
    }
    fn path(&mut self, pts: &[V], w: f64, color: &str, fill: &str) {
        let d = pts.iter().map(|p| p.xy()).collect::<Vec<_>>().join(" ");
        writeln!(
            self.svg,
            "<polyline points='{d}' stroke='{color}' stroke-width='{}' fill='{fill}'/>",
            self.pen(w)
        )
        .unwrap()
    }
    fn line(&mut self, a: V, b: V, w: f64, color: &str) {
        self.path(&[a, b], w, color, "none")
    }
    fn rect(&mut self, p: V, w: f64, h: f64, c: &str) {
        writeln!(
            self.svg,
            "<rect x='{:.3}' y='{:.3}' width='{w:.3}' height='{h:.3}' fill='{c}'/>",
            p.0, p.1
        )
        .unwrap()
    }
    fn circle(&mut self, p: V, r: f64, c: &str, fill: &str) {
        writeln!(
            self.svg,
            "<circle cx='{:.3}' cy='{:.3}' r='{:.3}' fill='{fill}' stroke='{c}' stroke-width='0.22'/>",
            p.0,
            p.1,
            r * self.k
        )
        .unwrap()
    }
    fn text(&mut self, p: V, h: f64, t: &str, c: &str) {
        writeln!(
            self.svg,
            "<text x='{:.3}' y='{:.3}' font-size='{h:.3}' fill='{c}'>{}</text>",
            p.0,
            p.1,
            escape(t)
        )
        .unwrap()
    }
    /// Text about a point. In a symbol it stays readable even where the symbol gets small.
    fn mid(&mut self, p: V, h: f64, t: &str, c: &str) {
        let h = if self.k < 1. {
            (h * self.k).max(1.9)
        } else {
            h
        };
        self.text(p + V(-width(t, h) / 2., 0.35 * h), h, t, c)
    }
    /// A line labels must not cover.
    fn wall(&mut self, a: V, b: V) {
        self.lines.push(Line {
            a,
            b,
            kind: Kind::Pipe,
        })
    }
    fn thin(&mut self, a: V, b: V) {
        self.lines.push(Line {
            a,
            b,
            kind: Kind::Thin,
        })
    }
    fn block(&mut self, q: Quad) {
        self.quads.push(q)
    }
    /// Part of a symbol that sticks out of the pipe.
    fn keep(&mut self, p: V, r: f64) {
        self.block(Quad::at(p, V(1., 0.), r * self.k, r * self.k))
    }
}
pub struct Drawing {
    pub conflicts: usize,
    pub svg: String,
    pub warnings: Vec<Warning>,
}
fn description(c: &Component) -> &str {
    c.label()
}
/// Parts of one row in the bill of materials share description, size and code.
fn material(c: &Component) -> (String, String, String) {
    let code = attr(&c.attributes, "ITEM-CODE")
        .or(c.skey.as_deref())
        .unwrap_or("");
    (description(c).into(), size(c), code.into())
}
fn is_bend(c: &Component) -> bool {
    matches!(c.kind.as_str(), "ELBOW" | "BEND")
}
fn is_line(c: &Component) -> bool {
    !c.kind.starts_with("END-CONNECTION-") && !c.ports.is_empty()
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
/// As few sheets as stay readable: a full sheet first, more of them only if its labels cover each other.
pub fn render_pages(p: &Pipeline) -> Result<Vec<Drawing>, String> {
    let graph = graph::build(p);
    let mut best: Option<(f64, Vec<Drawing>)> = None;
    let mut last = 0;
    for cap in [40, 28, 19, 12] {
        let pages = layout::split(p, &graph, cap);
        if pages.is_empty() {
            return Err("no drawable ports".into());
        }
        if pages.len() == last {
            continue;
        }
        last = pages.len();
        // Cut marks run through all sheets so that a piece has one name.
        let mut cuts = 0;
        let mut cost = (last - 1) as f64 * 1.6;
        let mut drawings = vec![];
        for idx in 0..last {
            let (d, tight) = sheet(p, &graph, &pages, idx, &mut cuts)?;
            cost += d.conflicts as f64 + if tight { 3. } else { 0. };
            drawings.push(d)
        }
        let done = drawings.iter().all(|d| d.conflicts == 0);
        if best.as_ref().is_none_or(|b| cost < b.0) {
            best = Some((cost, drawings))
        }
        if done {
            break;
        }
    }
    Ok(best.expect("at least one attempt").1)
}
/// Farther pipe first broken where a nearer one passes in front of it: pieces to draw, as shares of its length.
fn pieces(all: &[(usize, V, V, f64, f64)], i: usize) -> Vec<(f64, f64)> {
    let (_, a, b, za, zb) = all[i];
    let l = (b - a).len();
    let mut gaps: Vec<(f64, f64)> = all
        .iter()
        .enumerate()
        .filter_map(|(j, &(_, c, d, zc, zd))| {
            if i == j || !place::cross(a, b, c, d) {
                return None;
            }
            let (u, v) = (b - a, d - c);
            let det = u.0 * v.1 - u.1 * v.0;
            let w = c - a;
            let t = (w.0 * v.1 - w.1 * v.0) / det;
            let s = (w.0 * u.1 - w.1 * u.0) / det;
            let r = 1.5 / l;
            let behind = za + (zb - za) * t < zc + (zd - zc) * s - 1.;
            (behind && t > 2. * r && t < 1. - 2. * r).then_some((t - r, t + r))
        })
        .collect();
    gaps.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out = vec![];
    let mut from = 0.;
    for (x, y) in gaps {
        if x > from {
            out.push((from, x))
        }
        from = y.max(from)
    }
    out.push((from, 1.));
    out
}
/// What is to be written at a part: its numbers and its own lines.
struct Remark {
    part: usize,
    at: V,
    side: V,
    clear: f64,
    boxes: Vec<String>,
    lines: Vec<String>,
}
/// The flange on the same sheet that a gasket is listed with.
fn partner(
    p: &Pipeline,
    joints: &HashMap<(usize, usize), &Vec<(usize, usize)>>,
    page: &layout::Page,
    gasket: usize,
) -> Option<usize> {
    (0..p.components[gasket].ports.len())
        .flat_map(|k| joints[&(gasket, k)].iter().map(|t| t.0))
        .filter(|&o| p.components[o].kind == "FLANGE" && page.ids.contains(&o))
        .min()
}
/// Distance towards the viewer.
fn depth([x, y, z]: Point, turn: usize) -> f64 {
    let (x, y) = match turn {
        1 => (-y, x),
        2 => (-x, -y),
        3 => (y, -x),
        _ => (x, y),
    };
    x - y + z
}
/// Direction named by an attribute such as SPINDLE-DIRECTION.
fn heading(name: Option<&str>) -> Option<Point> {
    Some(match name?.trim() {
        "NORTH" => [0., 1., 0.],
        "SOUTH" => [0., -1., 0.],
        "EAST" => [1., 0., 0.],
        "WEST" => [-1., 0., 0.],
        "UP" => [0., 0., 1.],
        "DOWN" => [0., 0., -1.],
        _ => return None,
    })
}
/// One sheet, and whether it is too small for its parts.
fn sheet(
    p: &Pipeline,
    graph: &graph::Graph,
    pages: &[layout::Page],
    idx: usize,
    cut_no: &mut usize,
) -> Result<(Drawing, bool), String> {
    let page = &pages[idx];
    let mut warnings = Vec::new();
    if idx == 0 {
        // Notes from the caller come first: whoever holds only the print must see what it left out.
        warnings.extend(
            p.attributes
                .iter()
                .filter(|(k, v)| k.starts_with("REVIEW-NOTE") && !v.is_empty())
                .map(|(_, v)| Warning::sheet("note", v.clone())),
        );
        warnings.extend(graph.warnings.iter().cloned());
    }
    let mut sheet = Sheet::default();
    let s = &mut sheet;
    let lay = layout::layout(p, graph, page);
    let turn = lay.turn;
    let at = |q: Point| lay.at(q);
    if lay.squeezed {
        warnings.push(Warning::sheet(
            "loop",
            "Loop: pipes too short to read".to_owned(),
        ))
    }
    let mut joints = HashMap::new();
    for j in &graph.joints {
        for port in j {
            joints.insert(*port, j);
        }
    }
    s.svg.push_str("<svg xmlns='http://www.w3.org/2000/svg' width='420mm' height='297mm' viewBox='0 0 420 297' font-family='Helvetica' stroke-linejoin='round' stroke-linecap='round'>\n");
    s.rect(V(0., 0.), 420., 297., "white");
    let north = project([0., 1., 0.], turn).unit();
    let centre = V(24., 24.);
    let tip = centre + north * 7.;
    let base = centre - north * 5.;
    let wing = north.normal() * 2.;
    s.path(
        &[tip, base + wing, centre - north * 3., base - wing, tip],
        THIN,
        INK,
        "white",
    );
    s.path(
        &[tip, base + wing, centre - north * 3., tip],
        THIN,
        INK,
        INK,
    );
    s.mid(tip + north * 3., 3.6, "N", INK);
    s.block(Quad::at(centre, V(1., 0.), 11.5, 11.5));

    let bill = tables::Bill::new(p, page);
    let mut cuts: Vec<(usize, String, f64)> = Vec::new();
    let mut labels: Vec<Label> = vec![];
    let mut texts: Vec<Label> = vec![];
    let mut terminals: Vec<(Point, Vec<String>, bool)> = page
        .links
        .iter()
        .map(|(q, t)| (*q, vec![t.clone()], true))
        .collect();
    let straight: Vec<_> = page
        .ids
        .iter()
        .filter(|&&i| p.components[i].kind == "PIPE")
        .map(|&i| {
            let [a, b] = [0, 1].map(|k| p.components[i].ports[k].point);
            (i, at(a), at(b), depth(a, turn), depth(b, turn))
        })
        .collect();
    let runs = runs::split(p, graph, &page.ids, &lay.feet, &at, turn);
    let falls: HashMap<usize, Point> = runs
        .iter()
        .flat_map(|r| r.pipes.iter().filter_map(|&i| Some((i, r.fall?))))
        .collect();
    let mut bores: BTreeSet<String> = BTreeSet::new();
    let mut levels = BTreeSet::new();
    // Notes at parts wait for the elevations written at the ends.
    let mut remarks: Vec<Remark> = vec![];
    for (i, c) in p.components.iter().enumerate() {
        if !page.ids.contains(&i) {
            continue;
        }
        if c.kind.starts_with("END-CONNECTION-") {
            if let Some(q) = &c.location {
                let head = match c.kind.as_str() {
                    "END-CONNECTION-PIPELINE" => "SEE ISO",
                    "END-CONNECTION-EQUIPMENT" => "CONN. TO",
                    _ => "",
                };
                let name = attr(&c.attributes, "CONNECTION-REFERENCE")
                    .or_else(|| attr(&c.attributes, "PIPELINE-REFERENCE"));
                let mut lines = vec![];
                if let Some(name) = name.filter(|t| !t.is_empty()) {
                    if !head.is_empty() {
                        lines.push(head.to_owned())
                    }
                    lines.push(fit(name, H, 62.).0)
                }
                terminals.push((q.point, lines, c.kind == "END-CONNECTION-PIPELINE"));
            }
            continue;
        }
        if c.kind == "WELD" && !c.ports.is_empty() {
            let q = at(c.ports[0].point);
            if let Some(v) = c.ports.get(1) {
                s.line(q, at(v.point), PIPE, INK);
            }
            s.circle(q, 0.68, INK, INK);
            continue;
        }
        if accessories::known(c) {
            continue;
        }
        if !is_line(c) {
            warnings.push(Warning::of("symbol", c, format!("{} not drawn", c.kind)));
            continue;
        }
        let key = c.skey.as_deref().unwrap_or("");
        let listed = c.in_materials();
        let a = c.ports[0].point;
        let b = c.ports.get(1).map_or(a, |x| x.point);
        let (x, mut y) = (at(a), at(b));
        // An angle valve is one by its shape, whatever type it was exported as.
        let angle = c.ports.len() == 2 && runs::alone(c);
        if c.ports.len() == 1 && c.centre.is_none() {
            // A cap, blind or gauge given by its joint only: draw it outwards from the part it closes.
            let inner = joints[&(i, 0)].iter().find_map(|&(o, k)| {
                let h = &p.components[o];
                if o == i || h.kind == "WELD" {
                    return None;
                }
                h.centre
                    .or_else(|| h.ports.get(1 - k.min(1)).map(|t| t.point))
            });
            // A gauge stands upright if nothing says where the pipe comes from.
            let free = if c.kind == "INSTRUMENT-DIAL" {
                V(0., -1.)
            } else {
                V(1., 0.)
            };
            let d = inner.map_or(free, |q| x - at(q));
            y = x + if d.len() < 1e-6 { V(1., 0.) } else { d.unit() } * 3.2
        }
        let u = (y - x).unit();
        let n = u.normal();
        let m = (x + y) * 0.5;
        // Where the item number points to, from which side, and how far the symbol reaches there.
        let mut label = m;
        let mut side = if n.1 > 0. { n * (-1.) } else { n };
        let mut clear = 2.3;
        writeln!(
            s.svg,
            "<g id='record-{}'{}><title>{}</title>",
            c.line,
            if c.dotted() {
                " stroke-dasharray='1.8 1.4'"
            } else {
                ""
            },
            escape(description(c))
        )
        .unwrap();
        s.k = SYMBOL;
        let mut extra: Vec<String> = vec![];
        let mut body = 2.2;
        // The second end is the one that carries on, so the part is drawn from there.
        let turned = c.ports.len() == 2
            && c.centre.is_none()
            && joints[&(i, 1)].len() > joints[&(i, 0)].len();
        let stem =
            heading(attr(&c.attributes, "SPINDLE-DIRECTION")).map(|d| project(d, turn).unit());
        match c.kind.as_str() {
            "COUPLING" | "FLANGE-BLIND" if coupling::draw(s, c, x, y, turned) => {}
            "CAP" | "PIPE-FIXED" | "INSTRUMENT"
                if !angle && inline_parts::draw(s, c, x, y, c.kind == "CAP" && turned, stem) =>
            {
                // The number goes to the side the operator leaves free.
                if let Some(d) = stem.filter(|_| c.kind == "INSTRUMENT") {
                    if side.0 * d.0 + side.1 * d.1 > 0. {
                        side = side * (-1.)
                    }
                }
            }
            "PIPE" => {
                body = 0.;
                clear = 0.;
                let l = dist(a, b);
                let bore = size(c);
                let mut text = String::new();
                if listed {
                    *cut_no += 1;
                    cuts.push((*cut_no, bore.clone(), l));
                    text = format!("<{cut_no}>");
                }
                let k = straight.iter().position(|t| t.0 == i).unwrap();
                for (f, t) in pieces(&straight, k) {
                    s.line(x + (y - x) * f, x + (y - x) * t, 1.06, INK)
                }
                if !text.is_empty() {
                    texts.push(place::run(x, y, text, bill.tag(i)))
                }
                if let Some(t) = notes::slope(falls.get(&i).copied().unwrap_or(diff(b, a))) {
                    texts.push(place::run(x, y, t, None))
                }
                // The size once, on the longest pipe that has it.
                if !c.dotted() && bores.insert(bore.clone()) {
                    let longest = straight
                        .iter()
                        .filter(|t| size(&p.components[t.0]) == bore && !p.components[t.0].dotted())
                        .max_by(|a, b| (a.2 - a.1).len().total_cmp(&(b.2 - b.1).len()));
                    if let Some(&(_, a, b, ..)) = longest {
                        texts.push(place::run(a, b, format!("{bore}\""), None))
                    }
                }
            }
            "ELBOW" | "BEND" => {
                body = 0.;
                clear = 0.;
                let ctr = c.centre.ok_or("missing bend centre")?;
                let t = at(ctr);
                if dist(a, ctr).min(dist(b, ctr)) < 1e-6 {
                    return Err(format!("degenerate bend at {}", c.line));
                }
                // Straight legs from the welds, rounded only at the corner.
                let round = |q: V| t + (q - t) * (2.5 / (q - t).len().max(1e-9)).min(0.8);
                let (f, g) = (round(x), round(y));
                let mut pts = vec![x];
                for k in 0..=12 {
                    let v = k as f64 / 12.;
                    let w = 1. - v;
                    pts.push(f * (w * w) + t * (2. * w * v) + g * (v * v))
                }
                pts.push(y);
                label = pts[7];
                side = t - (x + y) * 0.5;
                s.path(&pts, 1.06, INK, "none");
                extra.extend(notes::bend(c));
            }
            "TEE" | "CROSS" | "OLET" => {
                body = 0.;
                clear = 0.;
                let centre = at(c.centre.ok_or("missing branch centre")?);
                for port in &c.ports {
                    s.line(centre, at(port.point), 1.06, INK);
                }
                if c.kind == "OLET" {
                    // A saddle on the header.
                    let d = (x - centre).unit();
                    let foot = centre + d * 1.1;
                    s.line(foot - d.normal() * 1.3, foot + d.normal() * 1.3, 1.06, INK)
                }
                label = centre;
                // Away from the branches, on the free side of the header.
                side = c
                    .ports
                    .iter()
                    .fold(V(0., 0.), |v, t| v - (at(t.point) - centre).unit());
                if size(c).contains('x') {
                    extra.push(size(c))
                }
            }
            "FLANGE" => {
                clear = 2.4;
                // The face is the end that meets a gasket, another flange or a valve; the hub is the welded one.
                let welded = |k: usize| {
                    joints[&(i, k)].iter().any(|&(o, _)| {
                        o != i
                            && matches!(
                                p.components[o].kind.as_str(),
                                "PIPE"
                                    | "ELBOW"
                                    | "BEND"
                                    | "TEE"
                                    | "REDUCER-CONCENTRIC"
                                    | "REDUCER-ECCENTRIC"
                                    | "OLET"
                                    | "WELD"
                            )
                    })
                };
                let (hub, face) = if welded(1) && !welded(0) {
                    (y, x)
                } else {
                    (x, y)
                };
                let d = (face - hub).unit();
                let w = d.normal();
                let plate = face - d * 0.35;
                if key.starts_with("FLWN") || key.is_empty() {
                    s.path(
                        &[
                            hub + w * 0.55,
                            plate + w * 1.5,
                            plate - w * 1.5,
                            hub - w * 0.55,
                            hub + w * 0.55,
                        ],
                        0.8,
                        INK,
                        "white",
                    )
                } else {
                    s.line(hub, plate, 1.06, INK);
                    s.line(
                        plate - d * 0.9 + w * 1.2,
                        plate - d * 0.9 - w * 1.2,
                        0.6,
                        INK,
                    )
                }
                s.line(plate + w * 2.3, plate - w * 2.3, 1.35, INK);
                label = plate;
            }
            "GASKET" => {
                clear = 2.6;
                s.line(m + n * 2.1, m - n * 2.1, 0.3, INK);
            }
            "VALVE" if !angle => {
                clear = 2.6;
                valves::draw(s, c, x, y, stem, &mut warnings);
                if let Some(d) = stem {
                    // The number goes to the side the handwheel leaves free.
                    if side.0 * d.0 + side.1 * d.1 > 0. {
                        side = side * (-1.)
                    }
                }
            }
            "REDUCER-CONCENTRIC" | "REDUCER-ECCENTRIC" => {
                let r = c.ports[0].bore / c.ports[1].bore;
                // Without a second size it comes out as a box, and the bill lacks what it reduces to.
                let ink = if (r - 1.).abs() < 1e-6 {
                    warnings.push(Warning::of(
                        "reducer",
                        c,
                        format!("REDUCER line {} same bore at both ends", c.line),
                    ));
                    WARN
                } else {
                    INK
                };
                let l = 2. * r.min(1.);
                let h = 2. * (1. / r).min(1.);
                let flat =
                    heading(attr(&c.attributes, "FLAT-DIRECTION")).map(|d| project(d, turn).unit());
                let z = if c.kind.ends_with("-ECCENTRIC") {
                    let up = flat.unwrap_or(V(0., -1.));
                    let sign = if up.0 * n.0 + up.1 * n.1 > 0. {
                        1.
                    } else {
                        -1.
                    };
                    y + n * ((l - h) * sign)
                } else {
                    y
                };
                s.path(
                    &[x - n * l, x + n * l, z + n * h, z - n * h, x - n * l],
                    0.7,
                    ink,
                    "white",
                );
                extra.push(size(c));
                if c.kind.ends_with("-ECCENTRIC") {
                    if let Some(d) =
                        attr(&c.attributes, "FLAT-DIRECTION").filter(|d| !d.trim().is_empty())
                    {
                        extra.push(format!("FLAT {}", d.trim()))
                    }
                }
            }
            _ => {
                if let Some(a) = special::draw(s, c, &at, turned, y, angle, &mut warnings) {
                    label = a;
                } else {
                    warnings.push(Warning::of(
                        "symbol",
                        c,
                        format!("{} {key} unsupported", c.kind),
                    ));
                    s.line(x, y, 0.8, WARN);
                    s.circle(m, 4.2, WARN, "white");
                    s.mid(m, 4., "?", WARN)
                }
            }
        }
        s.k = 1.;
        s.svg.push_str("</g>\n");
        if let Some(q) = c.centre {
            for pt in &c.ports {
                s.wall(at(q), at(pt.point))
            }
        } else {
            s.wall(x, y)
        }
        if body > 0. {
            s.block(Quad::at(m, u, (y - x).len() / 2., body))
        }
        if c.kind == "PIPE" {
            continue;
        }
        // One arrow for a bolted joint: the flange speaks for its gasket and bolts.
        let mut boxes = Vec::from_iter(bill.tag(i));
        if c.kind == "GASKET" && partner(p, &joints, page, i).is_some() {
            continue;
        }
        if c.kind == "FLANGE" {
            for k in 0..2 {
                for &(g, _) in joints[&(i, k)] {
                    if p.components[g].kind == "GASKET" && partner(p, &joints, page, g) == Some(i) {
                        boxes.extend(bill.tag(g));
                        boxes.extend(bill.bolts(g))
                    }
                }
            }
        }
        boxes.extend(bill.bolts(i));
        boxes.dedup();
        remarks.push(Remark {
            part: i,
            at: label,
            side,
            clear,
            boxes,
            lines: extra,
        })
    }
    // A dot is a butt weld, a short bar a socket or thread. Flange faces and gaskets carry no mark.
    for j in &graph.joints {
        let (i, k) = j[0];
        if !page.ids.contains(&i) || j.len() != 2 {
            continue;
        }
        let parts = [&p.components[j[0].0], &p.components[j[1].0]];
        let bolted = |c: &Component| {
            c.kind == "GASKET"
                || c.kind == "FLANGE-BLIND"
                || c.skey.as_deref().is_some_and(|k| k.ends_with("FL"))
        };
        if parts.iter().any(|c| c.kind == "WELD" || bolted(c))
            || parts.iter().all(|c| c.kind.contains("FLANGE"))
        {
            continue;
        }
        let q = at(p.components[i].ports[k].point);
        let small = parts.iter().any(|c| {
            c.kind != "PIPE"
                && c.skey
                    .as_deref()
                    .is_some_and(|k| k.ends_with("SW") || k.ends_with("SC"))
        });
        if small {
            // A cap has one end and no centre: the bar then follows the part it closes.
            let inner = j.iter().find_map(|&(i, k)| {
                let c = &p.components[i];
                c.centre
                    .or_else(|| c.ports.get(1 - k.min(1)).map(|t| t.point))
            });
            if let Some(inner) = inner {
                let n = (q - at(inner)).unit().normal();
                s.line(q + n * 1.15, q - n * 1.15, 0.4, INK)
            }
        } else {
            s.circle(q, 0.68, INK, INK)
        }
    }
    let axes = lay.axes();
    let middle = V(158., 137.);
    let mut dims: Vec<Label> = vec![];
    for run in &runs {
        for t in &run.spans {
            if (t.b - t.a).len() > 0.5 {
                dims.push(place::dimension(
                    t.a, t.b, t.length, &axes, middle, t.overall,
                ))
            }
        }
        let [a, b] = run.ends;
        for (x, y, l) in s.skew_box(a, b, run.along, turn) {
            dims.push(place::dimension(x, y, l, &axes, middle, false))
        }
    }
    let mut names = accessories::draw(s, p, graph, page, &lay, &mut warnings);
    // A name on many supports is a type, not a tag: written once, as drafters do.
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for name in names.iter().flat_map(|t| &t.2) {
        *seen.entry(name.clone()).or_default() += 1
    }
    let mut written = BTreeSet::new();
    for (.., lines) in &mut names {
        lines.retain_mut(|t| {
            let typical = seen[t] > 3;
            let first = written.insert(t.clone());
            if typical && first {
                t.push_str(" (TYP.)")
            }
            !typical || first
        })
    }
    names.retain(|t| !t.2.is_empty());
    for (q, v, name) in names {
        labels.push(place::note(q, v, 0., vec![], name))
    }
    // An end that is neither closed nor referenced still needs its place in the plant.
    for j in &graph.joints {
        let (i, k) = j[0];
        let c = &p.components[i];
        if j.len() == 1
            && page.ids.contains(&i)
            && !c.dotted()
            && !matches!(c.kind.as_str(), "CAP" | "FLANGE-BLIND" | "WELD")
            && !c.kind.starts_with("INSTRUMENT")
            && !c.kind.starts_with("MISC-COMPONENT")
            && !terminals
                .iter()
                .any(|(q, ..)| dist(*q, c.ports[k].point) < 0.002)
        {
            terminals.push((c.ports[k].point, vec![], false))
        }
    }
    let mut ends: Vec<Label> = vec![];
    for (pt, lines, goes_on) in &terminals {
        let pos = at(*pt);
        // Out of the piping on this sheet.
        let here = |c: &Component| c.ports.iter().position(|t| dist(t.point, *pt) < 0.002);
        let dir = page.ids.iter().find_map(|&k| {
            let c = &p.components[k];
            if !is_line(c) || c.kind == "WELD" || c.dotted() {
                return None;
            }
            let b = here(c)?;
            let v = c
                .centre
                .or_else(|| c.ports.get(1 - b.min(1)).map(|x| x.point))?;
            Some((pos - at(v)).unit())
        });
        // Where the adjoining part itself is drawn, it shows how the line goes on.
        let shown = page
            .ids
            .iter()
            .map(|&k| &p.components[k])
            .any(|c| c.dotted() && here(c).is_some());
        if let (true, false, Some(d)) = (*goes_on, shown, dir) {
            writeln!(s.svg, "<g stroke-dasharray='1.6 1.2'>").unwrap();
            s.line(pos + d * 1.2, pos + d * 8., 0.25, INK);
            s.svg.push_str("</g>\n");
            s.thin(pos + d * 1.2, pos + d * 8.)
        }
        let mut lines = lines.clone();
        lines.extend(notes::position(*pt));
        levels.insert(notes::elevation(pt[2]));
        // Beside the continuation, not over it.
        let away = dir.map_or(V(1., 0.), |d| {
            if *goes_on || shown {
                (d + d.normal() * 0.8).unit()
            } else {
                d
            }
        });
        ends.push(place::note(pos, away, 0.5, vec![], lines))
    }
    for r in remarks {
        let c = &p.components[r.part];
        let mut lines = r.lines;
        // An instrument is known by its tag, not by its description. A gauge may already carry it.
        let shown = |t: &str| c.kind == "INSTRUMENT-DIAL" && special::letters(c) == Some(t);
        if let Some(tag) =
            attr(&c.attributes, "TAG").filter(|t| !t.trim().is_empty() && !shown(t.trim()))
        {
            lines.insert(0, fit(tag.trim(), H, 40.).0)
        }
        // Elevation where the line changes level, once per level.
        if let Some(q) = c
            .centre
            .filter(|_| !c.dotted() && (is_bend(c) || matches!(c.kind.as_str(), "TEE" | "CROSS")))
        {
            let level = notes::elevation(q[2]);
            if c.ports.iter().any(|t| (t.point[2] - q[2]).abs() > 1.)
                && levels.insert(level.clone())
            {
                lines.push(level)
            }
        }
        if !r.boxes.is_empty() || !lines.is_empty() {
            labels.push(place::note(r.at, r.side, r.clear, r.boxes, lines))
        }
    }
    dims.extend(texts);
    dims.extend(ends);
    dims.extend(labels);
    s.place(dims);
    if s.conflicts > 0 {
        warnings.push(Warning::sheet(
            "placement",
            format!("Review {} annotation placements", s.conflicts),
        ))
    }
    let conflicts = s.conflicts;
    tables::frame(s, p, idx, pages.len());
    bill.draw(s);
    tables::cuts(s, &cuts);
    tables::checks(s, &warnings);
    s.svg.push_str("</svg>\n");
    Ok((
        Drawing {
            conflicts,
            svg: sheet.svg,
            warnings,
        },
        lay.scale < 0.93,
    ))
}
