use super::*;
fn dot(a: V, b: V) -> f64 {
    a.0 * b.0 + a.1 * b.1
}
pub(super) fn near(p: V, a: V, b: V) -> f64 {
    let v = b - a;
    let t = (dot(p - a, v) / dot(v, v).max(1e-9)).clamp(0., 1.);
    (p - (a + v * t)).len()
}
pub(super) fn cross(a: V, b: V, c: V, d: V) -> bool {
    let side = |x: V, y: V, p: V| dot((y - x).normal(), p - x);
    side(a, b, c) * side(a, b, d) < -1e-6 && side(c, d, a) * side(c, d, b) < -1e-6
}
impl Sheet {
    pub(super) fn edge_cost(&self, a: V, b: V) -> f64 {
        let mut score = 0.;
        for &(p, r) in &self.labels {
            if near(p, a, b) < r + 0.65 {
                score += 120.
            }
        }
        for &(c, d) in &self.lines {
            if cross(a, b, c, d) {
                score += 9.
            }
        }
        score
    }
    pub(super) fn label_cost(&self, p: V, r: f64) -> f64 {
        let mut score = 0.;
        if p.0 < 14. + r || p.0 > 296. - r || p.1 < 30. + r || p.1 > 246. - r {
            score += 1e5;
        }
        for &(q, w) in &self.labels {
            if (q - p).len() < r + w + 0.8 {
                score += 150.
            }
        }
        for &(a, b) in &self.lines {
            if near(p, a, b) < r + 0.6 {
                score += 65.
            }
        }
        if self.occupied.iter().any(|&(q, w)| (p - q).len() < r + w) {
            score += 95.
        }
        score
    }
    pub(super) fn place_dimensions(&mut self) {
        for (a, b, hint, value) in std::mem::take(&mut self.pending) {
            let u = if (b - a).len() < 1e-8 {
                self.conflicts += 1;
                V(1., 0.)
            } else {
                (b - a).unit()
            };
            let r = (qty(value).len() as f64 * 1.12 + 0.6).max(2.6);
            let mut best = (f64::INFINITY, hint, 0.);
            for side in [hint, -hint] {
                for lane in [18., 23., 28., 14., 33., 38., 11., 44., 50., 56.] {
                    let offset = lane * side.signum();
                    let n = u.normal() * offset;
                    let (x, y) = (a + n, b + n);
                    if [x, y]
                        .iter()
                        .any(|p| p.0 < 12. || p.0 > 298. || p.1 < 29. || p.1 > 249.)
                    {
                        continue;
                    }
                    let base = self.edge_cost(x, y)
                        + self.edge_cost(a + n.unit() * 3., x)
                        + self.edge_cost(b + n.unit() * 3., y);
                    let base = base
                        + if [x, y]
                            .iter()
                            .any(|p| self.labels.iter().any(|(q, r)| (*p - *q).len() < r + 1.6))
                        {
                            90.
                        } else {
                            0.
                        };
                    let mid = (x + y) * 0.5 + n.unit() * 3.;
                    let ext = (x - y).len() / 2. + r + 2.;
                    for shift in [0., ext, -ext, ext + 8., -ext - 8., ext + 16., -ext - 16.] {
                        let q = mid + u * shift;
                        if shift != 0.
                            && (q.0 < 18. + r || q.0 > 294. - r || q.1 < 32. + r || q.1 > 244. - r)
                        {
                            continue;
                        }
                        let mut cost = base + self.label_cost(q, r) + (lane - 19.).abs() * 0.15;
                        if side != hint {
                            cost += 1.
                        }
                        if shift != 0. {
                            cost += 5.
                                + shift.abs() * 0.05
                                + self.edge_cost(mid - n.unit() * 3., q - n.unit() * 3.)
                        } else if (x - y).len() < r * 2. + 1. {
                            cost += 15.
                        }
                        if cost < best.0 {
                            best = (cost, offset, shift)
                        }
                    }
                }
            }
            let (_, off, shift) = best;
            let n = u.normal() * off;
            let m = (a + b) * 0.5 + n + n.unit() * 3. + u * shift;
            if best.0 >= 65. {
                self.conflicts += 1
            }
            self.dimension(a, b, off, value, shift);
            self.labels.push((m, r));
            self.lines.push((a + n, b + n));
            let k = (u + n.unit()).unit() * 1.45;
            for v in [a, b] {
                self.lines.push((v + n.unit() * 2., v + n + n.unit() * 1.6));
                self.lines.push((v + n - k, v + n + k));
            }
            if shift != 0. {
                let q = m - n.unit() * 3.;
                let p = if shift > 0. { b + n } else { a + n };
                self.line(p, q, 0.2, DIM);
                self.lines.push((p, q))
            }
        }
    }
    pub(super) fn callout(&mut self, a: V, n: V, id: &str, terminal: bool) {
        let n = if n.len() < 0.1 { V(1., 0.) } else { n };
        let mut best = (f64::INFINITY, a);
        for index in 0..72 {
            let degree = if index % 2 == 0 {
                (index / 2) as f64 * 5.
            } else {
                -((index + 1) / 2) as f64 * 5.
            };
            let angle: f64 = degree * std::f64::consts::PI / 180.;
            let d = n * angle.cos() + n.normal() * angle.sin();
            for radius in [11., 13., 15., 17., 20., 24., 29., 35., 43., 53., 64.] {
                if !terminal && radius < 13. {
                    continue;
                }
                let b = a + d * radius;
                let mut score = self.label_cost(b, 5.2);
                if score >= best.0 {
                    continue;
                }
                // Reserve the enclosing squares of bubbles and the circumscribed text radius.
                for &(q, r) in &self.labels {
                    let diff = b - q;
                    if diff.0.abs() < 4.32 + r && diff.1.abs() < 4.32 + r {
                        score += 4500.
                    }
                }
                if self.lines.iter().any(|&(v, w)| near(b, v, w) < 4.4) {
                    score += 3500.
                }
                let start = a + d * 0.001;
                if self
                    .labels
                    .iter()
                    .any(|&(q, r)| (r - 4.5).abs() < 0.001 && near(q, a, b) < 4.4)
                {
                    score += 3500.
                }
                score += self.edge_cost(start, b);
                if self
                    .labels
                    .iter()
                    .any(|&(q, r)| near(q, a, b) < r && (q - a).len() > 0.01)
                {
                    score += 600.
                }
                if !terminal {
                    for &(v, w) in &self.lines {
                        if cross(start, b, v, w) {
                            score += 26.
                        }
                    }
                }
                if score >= best.0 {
                    continue;
                }
                if self
                    .occupied
                    .iter()
                    .any(|&(q, _)| (q - a).len() > 5. && near(q, a, b) < 1.25)
                {
                    score += 11.
                }
                score += angle.abs() * if terminal { 7. } else { 1.2 } + radius * 0.15;
                if score < best.0 {
                    best = (score, b)
                }
                if score < 3.1 {
                    break;
                }
            }
            if best.0 < 3.1 {
                break;
            }
        }
        let (_, b) = best;
        if self.label_cost(b, 5.2) + self.edge_cost(a + (b - a).unit() * 0.001, b) >= 65. {
            self.conflicts += 1
        }
        self.line(a, b, if terminal { 0.46 } else { 0.23 }, TEAL);
        self.circle(b, 4.25, TEAL, if terminal { TEAL } else { "white" });
        self.mid(b, 3.55, id, if terminal { "white" } else { TEAL });
        self.labels.push((b, 4.5));
        self.lines.push((a, b));
    }
}
