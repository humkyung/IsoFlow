//! Symbols checked against issued sheets: angle valves, gauges, orifices, control valves and reducers. Values are made up.
use isoflow_core::{
    parse,
    render::{render, Drawing},
};
const HEAD: &str = "UNITS-BORE INCH\nUNITS-CO-ORDS MM\nPIPELINE-REFERENCE L1\n";
fn draw(parts: &[&str]) -> Drawing {
    render(&parse(&format!("{HEAD}{}", parts.concat())).unwrap()[0]).unwrap()
}
const PIPE: &str = "PIPE\n  END-POINT 0 0 0 6\n  END-POINT 1000 0 0 6\n";
const DOWN: &str = "PIPE\n  END-POINT 1300 0 -250 6\n  END-POINT 1300 0 -2050 6\n";
/// A body that turns down from the x axis.
fn angle(kind: &str, key: &str) -> String {
    format!("{kind}\n  END-POINT 1000 0 0 6\n  END-POINT 1300 0 -250 6\n  CENTRE-POINT 1300 0 0\n  SKEY {key}\n  TAG PSV-0001\n")
}
/// Dimensions written, in ascending order.
fn dims(d: &Drawing) -> Vec<i32> {
    let mut v: Vec<i32> = d
        .svg
        .split("<text x='-")
        .skip(1)
        .filter_map(|t| t.split(['>', '<']).nth(1)?.parse().ok())
        .filter(|&v| v > 20)
        .collect();
    v.sort_unstable();
    v
}
fn codes(d: &Drawing) -> Vec<&str> {
    d.warnings.iter().map(|w| w.code).collect()
}
/// Points of the closed outlines inside the group that starts with `mark`.
fn outlines(d: &Drawing, mark: &str) -> Vec<Vec<(f64, f64)>> {
    let from = d.svg.find(mark).expect(mark);
    let group = d.svg[from..].split("</g>").next().unwrap();
    group
        .split("<polyline points='")
        .skip(1)
        .filter(|t| t.split('>').next().unwrap().contains("fill='white'"))
        .map(|t| {
            t.split('\'')
                .next()
                .unwrap()
                .split(' ')
                .map(|p| {
                    let (x, y) = p.split_once(',').unwrap();
                    (x.parse().unwrap(), y.parse().unwrap())
                })
                .collect()
        })
        .collect()
}
#[test]
fn an_angle_valve_is_two_triangles_that_meet_in_the_corner() {
    for (kind, key) in [
        ("INSTRUMENT-ANGLE", "RAFL"),
        ("VALVE-ANGLE", "AVFL"),
        // Exporters that know the shape but not the type.
        ("VALVE", "VVFL"),
        ("INSTRUMENT", "CVFL"),
    ] {
        let d = draw(&[PIPE, &angle(kind, key), DOWN]);
        assert_eq!(codes(&d), [""; 0], "{kind} {key}");
        let legs = outlines(&d, "data-type='ANGLE'");
        assert_eq!(legs.len(), 2, "{kind} {key}");
        assert_eq!(legs[0][0], legs[1][0], "{kind} {key}");
        // One leg along the pipe, the other straight down.
        let base = |t: &[(f64, f64)]| ((t[1].0 + t[2].0) / 2., (t[1].1 + t[2].1) / 2.);
        let (corner, a, b) = (legs[0][0], base(&legs[0]), base(&legs[1]));
        assert!((a.0 - corner.0).abs() > 3., "{kind} {key}");
        assert!(
            (b.0 - corner.0).abs() < 0.01 && b.1 - corner.1 > 3.,
            "{kind} {key}"
        );
        assert_eq!(dims(&d), [250, 300, 1000, 1800], "{kind} {key}");
    }
}
#[test]
fn a_centre_on_one_end_is_no_angle() {
    let d = draw(&[
        PIPE,
        "VALVE\n  END-POINT 1000 0 0 6\n  END-POINT 1300 0 0 6\n  CENTRE-POINT 1000 0 0\n  SKEY VVFL\n",
        "PIPE\n  END-POINT 1300 0 0 6\n  END-POINT 3000 0 0 6\n",
    ]);
    assert!(!d.svg.contains("data-type='ANGLE'"));
}
#[test]
fn a_control_valve_is_measured_like_a_valve() {
    let line = |kind: &str, key: &str| {
        let part =
            format!("{kind}\n  END-POINT 1000 0 0 6\n  END-POINT 1400 0 0 6\n  SKEY {key}\n");
        dims(&draw(&[
            PIPE,
            &part,
            "PIPE\n  END-POINT 1400 0 0 6\n  END-POINT 3000 0 0 6\n",
        ]))
    };
    assert_eq!(line("INSTRUMENT", "CVBW"), [1200, 1800]);
    assert_eq!(line("INSTRUMENT", "CVBW"), line("VALVE", "VVBW"));
    assert_eq!(line("INSTRUMENT", "MVBW"), line("VALVE", "VVBW"));
}
#[test]
fn an_operator_follows_its_spindle() {
    let dome = |way: &str| {
        let d = draw(&[
            PIPE,
            &format!(
                "INSTRUMENT\n  END-POINT 1000 0 0 6\n  END-POINT 1400 0 0 6\n  SKEY CVBW\n{way}"
            ),
        ]);
        let t = outlines(&d, "data-p0='INSTRUMENT'");
        // The body first, then the dome.
        t[1][0].1 - t[0].iter().map(|p| p.1).sum::<f64>() / t[0].len() as f64
    };
    assert!(dome("  SPINDLE-DIRECTION UP\n") < -1.);
    assert!(dome("  SPINDLE-DIRECTION DOWN\n") > 1.);
}
#[test]
fn a_gauge_goes_on_from_the_end_of_its_pipe() {
    let gauge = |tag: &str| {
        draw(&[
            "PIPE\n  END-POINT 0 0 0 1\n  END-POINT 0 0 -500 1\n",
            &format!("INSTRUMENT-DIAL\n  END-POINT 0 0 -500 1\n  SKEY IDPL\n  TAG {tag}\n"),
        ])
    };
    let d = gauge("TI-0001");
    assert_eq!(codes(&d), [""; 0]);
    let group = &d.svg[d.svg.find("data-type='DIAL'").unwrap()..];
    let number = |t: &str, k: &str| -> f64 {
        let t = &t[t.find(k).unwrap() + k.len()..];
        t[..t.find('\'').unwrap()].parse().unwrap()
    };
    let stem = group.split("points='").nth(1).unwrap();
    let start: f64 = stem[stem.find(',').unwrap() + 1..stem.find(' ').unwrap()]
        .parse()
        .unwrap();
    // The pipe comes from above, so the gauge hangs below.
    assert!(number(group, "cy='") > start + 3.);
    assert!(group.contains(">TI</text>"));
    assert_eq!(d.svg.matches(">TI-0001</text>").count(), 1);
    // A tag that fits into the gauge is not written twice.
    assert_eq!(gauge("TI").svg.matches(">TI</text>").count(), 1);
}
#[test]
fn an_orifice_is_a_box_with_two_lines() {
    let d = draw(&[
        PIPE,
        "INSTRUMENT\n  END-POINT 1000 0 0 6\n  END-POINT 1010 0 0 6\n  SKEY OP\n  TAG RO\n",
        "PIPE\n  END-POINT 1010 0 0 6\n  END-POINT 3000 0 0 6\n",
    ]);
    assert_eq!(codes(&d), [""; 0]);
    let from = d.svg.find("data-key='OP'").unwrap();
    let group = d.svg[from..].split("</g>").next().unwrap();
    assert_eq!(outlines(&d, "data-key='OP'").len(), 1);
    // The pipe through it and the two lines.
    assert_eq!(group.matches("fill='none'").count(), 3);
}
#[test]
fn a_reducer_that_does_not_reduce_is_reported() {
    let line = |kind: &str, bore: i32| {
        draw(&[
            PIPE,
            &format!("{kind}\n  END-POINT 1000 0 0 6\n  END-POINT 1140 0 0 {bore}\n  SKEY RCBW\n"),
            &format!("PIPE\n  END-POINT 1140 0 0 {bore}\n  END-POINT 3000 0 0 {bore}\n"),
        ])
    };
    for kind in ["REDUCER-CONCENTRIC", "REDUCER-ECCENTRIC"] {
        assert_eq!(codes(&line(kind, 6)), ["reducer"]);
        assert_eq!(codes(&line(kind, 4)), [""; 0]);
    }
}
