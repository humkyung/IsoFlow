//! Label placement. Every label offers candidates and the sheet keeps the combination that covers the least:
//! text never on text or on a pipe if it can be avoided, leaders and dimension lines crossing as little as possible.
use super::*;

/// Oriented rectangle: centre, direction, half sizes along and across. A line is one without height.
#[derive(Clone, Copy, Debug)]
pub(super) struct Quad {
    c: V,
    u: V,
    w: f64,
    h: f64,
}
impl Quad {
    pub fn at(c: V, u: V, w: f64, h: f64) -> Quad {
        Quad { c, u, w, h }
    }
    /// Upright box from its top left corner.
    pub fn from(x: f64, y: f64, w: f64, h: f64) -> Quad {
        Quad::at(V(x + w / 2., y + h / 2.), V(1., 0.), w / 2., h / 2.)
    }
    fn reach(&self, axis: V) -> f64 {
        self.w * dot(self.u, axis).abs() + self.h * dot(self.u.normal(), axis).abs()
    }
    /// Closer than `gap` on every separating axis.
    pub fn hits(&self, o: &Quad, gap: f64) -> bool {
        let d = o.c - self.c;
        [self.u, self.u.normal(), o.u, o.u.normal()]
            .into_iter()
            .all(|x| dot(d, x).abs() < self.reach(x) + o.reach(x) + gap)
    }
    fn inside(&self, lo: V, hi: V) -> bool {
        let (x, y) = (self.reach(V(1., 0.)), self.reach(V(0., 1.)));
        self.c.0 - x >= lo.0 && self.c.0 + x <= hi.0 && self.c.1 - y >= lo.1 && self.c.1 + y <= hi.1
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Kind {
    /// Pipe or symbol centre line.
    Pipe,
    /// Dimension line.
    Dim,
    /// Extension line of a dimension.
    Ext,
    Lead,
    /// Hatch, continuation and other reference lines.
    Thin,
}
#[derive(Clone, Copy, Debug)]
pub(super) struct Line {
    pub a: V,
    pub b: V,
    pub kind: Kind,
}
impl Line {
    fn quad(&self) -> Quad {
        let v = self.b - self.a;
        Quad::at((self.a + self.b) * 0.5, v.unit(), v.len() / 2., 0.)
    }
}
fn dot(a: V, b: V) -> f64 {
    a.0 * b.0 + a.1 * b.1
}
pub(super) fn cross(a: V, b: V, c: V, d: V) -> bool {
    let side = |x: V, y: V, p: V| dot((y - x).normal(), p - x);
    side(a, b, c) * side(a, b, d) < -1e-6 && side(c, d, a) * side(c, d, b) < -1e-6
}
/// Two parallel lines so close that they read as one.
fn rides(l: &Line, m: &Line) -> bool {
    let (u, v) = (l.b - l.a, m.b - m.a);
    if u.len() < 0.5 || v.len() < 0.5 || dot(u.unit().normal(), v.unit()).abs() > 0.05 {
        return false;
    }
    let (u, n) = (u.unit(), u.unit().normal());
    let (p, q) = (dot(m.a - l.a, u), dot(m.b - l.a, u));
    dot(m.a - l.a, n).abs().min(dot(m.b - l.a, n).abs()) < 1.7
        && p.max(q).min((l.b - l.a).len()) - p.min(q).max(0.) > 1.2
}
fn line_line(l: &Line, m: &Line) -> f64 {
    use Kind::*;
    let mut cost = 0.;
    if cross(l.a, l.b, m.a, m.b) {
        cost += match (l.kind, m.kind) {
            (Lead, Lead) => 30.,
            (Lead, Pipe) | (Pipe, Lead) => 24.,
            (Dim | Ext, Pipe) | (Pipe, Dim | Ext) => 15.,
            (Dim, Dim) => 10.,
            (Lead, _) | (_, Lead) => 7.,
            (Pipe, Pipe) => 0.,
            _ => 4.,
        }
    }
    if l.kind != Pipe || m.kind != Pipe {
        let weight = match (l.kind, m.kind) {
            (Ext, Ext) | (Thin, Thin) => 0.,
            (Pipe, _) | (_, Pipe) | (Dim, Dim) => 70.,
            _ => 35.,
        };
        if weight > 0. && rides(l, m) {
            cost += weight
        }
    }
    cost
}
fn line_quad(l: &Line, q: &Quad, gap: f64) -> f64 {
    if !l.quad().hits(q, gap) {
        return 0.;
    }
    match l.kind {
        Kind::Pipe => 110.,
        Kind::Dim | Kind::Lead => 80.,
        Kind::Ext | Kind::Thin => 45.,
    }
}
/// How a chosen candidate is drawn.
#[derive(Clone, Copy, Debug)]
pub(super) enum How {
    /// Offset of the dimension line and slide of its text along it.
    Dim(V, f64),
    /// Text centre and reading direction.
    Along(V, V),
    /// Arrow tip, knee, and the top left corner of the block.
    Lead(V, V, V),
}
#[derive(Clone, Debug)]
pub(super) struct Cand {
    quads: Vec<Quad>,
    lines: Vec<Line>,
    cost: f64,
    how: How,
    lo: V,
    hi: V,
}
impl Cand {
    fn new(quads: Vec<Quad>, lines: Vec<Line>, cost: f64, how: How) -> Cand {
        let mut lo = V(f64::INFINITY, f64::INFINITY);
        let mut hi = lo * (-1.);
        let mut grow = |p: V| {
            lo = V(lo.0.min(p.0), lo.1.min(p.1));
            hi = V(hi.0.max(p.0), hi.1.max(p.1))
        };
        for q in &quads {
            let r = V(q.reach(V(1., 0.)), q.reach(V(0., 1.)));
            grow(q.c - r);
            grow(q.c + r)
        }
        for l in &lines {
            grow(l.a);
            grow(l.b)
        }
        Cand {
            quads,
            lines,
            cost,
            how,
            lo,
            hi,
        }
    }
}
/// What is written; the candidate only says where.
#[derive(Clone, Debug)]
pub(super) enum Text {
    Dim(V, V, String),
    /// Text beside a pipe, then an item box.
    Run(String, Option<String>),
    /// Item boxes in a row above plain lines.
    Note(Vec<String>, Vec<String>),
}
pub(super) struct Label {
    pub text: Text,
    pub cands: Vec<Cand>,
}
/// A leader over a symbol of a set costs this on top: its operator may be larger than any of ours.
const OVER_LARGE: f64 = 90.;
const LO: V = V(10., 10.);
const HI: V = V(306., 261.);
const PITCH: f64 = 3.5;
const BOX: f64 = 3.5;
fn box_width(t: &str) -> f64 {
    (width(t, H) + 1.3).max(BOX)
}
/// Reading direction: left to right, or upwards.
fn readable(u: V) -> V {
    if u.0 < -0.001 || (u.0.abs() < 0.001 && u.1 > 0.) {
        u * (-1.)
    } else {
        u
    }
}
/// Dimension of a run. `axes` are the plant axes on paper: extension lines follow them, not the paper normal.
/// `overall` lengths go outside the string that divides them.
pub(super) fn dimension(a: V, b: V, value: f64, axes: &[V], middle: V, overall: bool) -> Label {
    const INNER: [(f64, f64); 7] = [
        (13., 0.),
        (18., 1.2),
        (9.5, 2.),
        (24., 2.6),
        (31., 4.),
        (39., 6.),
        (48., 8.),
    ];
    const OUTER: [(f64, f64); 6] = [
        (18., 0.),
        (24., 1.2),
        (31., 2.6),
        (13., 4.),
        (39., 5.),
        (48., 7.),
    ];
    let lanes: &[_] = if overall { &OUTER } else { &INNER };
    let label = notes::mm(value);
    let (l, u) = ((b - a).len(), (b - a).unit());
    let w = width(&label, H);
    let mut cands = vec![];
    let sides: Vec<V> = axes
        .iter()
        .flat_map(|&x| [x, x * (-1.)])
        .filter(|x| dot(u.normal(), *x).abs() > 0.55)
        .collect();
    let read = readable(u);
    let up = {
        let n = read.normal();
        if n.1 > 0. || (n.1.abs() < 1e-9 && n.0 > 0.) {
            n * (-1.)
        } else {
            n
        }
    };
    for side in sides {
        // Outside of the figure, where nothing else is.
        let inward = dot(side, middle - (a + b) * 0.5) > 0.;
        for &(lane, near) in lanes {
            let off = side * lane;
            let (x, y) = (a + off, b + off);
            let far = l / 2. + w / 2. + 1.6;
            let slides: Vec<(f64, f64)> = if l > w + 1.4 {
                let free = (l - w) / 2. - 0.8;
                vec![(0., 0.), (free.min(l / 4.), 3.), (-free.min(l / 4.), 3.)]
            } else {
                vec![(far, 5.), (-far, 5.), (far + 5., 7.), (-far - 5., 7.)]
            };
            for (slide, extra) in slides {
                let c = (x + y) * 0.5 + u * slide + up * 1.65;
                let mut lines = vec![
                    Line {
                        a: x,
                        b: y,
                        kind: Kind::Dim,
                    },
                    Line {
                        a: a + side * 1.6,
                        b: x + side,
                        kind: Kind::Ext,
                    },
                    Line {
                        a: b + side * 1.6,
                        b: y + side,
                        kind: Kind::Ext,
                    },
                ];
                if l <= w + 1.4 {
                    let end = (x + y) * 0.5 + u * (slide + slide.signum() * w / 2.);
                    lines.push(Line {
                        a: if slide > 0. { y } else { x },
                        b: end,
                        kind: Kind::Dim,
                    })
                }
                cands.push(Cand::new(
                    vec![Quad::at(c, read, w / 2. + 0.3, 1.15)],
                    lines,
                    near + extra + if inward { 6. } else { 0. },
                    How::Dim(off, slide),
                ))
            }
        }
    }
    Label {
        text: Text::Dim(a, b, label),
        cands,
    }
}
/// Text along a pipe, such as its cut mark and item number; led out if the pipe is too short.
pub(super) fn run(a: V, b: V, text: String, tag: Option<String>) -> Label {
    let (l, u) = ((b - a).len(), (b - a).unit());
    let read = readable(u);
    let tagged = tag.as_deref().map_or(0., |t| box_width(t) + 0.8);
    let w = width(&text, H) + tagged;
    let half = if tag.is_some() { BOX / 2. } else { 1.2 };
    let mut cands = vec![];
    if l > w + 1. {
        for t in [0.5, 0.38, 0.62, 0.27, 0.73, 0.18, 0.82] {
            if (t - 0.5f64).abs() * l > (l - w) / 2. {
                continue;
            }
            for (side, extra) in [(-1., 0.), (1., 1.)] {
                let c = a + (b - a) * t + read.normal() * (side * (half + 0.85));
                cands.push(Cand::new(
                    vec![Quad::at(c, read, w / 2., half)],
                    vec![],
                    extra + (t - 0.5f64).abs() * 8.,
                    How::Along(c, read),
                ))
            }
        }
    }
    let (boxes, lines) = (
        Vec::from_iter(tag.clone()),
        Vec::from_iter((!text.is_empty()).then(|| text.clone())),
    );
    let led = note((a + b) * 0.5, u.normal(), 0., boxes, lines);
    cands.extend(led.cands.into_iter().map(|mut c| {
        c.cost += 9.;
        c
    }));
    Label {
        text: Text::Run(text, tag),
        cands,
    }
}
/// Item boxes and lines of text led from `at`; `clear` is the size of the symbol there.
pub(super) fn note(at: V, dir: V, clear: f64, boxes: Vec<String>, lines: Vec<String>) -> Label {
    let dir = if dir.len() < 0.1 {
        V(1., 0.)
    } else {
        dir.unit()
    };
    let bw = boxes.iter().map(|t| box_width(t)).sum::<f64>();
    let tw = lines.iter().map(|t| width(t, H)).fold(0., f64::max);
    let top = if boxes.is_empty() { 0. } else { BOX + 0.5 };
    let rows = lines.len() + usize::from(!boxes.is_empty());
    let w = bw.max(tw);
    let middle = |row: usize| {
        if !boxes.is_empty() && row == 0 {
            BOX / 2.
        } else {
            top + (row - usize::from(!boxes.is_empty())) as f64 * PITCH + PITCH / 2.
        }
    };
    let mut cands = vec![];
    for j in 0..24 {
        let turn = ((j + 1) / 2) as f64 * if j % 2 == 0 { 1. } else { -1. } * 15f64.to_radians();
        let d = dir * turn.cos() + dir.normal() * turn.sin();
        for reach in [6., 8.5, 11.5, 15., 20., 26., 33., 42., 52.] {
            let (tip, q) = (at + d * clear, at + d * (clear + reach));
            let row = if d.1 < -0.35 {
                rows - 1
            } else if d.1 > 0.35 {
                0
            } else {
                rows / 2
            };
            let own = if row == 0 && !boxes.is_empty() {
                bw
            } else {
                width(&lines[row - usize::from(!boxes.is_empty())], H)
            };
            let x0 = if d.0 >= 0. { q.0 + 0.7 } else { q.0 - 0.7 - w };
            let y0 = q.1 - middle(row);
            let mut quads = vec![];
            if !boxes.is_empty() {
                quads.push(Quad::from(x0, y0, bw, BOX))
            }
            if !lines.is_empty() {
                quads.push(Quad::from(x0, y0 + top, tw, PITCH * lines.len() as f64))
            }
            let mut thin = vec![Line {
                a: tip,
                b: q,
                kind: Kind::Lead,
            }];
            // Text is set flush left; a short row on the left of its arrow gets a shelf to reach it.
            if d.0 < 0. && w - own > 0.5 {
                thin.push(Line {
                    a: q,
                    b: V(x0 + own + 0.7, q.1),
                    kind: Kind::Lead,
                })
            }
            let lead = thin[0].quad();
            let own = quads.iter().filter(|t| t.hits(&lead, 0.)).count() as f64 * 60.;
            cands.push(Cand::new(
                quads,
                thin,
                turn.abs() * 2.2 + reach * 0.28 + own,
                How::Lead(tip, q, V(x0, y0)),
            ))
        }
    }
    Label {
        text: Text::Note(boxes, lines),
        cands,
    }
}
impl Sheet {
    /// Cost against what is already drawn.
    fn fixed(&self, c: &Cand) -> (f64, bool) {
        let mut cost = 0.;
        let mut bad = false;
        for q in &c.quads {
            if !q.inside(LO, HI) {
                cost += 5000.;
                bad = true
            }
            for t in &self.quads {
                if q.hits(t, 0.4) {
                    cost += 120.;
                    bad = true
                }
            }
            for l in &self.lines {
                let v = line_quad(l, q, 0.35);
                cost += v;
                bad |= v > 50.
            }
        }
        for l in &c.lines {
            for t in &self.quads {
                if l.quad().hits(t, 0.) {
                    cost += if l.kind == Kind::Ext { 20. } else { 55. }
                }
            }
            if l.kind == Kind::Lead && self.large.iter().any(|t| l.quad().hits(t, 0.)) {
                cost += OVER_LARGE
            }
            for m in &self.lines {
                cost += line_line(l, m)
            }
            if [l.a, l.b]
                .iter()
                .any(|p| p.0 < LO.0 || p.0 > HI.0 || p.1 < LO.1 || p.1 > HI.1)
            {
                cost += 3000.
            }
        }
        (cost, bad)
    }
    /// Choose one candidate per label and draw them. Counts the labels that still cover something.
    pub(super) fn place(&mut self, mut labels: Vec<Label>) {
        let mut flaws: Vec<Vec<bool>> = vec![];
        for l in &mut labels {
            let mut scored: Vec<(Cand, bool)> = std::mem::take(&mut l.cands)
                .into_iter()
                .map(|mut c| {
                    let (cost, bad) = self.fixed(&c);
                    c.cost += cost;
                    (c, bad)
                })
                .collect();
            scored.sort_by(|a, b| a.0.cost.total_cmp(&b.0.cost));
            scored.truncate(130);
            flaws.push(scored.iter().map(|c| c.1).collect());
            l.cands = scored.into_iter().map(|c| c.0).collect()
        }
        let mut chosen: Vec<Option<usize>> = vec![None; labels.len()];
        settle(&labels, &mut chosen);
        // Where two labels still cover each other, neither can leave alone: move one and let the other follow.
        for _ in 0..3 {
            let mut moved = false;
            for i in 0..labels.len() {
                let now = cost_of(&labels, &chosen, i, chosen[i]);
                if now.1.is_empty() {
                    continue;
                }
                let before = now.0;
                let mut best: Option<(f64, Vec<Option<usize>>)> = None;
                for k in 0..labels[i].cands.len().min(70) {
                    if labels[i].cands[k].cost > before + 60. {
                        break;
                    }
                    let mut trial = chosen.clone();
                    trial[i] = Some(k);
                    let (_, hit) = cost_of(&labels, &trial, i, Some(k));
                    if hit.len() > 2 {
                        continue;
                    }
                    let mut gain = 0.;
                    for &j in &hit {
                        let old = cost_of(&labels, &chosen, j, chosen[j]).0;
                        trial[j] = pick(&labels, &trial, j);
                        gain += old - cost_of(&labels, &trial, j, trial[j]).0
                    }
                    gain += before - cost_of(&labels, &trial, i, trial[i]).0;
                    if gain > best.as_ref().map_or(3., |b| b.0) {
                        best = Some((gain, trial))
                    }
                }
                if let Some((_, trial)) = best {
                    chosen = trial;
                    moved = true
                }
            }
            if !moved {
                break;
            }
            settle(&labels, &mut chosen)
        }
        for (i, choice) in chosen.iter().enumerate() {
            let Some(k) = *choice else { continue };
            let c = &labels[i].cands[k];
            let clash = flaws[i][k]
                || chosen[..i].iter().enumerate().any(|(j, m)| {
                    m.is_some_and(|m| {
                        pair(&labels[i].text, c, &labels[j].text, &labels[j].cands[m]).1
                    })
                });
            self.conflicts += usize::from(clash)
        }
        for (l, choice) in labels.iter().zip(chosen) {
            if let Some(k) = choice {
                self.write(&l.text, l.cands[k].how)
            }
        }
    }
    fn arrow(&mut self, tip: V, along: V, size: f64) {
        let u = along.unit();
        let b = tip - u * size;
        let n = u.normal() * (size * 0.19);
        self.path(&[tip, b + n, b - n, tip], 0.1, INK, INK)
    }
    fn write(&mut self, text: &Text, how: How) {
        match (text, how) {
            (Text::Dim(a, b, label), How::Dim(off, slide)) => {
                let (x, y, side) = (*a + off, *b + off, off.unit());
                let u = (*b - *a).unit();
                for (p, q) in [(*a, x), (*b, y)] {
                    self.line(p + side * 1.6, q + side, THIN, INK)
                }
                self.line(x, y, THIN, INK);
                // On a short dimension the arrows are turned in from outside.
                let turned = if (y - x).len() < 5.4 { -1. } else { 1. };
                self.arrow(x, u * -turned, 2.1);
                self.arrow(y, u * turned, 2.1);
                let w = width(label, H);
                let m = (x + y) * 0.5 + u * slide;
                if (y - x).len() <= w + 1.4 {
                    self.line(
                        if slide > 0. { y } else { x },
                        m + u * (slide.signum() * w / 2.),
                        THIN,
                        INK,
                    )
                }
                let read = readable(u);
                let n = read.normal();
                let up = if n.1 > 0. || (n.1.abs() < 1e-9 && n.0 > 0.) {
                    n * (-1.)
                } else {
                    n
                };
                self.turned("", m + up * 1.65, read, label)
            }
            (Text::Run(text, tag), How::Along(c, u)) => {
                let bw = tag.as_deref().map_or(0., |t| box_width(t) + 0.8);
                let tw = width(text, H);
                self.turned(" class='run'", c - u * (bw / 2.), u, text);
                if let Some(t) = tag {
                    let m = c + u * ((tw + 0.8) / 2.);
                    let (p, q) = (u * ((bw - 0.8) / 2.), u.normal() * (BOX / 2.));
                    self.path(
                        &[m - p - q, m + p - q, m + p + q, m - p + q, m - p - q],
                        THIN,
                        INK,
                        "white",
                    );
                    self.turned(" class='item'", m, u, t)
                }
            }
            (Text::Run(text, tag), How::Lead(..)) => {
                let lines = Vec::from_iter((!text.is_empty()).then(|| text.clone()));
                self.write(&Text::Note(Vec::from_iter(tag.clone()), lines), how)
            }
            (Text::Note(boxes, lines), How::Lead(tip, q, corner)) => {
                self.line(tip, q, THIN, INK);
                self.arrow(tip, tip - q, 1.9);
                let mut x = corner.0;
                let mut y = corner.1;
                let row = |s: &mut Sheet, y: f64, end: f64| {
                    if q.0 > corner.0 && (q.1 - y).abs() < 0.01 && end + 0.75 < q.0 {
                        s.line(q, V(end + 0.7, q.1), THIN, INK)
                    }
                };
                for t in boxes {
                    let w = box_width(t);
                    self.path(
                        &[
                            V(x, y),
                            V(x + w, y),
                            V(x + w, y + BOX),
                            V(x, y + BOX),
                            V(x, y),
                        ],
                        THIN,
                        INK,
                        "white",
                    );
                    self.mid(V(x + w / 2., y + BOX / 2.), H, t, INK);
                    x += w
                }
                if !boxes.is_empty() {
                    row(self, y + BOX / 2., x);
                    y += BOX + 0.5
                }
                for t in lines {
                    self.text(V(corner.0, y + PITCH / 2. + H * 0.35), H, t, INK);
                    row(self, y + PITCH / 2., corner.0 + width(t, H));
                    y += PITCH
                }
            }
            _ => {}
        }
    }
    fn turned(&mut self, class: &str, p: V, u: V, t: &str) {
        writeln!(
            self.svg,
            "<g{class} transform='translate({}) rotate({:.3})'>",
            p.xy(),
            u.1.atan2(u.0).to_degrees()
        )
        .unwrap();
        self.mid(V(0., 0.), H, t, INK);
        self.svg.push_str("</g>\n")
    }
}
/// Cost of a candidate among the labels chosen so far, and the labels it covers or is covered by.
fn cost_of(
    labels: &[Label],
    chosen: &[Option<usize>],
    i: usize,
    k: Option<usize>,
) -> (f64, Vec<usize>) {
    let Some(k) = k else { return (0., vec![]) };
    let c = &labels[i].cands[k];
    let mut cost = c.cost;
    let mut hit = vec![];
    for (j, choice) in chosen.iter().enumerate() {
        if let (true, Some(m)) = (i != j, choice) {
            let (v, bad) = pair(&labels[i].text, c, &labels[j].text, &labels[j].cands[*m]);
            cost += v;
            if bad {
                hit.push(j)
            }
        }
    }
    (cost, hit)
}
/// Cheapest candidate of one label while all others stay.
fn pick(labels: &[Label], chosen: &[Option<usize>], i: usize) -> Option<usize> {
    let mut best = (f64::INFINITY, None);
    for (k, c) in labels[i].cands.iter().enumerate() {
        // Sorted by their cost alone.
        if c.cost >= best.0 {
            break;
        }
        let mut cost = c.cost;
        for (j, choice) in chosen.iter().enumerate() {
            if let (true, Some(m)) = (i != j, choice) {
                cost += pair(&labels[i].text, c, &labels[j].text, &labels[j].cands[*m]).0;
                if cost >= best.0 {
                    break;
                }
            }
        }
        if cost < best.0 - 1e-9 {
            best = (cost, Some(k))
        }
    }
    best.1
}
/// Improve one label at a time until nothing moves.
fn settle(labels: &[Label], chosen: &mut [Option<usize>]) {
    for round in 0..8 {
        let mut moved = false;
        for i in 0..labels.len() {
            let k = pick(labels, chosen, i);
            moved |= k != chosen[i];
            chosen[i] = k
        }
        if !moved && round > 0 {
            break;
        }
    }
}
/// Cost of two labels together, and whether text is covered.
fn pair(a: &Text, c: &Cand, b: &Text, d: &Cand) -> (f64, bool) {
    let mut cost = 0.;
    let mut bad = false;
    // Dimensions in line share one lane; a string that jumps reads as separate measurements.
    if let (Text::Dim(p, q, _), Text::Dim(r, s, _), How::Dim(x, _), How::Dim(y, _)) =
        (a, b, c.how, d.how)
    {
        let joined = [(p, r), (p, s), (q, r), (q, s)]
            .iter()
            .any(|(m, n)| (**m - **n).len() < 0.01);
        if dot((*q - *p).unit().normal(), (*s - *r).unit()).abs() < 0.01 {
            // An overall length and a part of it lie over each other.
            let l = (*q - *p).len();
            let u = (*q - *p).unit();
            let (m, n) = (dot(*r - *p, u), dot(*s - *p, u));
            let over =
                l.min(m.max(n)) - m.min(n).max(0.) > 0.5 && dot(*r - *p, u.normal()).abs() < 0.01;
            if over {
                if dot(x, y) < 0. {
                    cost += 3.
                }
            } else if joined && (x - y).len() > 0.1 {
                cost += 11.
            }
        }
    }
    if c.lo.0 > d.hi.0 + 2. || d.lo.0 > c.hi.0 + 2. || c.lo.1 > d.hi.1 + 2. || d.lo.1 > c.hi.1 + 2.
    {
        return (cost, bad);
    }
    for q in &c.quads {
        for t in &d.quads {
            if q.hits(t, 0.5) {
                cost += 130.;
                bad = true
            }
        }
        for l in &d.lines {
            let v = line_quad(l, q, 0.3);
            cost += v;
            bad |= v > 50.
        }
    }
    for l in &c.lines {
        for t in &d.quads {
            let v = line_quad(l, t, 0.3);
            cost += v;
            bad |= v > 50.
        }
        for m in &d.lines {
            cost += line_line(l, m)
        }
    }
    (cost, bad)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn boxes_separate_on_their_own_axes() {
        let u = V(1., 1.).unit();
        let a = Quad::at(V(0., 0.), u, 5., 0.5);
        assert!(a.hits(&Quad::at(V(3., 3.), V(1., 0.), 0.5, 0.5), 0.));
        // Inside the bounding box of the slanted text, but clear of it.
        assert!(!a.hits(&Quad::at(V(3., -3.), V(1., 0.), 1., 1.), 0.));
    }
    #[test]
    fn a_dimension_on_a_pipe_costs_more_than_one_that_crosses_it() {
        let l = |a, b, kind| Line { a, b, kind };
        let pipe = l(V(0., 0.), V(30., 0.), Kind::Pipe);
        let on = line_line(&l(V(2., 0.5), V(20., 0.5), Kind::Dim), &pipe);
        let over = line_line(&l(V(5., -5.), V(5., 5.), Kind::Dim), &pipe);
        assert!(on > over && over > 0.);
    }
    #[test]
    fn extension_lines_follow_the_plant_axes() {
        let (x, y, z) = (V(0.866, 0.5), V(0.866, -0.5), V(0., -1.));
        let d = dimension(
            V(100., 100.),
            V(140., 100. + 40. / 1.732),
            1000.,
            &[x, y, z],
            V(100., 120.),
            false,
        );
        for c in &d.cands {
            let How::Dim(off, _) = c.how else { panic!() };
            let u = off.unit();
            assert!(
                [y, z].iter().any(|a| dot(a.normal(), u).abs() < 1e-3),
                "{u:?}"
            )
        }
    }
}
