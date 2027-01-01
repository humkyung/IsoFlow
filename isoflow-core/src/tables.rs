//! Right-hand tables, the frame and the title strip. Item numbers are given here: grouped by kind, as a fitter picks them.
use super::*;

const LEFT: f64 = 309.;
const RIGHT: f64 = 412.;
/// Text of the tables (em).
const T: f64 = 2.5;
const BILL: (f64, f64) = (8., 160.);
const CUT_TOP: f64 = 160.;
const CHECK_TOP: f64 = 216.;
const STRIP: f64 = 266.;
/// Section of the bill of materials and the letter in front of its item numbers.
fn section(kind: &str) -> (usize, &'static str, &'static str) {
    match kind {
        "PIPE" | "PIPE-FIXED" => (0, "PIPE", ""),
        "FLANGE" | "FLANGE-BLIND" | "LAPJOINT-STUBEND" => (2, "FLANGES", "F"),
        "GASKET" => (3, "GASKETS / BOLTS", "G"),
        "BOLT" => (3, "GASKETS / BOLTS", "B"),
        "ELBOW" | "BEND" | "TEE" | "CROSS" | "OLET" | "TEE-STUB" | "ELBOLET" | "CAP"
        | "COUPLING" | "UNION" => (1, "FITTINGS", ""),
        k if k.starts_with("REDUCER") => (1, "FITTINGS", ""),
        _ => (4, "VALVES / IN-LINE ITEMS", ""),
    }
}
struct Row {
    section: usize,
    title: &'static str,
    letter: &'static str,
    key: (String, String, String),
    count: usize,
    length: f64,
    pipe: bool,
}
pub(super) struct Bill {
    rows: Vec<Row>,
    /// Row of a part, and of the bolts at a part.
    of: BTreeMap<usize, usize>,
    bolts: BTreeMap<usize, usize>,
}
impl Bill {
    pub fn new(p: &Pipeline, page: &layout::Page) -> Bill {
        let mut rows: Vec<Row> = vec![];
        let (mut of, mut bolts) = (BTreeMap::new(), BTreeMap::new());
        let mut add = |kind: &str, key: (String, String, String), count: usize, length: f64| {
            let (section, title, letter) = section(kind);
            let i = rows
                .iter()
                .position(|r| r.key == key && r.letter == letter)
                .unwrap_or_else(|| {
                    rows.push(Row {
                        section,
                        title,
                        letter,
                        key,
                        count: 0,
                        length: 0.,
                        pipe: kind == "PIPE",
                    });
                    rows.len() - 1
                });
            rows[i].count += count;
            rows[i].length += length;
            i
        };
        for &i in &page.ids {
            let c = &p.components[i];
            let quantity = attr(&c.attributes, "BOLT-QUANTITY").and_then(|t| t.trim().parse().ok());
            let host = if c.kind == "BOLT" {
                accessories::host(p, c)
            } else {
                Some(i)
            };
            if let (Some(n), Some(host)) = (quantity.filter(|n| *n > 0), host) {
                // Either a record of its own or lines on the gasket, depending on the writer.
                let get = |k: &str| attr(&c.attributes, k).unwrap_or("").trim().to_owned();
                let name = Some(get("BOLT-ITEM-DESCRIPTION")).filter(|t| !t.is_empty());
                let size = get("BOLT-DIA").parse().map_or(get("BOLT-DIA"), nps);
                // Some writers pad it (`89.0000`). Padded and plain are also one item, not two.
                let length = get("BOLT-LENGTH").parse().map_or(get("BOLT-LENGTH"), qty);
                let row = add(
                    "BOLT",
                    (
                        name.unwrap_or_else(|| "STUD BOLT".into()),
                        format!("{size} x {length}"),
                        get("BOLT-ITEM-CODE"),
                    ),
                    n,
                    0.,
                );
                bolts.insert(host, row);
            }
            if is_line(c) && c.kind != "WELD" && c.in_materials() {
                let l = if c.kind == "PIPE" {
                    dist(c.ports[0].point, c.ports[1].point)
                } else {
                    0.
                };
                let row = add(&c.kind, material(c), 1, l);
                of.insert(i, row);
            }
        }
        // Number by section, keeping the order of the line within one.
        let mut order: Vec<usize> = (0..rows.len()).collect();
        order.sort_by_key(|&i| (rows[i].section, rows[i].letter == "B"));
        let mut place = vec![0; order.len()];
        for (new, &old) in order.iter().enumerate() {
            place[old] = new
        }
        for v in of.values_mut().chain(bolts.values_mut()) {
            *v = place[*v]
        }
        let mut rows: Vec<_> = rows.into_iter().zip(place).collect();
        rows.sort_by_key(|r| r.1);
        Bill {
            rows: rows.into_iter().map(|r| r.0).collect(),
            of,
            bolts,
        }
    }
    fn name(&self, row: usize) -> String {
        format!("{}{}", self.rows[row].letter, row + 1)
    }
    /// Item number of a part, with the letter of its kind. None if it is supplied elsewhere.
    pub fn tag(&self, i: usize) -> Option<String> {
        self.of.get(&i).map(|&r| self.name(r))
    }
    pub fn bolts(&self, i: usize) -> Option<String> {
        self.bolts.get(&i).map(|&r| self.name(r))
    }
    pub fn draw(&self, s: &mut Sheet) {
        heading(s, BILL.0, "BILL OF MATERIALS");
        let head = BILL.0 + 9.2;
        for (x, t) in [
            (LEFT + 2., "NO"),
            (LEFT + 9., "DESCRIPTION"),
            (LEFT + 71., "SIZE"),
        ] {
            s.text(V(x, head), 2.1, t, INK)
        }
        right(s, V(RIGHT - 2., head), 2.1, "QTY");
        s.line(V(LEFT, head + 1.6), V(RIGHT, head + 1.6), THIN, INK);
        let lines: Vec<Vec<String>> = self
            .rows
            .iter()
            .map(|r| wrap(&r.key.0, T, 60., 3))
            .collect();
        let sections = self
            .rows
            .iter()
            .map(|r| r.title)
            .collect::<BTreeSet<_>>()
            .len();
        let need = lines
            .iter()
            .map(|l| l.len() as f64 * 3.1 + 1.5)
            .sum::<f64>()
            + sections as f64 * 4.8;
        // A full table closes up instead of running into the next one.
        let k = ((BILL.1 - head - 3.) / need).min(1.);
        let mut y = head + 1.8;
        let mut title = "";
        for (i, (r, text)) in self.rows.iter().zip(&lines).enumerate() {
            if r.title != title {
                title = r.title;
                y += 4. * k;
                s.text(V(LEFT + 9., y), 2.2 * k, title, INK);
                let w = width(title, 2.2 * k);
                s.line(V(LEFT + 9., y + 0.6), V(LEFT + 9. + w, y + 0.6), 0.12, INK);
                y += 0.8 * k
            }
            y += 3.3 * k;
            s.text(V(LEFT + 2., y), T * k, &(i + 1).to_string(), INK);
            let (t, h) = fit(&r.key.1, T * k, 19.);
            s.text(V(LEFT + 71., y), h, &t, INK);
            let count = if r.pipe {
                format!("{:.1} m", r.length / 1000.)
            } else {
                r.count.to_string()
            };
            right(s, V(RIGHT - 2., y), T * k, &count);
            for (j, line) in text.iter().enumerate() {
                let (t, h) = fit(line, T * k, 60.);
                s.text(V(LEFT + 9., y + j as f64 * 3.1 * k), h, &t, INK)
            }
            y += ((text.len() - 1) as f64 * 3.1 + 1.3) * k
        }
    }
}
fn right(s: &mut Sheet, p: V, h: f64, t: &str) {
    s.text(p - V(width(t, h), 0.), h, t, INK)
}
fn heading(s: &mut Sheet, y: f64, t: &str) {
    s.line(V(LEFT, y), V(RIGHT, y), 0.35, INK);
    s.text(V(LEFT + 2., y + 4.4), 2.9, t, INK);
    s.line(V(LEFT, y + 6.2), V(RIGHT, y + 6.2), THIN, INK)
}
pub(super) fn cuts(s: &mut Sheet, cuts: &[(usize, String, f64)]) {
    heading(s, CUT_TOP, "CUT PIPE LENGTHS");
    let half = (RIGHT - LEFT) / 2.;
    // Ten a column; the second column only when the first is full.
    let columns = if cuts.len() > 10 { 2 } else { 1 };
    for c in 0..columns {
        let x = LEFT + c as f64 * half;
        s.text(V(x + 2., CUT_TOP + 9.4), 2.1, "PIECE", INK);
        right(s, V(x + 27., CUT_TOP + 9.4), 2.1, "LENGTH");
        s.text(V(x + 34., CUT_TOP + 9.4), 2.1, "SIZE", INK)
    }
    for (i, (no, bore, l)) in cuts.iter().enumerate() {
        let x = LEFT + (i / 10) as f64 * half;
        let y = CUT_TOP + 13.4 + (i % 10) as f64 * 3.6;
        s.text(V(x + 2., y), T, &format!("<{no}>"), INK);
        right(s, V(x + 27., y), T, &notes::mm(*l));
        s.text(V(x + 34., y), T, bore, INK)
    }
    let y = CUT_TOP + 53.;
    s.text(V(LEFT + 2., y), T, "TOTAL (mm)", INK);
    let total = notes::mm(cuts.iter().map(|c| c.2.round()).sum());
    right(s, V(LEFT + 27., y), T, &total)
}
pub(super) fn checks(s: &mut Sheet, warnings: &[Warning]) {
    heading(s, CHECK_TOP, "CHECK BEFORE ISSUE");
    let mut y = CHECK_TOP + 10.2;
    // The same remark on several parts is one entry with its number.
    let mut entries: Vec<(&str, usize)> = vec![];
    for w in warnings {
        match entries.iter_mut().find(|e| e.0 == w.message) {
            Some(e) => e.1 += 1,
            None => entries.push((&w.message, 1)),
        }
    }
    for (i, (text, times)) in entries.iter().enumerate() {
        let text = match times {
            1 => (*text).to_owned(),
            n => format!("{text} ({n} x)"),
        };
        let lines = wrap(&text, T, RIGHT - LEFT - 4., 2);
        let rest = entries.len() - i;
        // Keep the last line for the count of what is left out.
        if y + (lines.len() - 1) as f64 * 3.4 > if rest == 1 { STRIP - 1.6 } else { STRIP - 5. } {
            s.text(V(LEFT + 2., y), T, &format!("+ {rest} more"), WARN);
            break;
        }
        for line in lines {
            let (t, h) = fit(&line, T, RIGHT - LEFT - 4.);
            s.text(V(LEFT + 2., y), h, &t, WARN);
            y += 3.4
        }
        y += 0.8
    }
    if warnings.is_empty() {
        s.text(V(LEFT + 2., y), T, "NO OPEN ITEMS", INK)
    }
}
/// Width of the bore cell in the title strip.
const BORE: f64 = 34.;
/// Sizes of the pipe in the line, largest first: a line is taken apart by size when it is checked and bought. Every sheet gives
/// the whole line, like the line number beside it. A line with no pipe of its own takes the sizes of its parts.
/// Sizes that do not fit are counted instead of cut: half a number reads as another size.
fn bores(p: &Pipeline, max: f64) -> String {
    let of = |pipe: bool| {
        let mut out: Vec<f64> = vec![];
        for b in p
            .components
            .iter()
            .filter(|c| !pipe || matches!(c.kind.as_str(), "PIPE" | "PIPE-FIXED"))
            .flat_map(|c| &c.ports)
            .map(|q| q.bore)
        {
            if b > 0. && !out.iter().any(|o| (o - b).abs() < 1e-6) {
                out.push(b)
            }
        }
        out.sort_by(|a, b| b.total_cmp(a));
        out
    };
    let mut sizes = of(true);
    if sizes.is_empty() {
        sizes = of(false)
    }
    if sizes.is_empty() {
        return "-".into();
    }
    let text: Vec<_> = sizes.into_iter().map(nps).collect();
    (1..=text.len())
        .rev()
        .map(|n| match text.len() - n {
            0 => text.join(", "),
            rest => format!("{} +{rest}", text[..n].join(", ")),
        })
        .find(|t| fit(t, 4.6, max).0 == *t)
        .unwrap_or_else(|| text[0].clone())
}
/// Border and title strip.
pub(super) fn frame(s: &mut Sheet, p: &Pipeline, idx: usize, pages: usize) {
    s.path(
        &[
            V(8., 8.),
            V(412., 8.),
            V(412., 289.),
            V(8., 289.),
            V(8., 8.),
        ],
        0.5,
        INK,
        "none",
    );
    s.line(V(LEFT, 8.), V(LEFT, STRIP), 0.35, INK);
    s.line(V(8., STRIP), V(412., STRIP), 0.5, INK);
    s.text(
        V(11., STRIP - 2.),
        2.2,
        "DIMENSIONS IN mm, NOMINAL BORE IN INCHES. NOT TO SCALE.",
        INK,
    );
    let page_no = format!("{:02} / {:02}", idx + 1, pages);
    let head = |k: &str| {
        attr(&p.attributes, k)
            .filter(|t| !t.is_empty())
            .unwrap_or("-")
    };
    let bores = bores(p, BORE - 5.);
    let mut x = 8.;
    for (w, k, v) in [
        (50., "TITLE", "PIPING ISOMETRIC"),
        (90., "LINE NUMBER", p.reference.as_str()),
        (BORE, "NOMINAL BORE", bores.as_str()),
        (32., "PIPING SPEC", head("PIPING-SPEC")),
        (58., "P&ID NO", head("PID-NO")),
        (64., "PROJECT", head("PROJECT-IDENTIFIER")),
        (18., "REV", head("REVISION")),
        (28., "SHEET", page_no.as_str()),
        (30., "STATUS", "REVIEW"),
    ] {
        if x > 8. {
            s.line(V(x, STRIP), V(x, 289.), THIN, INK)
        }
        s.text(V(x + 2.5, STRIP + 5.), 2.1, k, INK);
        let (t, h) = fit(v, 4.6, w - 5.);
        s.text(V(x + 2.5, STRIP + 15.), h, &t, INK);
        x += w
    }
}
