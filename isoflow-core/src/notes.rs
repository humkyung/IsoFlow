//! What issued ISOGEN sheets write: whole millimetres, coordinates at the ends, elevations at level changes, slopes and
//! hatched skew boxes. Values always come from PCF source space, never from the paper.
use super::*;

/// Smallest share of a run that counts as its own direction. Below it a horizontal run is a slope, not a skew.
const SKEW: f64 = 0.02;

/// Whole millimetres, as on issued drawings. Never prints "-0".
pub(super) fn mm(v: f64) -> String {
    let r = v.round();
    format!("{:.0}", if r == 0. { 0. } else { r })
}
pub(super) fn elevation(z: f64) -> String {
    let v = mm(z);
    if v.starts_with('-') {
        format!("EL {v}")
    } else {
        format!("EL +{v}")
    }
}
pub(super) fn position(q: Point) -> Vec<String> {
    vec![
        format!("E {}", mm(q[0])),
        format!("N {}", mm(q[1])),
        elevation(q[2]),
    ]
}
/// `SLOPE 1:n` for a nearly horizontal run along a plant axis.
pub(super) fn slope(d: Point) -> Option<String> {
    let flat = d[0].hypot(d[1]);
    let fall = d[2].abs() / flat.max(1e-9);
    // Under 1:2000 the fall is below what a millimetre-rounded PCF can carry.
    (flat > 1. && d[0].abs().min(d[1].abs()) < flat * SKEW && fall > 0.0005 && fall < SKEW)
        .then(|| format!("SLOPE 1:{:.0}", 1. / fall))
}
/// Axis components of a skewed run in drawing order: horizontal first, vertical last. Empty if parallel to an axis.
pub(super) fn skew(d: Point) -> Vec<Point> {
    let l = dist(d, [0.; 3]);
    let legs: Vec<Point> = (0..3)
        .filter(|&k| d[k].abs() > l * SKEW)
        .map(|k| std::array::from_fn(|i| if i == k { d[k] } else { 0. }))
        .collect();
    if legs.len() < 2 {
        vec![]
    } else {
        legs
    }
}
/// Turn of a bend that is not square, such as `45°`.
pub(super) fn bend(c: &Component) -> Option<String> {
    let q = c.centre?;
    let [a, b] = [0, 1].map(|i| diff(c.ports[i].point, q));
    let cos =
        (0..3).map(|k| a[k] * b[k]).sum::<f64>() / (dist(a, [0.; 3]) * dist(b, [0.; 3])).max(1e-9);
    let turn = 180. - cos.clamp(-1., 1.).acos().to_degrees();
    ((turn - 90.).abs() > 0.1).then(|| format!("{}\u{b0}", qty((turn * 10.).round() / 10.)))
}
impl Sheet {
    /// Box and hatch of a run that follows no plant axis. Returns its legs for dimensioning: ends and real length.
    pub(super) fn skew_box(&mut self, x: V, y: V, d: Point, turn: usize) -> Vec<(V, V, f64)> {
        let legs = skew(d);
        let full = project(d, turn).len();
        // The leg of a fitting is 5.2 mm on paper and still gets its box, but no room for a hatch.
        let long = (y - x).len();
        if legs.is_empty() || full < 1e-6 || long < 5. {
            return vec![];
        }
        let k = long / full;
        let mut out = vec![];
        let mut q = x;
        for leg in &legs {
            let next = q + project(*leg, turn) * k;
            if (next - q).len() > 1e-6 {
                self.line(q, next, THIN, INK);
                self.thin(q, next);
                out.push((q, next, dist(*leg, [0.; 3])))
            }
            q = next
        }
        // The last leg closes the hatched triangle: from the start to the corner before the end.
        let corner = y - project(legs[legs.len() - 1], turn) * k;
        if legs.len() > 2 {
            self.line(x, corner, THIN, INK);
            self.thin(x, corner)
        }
        // Hatch in the acute corner, parallel to the closing leg, about a millimetre apart.
        let step = 1.1 / (corner - x).len().max(1.1);
        for i in 1..=8 {
            let t = 0.06 + i as f64 * step;
            if t < 0.6 && long > 8. {
                self.line(x + (corner - x) * t, x + (y - x) * t, 0.1, INK)
            }
        }
        out
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn whole_millimetres() {
        assert_eq!(mm(1183.115), "1183");
        assert_eq!(mm(-0.2), "0");
        assert_eq!(elevation(8145.4), "EL +8145");
        assert_eq!(elevation(-1250.), "EL -1250");
    }
    #[test]
    fn slope_is_not_a_skew() {
        assert_eq!(slope([5238., 0., -21.]).as_deref(), Some("SLOPE 1:249"));
        assert!(skew([5238., 0., -21.]).is_empty());
        assert_eq!(slope([5238., 0., 0.]), None);
        assert_eq!(slope([0., 0., 900.]), None);
        // 45 degrees rolling: two legs, horizontal first.
        assert_eq!(skew([0., 701., 701.]), vec![[0., 701., 0.], [0., 0., 701.]]);
        assert_eq!(skew([10., 20., 30.]).len(), 3);
    }
}
