use super::annotate::{cross, near};
use super::*;
#[derive(Clone, Copy)]
struct Route {
    a: V,
    k: V,
    b: V,
}
impl Route {
    fn segments(self) -> impl Iterator<Item = (V, V)> {
        [(self.a, self.k), (self.k, self.b)]
            .into_iter()
            .filter(|(a, b)| (*a - *b).len() > 1e-6)
    }
    fn bent(self) -> bool {
        (self.a - self.k).len() > 1e-6
    }
    fn pair(self, t: Self) -> usize {
        let d = self.b - t.b;
        let mut n = if d.0.abs() < 8.6 && d.1.abs() < 8.6 {
            1000
        } else {
            0
        };
        for (a, b) in self.segments() {
            if near(t.b, a, b) < 4.4 {
                n += 200
            }
            for (c, d) in t.segments() {
                if cross(a, b, c, d) {
                    n += 1
                }
            }
        }
        for (c, d) in t.segments() {
            if near(self.b, c, d) < 4.4 {
                n += 200
            }
        }
        n
    }
    fn clear(self, t: Self) -> bool {
        self.pair(t) == 0
            && (self.b - t.b).len() > 10.55
            && self.segments().all(|(a, b)| near(t.b, a, b) > 5.85)
            && t.segments().all(|(a, b)| near(self.b, a, b) > 5.85)
    }
    fn hits(self, s: &Sheet) -> usize {
        let mut cost = 0;
        for &(v, w) in &s.dimension_edges {
            if near(self.b, v, w) < 4.4 {
                cost += 200
            }
            if self.bent() && near(self.k, v, w) < 0.22 {
                cost += 1
            }
            for (a, b) in self.segments() {
                if cross(a, b, v, w) {
                    cost += 1
                }
            }
        }
        cost
    }
    fn valid(self, s: &Sheet) -> bool {
        let b = self.b;
        if !(19.0..=291.).contains(&b.0) || !(35.0..=241.).contains(&b.1) {
            return false;
        }
        if s.labels.iter().any(|&(p, r)| {
            let d = p - b;
            d.0.abs() < r + 4.4 && d.1.abs() < r + 4.4
        }) || s.label_cost(b, 5.2) > 0.
        {
            return false;
        }
        for (a, b) in self.segments() {
            if s.labels.iter().any(|&(p, r)| near(p, a, b) < r + 0.66) {
                return false;
            }
            if s.lines
                .iter()
                .any(|&(v, w)| cross(a + (b - a).unit() * 0.002, b, v, w))
            {
                return false;
            }
            if s.occupied
                .iter()
                .any(|&(p, _)| (p - self.a).len() > 5. && near(p, a, b) < 1.3)
            {
                return false;
            }
        }
        true
    }
}
fn cost(s: &Sheet, rs: &[Route]) -> usize {
    rs.iter()
        .enumerate()
        .map(|(i, r)| r.hits(s) + rs[..i].iter().map(|t| r.pair(*t)).sum::<usize>())
        .sum()
}
// Search the whole sheet, keeping each component's attachment and BOM number fixed.
fn solve(
    sets: &[Vec<Route>],
    order: &[usize],
    placed: &mut Vec<Route>,
    budget: &mut usize,
) -> bool {
    let Some((&i, rest)) = order.split_first() else {
        return true;
    };
    for &r in &sets[i] {
        if *budget == 0 {
            return false;
        }
        *budget -= 1;
        if placed.iter().all(|&t| r.clear(t)) {
            placed.push(r);
            if solve(sets, rest, placed, budget) {
                return true;
            }
            placed.pop();
        }
    }
    false
}
impl Sheet {
    pub(super) fn arrange(&mut self, marks: &[(V, V, String)]) {
        let (svg, labels, lines, conflicts) = (
            self.svg.len(),
            self.labels.len(),
            self.lines.len(),
            self.conflicts,
        );
        for (a, n, id) in marks {
            self.callout(*a, *n, id, false)
        }
        let original: Vec<_> = self.lines[lines..]
            .iter()
            .map(|&(a, b)| Route { a, k: a, b })
            .collect();
        let initial = cost(self, &original);
        if initial == 0 {
            return;
        }
        let old_count = self.conflicts;
        let saved = self.svg.split_off(svg);
        self.labels.truncate(labels);
        self.lines.truncate(lines);
        let mut sets = vec![];
        for (i, &r) in original.iter().enumerate() {
            let mut candidates = vec![];
            if r.hits(self) == 0 && r.valid(self) {
                candidates.push(r)
            }
            let a = r.a;
            let base = (r.b - a).unit();
            for bend in [0., 1., -1., 1.57, -1.57] {
                for length in [13., 17., 22., 30., 40., 52.] {
                    for j in 0..72 {
                        let angle = std::f64::consts::PI / 36.
                            * ((j + 1) / 2) as f64
                            * if j % 2 == 0 { 1. } else { -1. };
                        let d = base * angle.cos() + base.normal() * angle.sin();
                        let theta: f64 = bend;
                        let k = if bend == 0. {
                            a
                        } else {
                            a + d * (length * 0.46)
                        };
                        let b = k
                            + (d * theta.cos() + d.normal() * theta.sin())
                                * (length - (k - a).len());
                        let t = Route { a, k, b };
                        if original
                            .iter()
                            .enumerate()
                            .any(|(j, v)| j != i && (v.a - b).len() < 4.6)
                        {
                            continue;
                        }
                        if t.valid(self) && t.hits(self) == 0 {
                            candidates.push(t)
                        }
                    }
                }
            }
            sets.push(candidates)
        }
        let mut order: Vec<_> = (0..sets.len()).collect();
        order.sort_by_key(|&i| sets[i].len());
        let mut placed = vec![];
        let mut best = original.clone();
        if solve(&sets, &order, &mut placed, &mut 30000) {
            for (&i, t) in order.iter().zip(placed) {
                best[i] = t
            }
        } else {
            // Keep improvements on solvable portions of congested drawings.
            for _ in 0..3 {
                for &i in &order {
                    let penalty = |r: Route| {
                        r.hits(self)
                            + best
                                .iter()
                                .enumerate()
                                .filter(|(j, _)| *j != i)
                                .map(|(_, t)| r.pair(*t))
                                .sum::<usize>()
                    };
                    let mut score = penalty(best[i]);
                    let mut winner = best[i];
                    for &r in &sets[i] {
                        if score == 0 {
                            break;
                        }
                        if best.iter().enumerate().any(|(j, &t)| j != i && !r.clear(t)) {
                            continue;
                        }
                        let c = penalty(r);
                        if c < score {
                            winner = r;
                            score = c
                        }
                    }
                    best[i] = winner;
                }
            }
        }
        let mut projected = conflicts;
        for r in &best {
            if self.label_cost(r.b, 5.2)
                + r.segments()
                    .map(|(a, b)| self.edge_cost(a + (b - a).unit() * 0.001, b))
                    .sum::<f64>()
                >= 65.
            {
                projected += 1
            }
            self.labels.push((r.b, 4.5));
            self.lines.extend(r.segments());
        }
        self.labels.truncate(labels);
        self.lines.truncate(lines);
        if projected > old_count || cost(self, &best) >= initial {
            self.svg.push_str(&saved);
            for r in original {
                self.labels.push((r.b, 4.5));
                self.lines.push((r.a, r.b))
            }
            return;
        }
        self.conflicts = projected;
        for (r, (_, _, id)) in best.iter().zip(marks) {
            if r.bent() {
                self.path(&[r.a, r.k, r.b], 0.23, TEAL, "none")
            } else {
                self.line(r.a, r.b, 0.23, TEAL)
            }
            self.circle(r.b, 4.25, TEAL, "white");
            self.mid(r.b, 3.55, id, TEAL);
            self.labels.push((r.b, 4.5));
            self.lines.extend(r.segments());
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn second_leg() {
        let mut s = Sheet::default();
        s.dimension_edges.push((V(12., -1.), V(12., 4.)));
        let r = Route {
            a: V(0., 0.),
            k: V(6., 2.),
            b: V(20., 2.),
        };
        assert_eq!(r.hits(&s), 1);
    }
    #[test]
    fn reassign() {
        let r = Route {
            a: V(0., 0.),
            k: V(0., 0.),
            b: V(20., 20.),
        };
        let t = Route {
            a: V(20., 0.),
            k: V(20., 0.),
            b: V(0., 20.),
        };
        let mut p = vec![];
        assert!(solve(
            &[
                vec![
                    r,
                    Route {
                        b: V(-15., 0.),
                        ..r
                    }
                ],
                vec![t]
            ],
            &[0, 1],
            &mut p,
            &mut 20
        ));
        assert_eq!(p[0].b.0, -15.);
    }
}
