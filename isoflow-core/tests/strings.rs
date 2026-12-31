//! Dimension strings of issued drawings. The values are made up; the rules come from comparing issued sheets with
//! ours (tools/compare_issued.py).
use isoflow_core::{
    parse,
    render::{render, Drawing},
};
const HEAD: &str = "UNITS-BORE INCH\nUNITS-CO-ORDS MM\nPIPELINE-REFERENCE L1\n";
fn draw(parts: &[String]) -> Drawing {
    render(&parse(&format!("{HEAD}{}", parts.concat())).unwrap()[0]).unwrap()
}
/// A part along the x axis, 6 inch.
fn on_x(kind: &str, a: i32, b: i32, rest: &str) -> String {
    format!("{kind}\n  END-POINT {a} 0 0 6\n  END-POINT {b} 0 0 6\n{rest}")
}
fn text(d: &Drawing, t: &str) -> usize {
    d.svg.matches(&format!(">{t}</text>")).count()
}
/// The dimensions, in ascending order. Text that turns with the pipe is written about its own middle, so it starts at a
/// negative x. Item numbers turn too, but they are small.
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
#[test]
fn a_welded_valve_is_placed_by_its_centre() {
    let line = |key: &str| {
        draw(&[
            on_x("PIPE", 0, 1000, ""),
            on_x("VALVE", 1000, 1400, &format!("  SKEY {key}\n")),
            on_x("PIPE", 1400, 3000, ""),
        ])
    };
    assert_eq!(dims(&line("VVBW")), [1200, 1800]);
    // A check valve has no spindle to place.
    assert_eq!(dims(&line("CKBW")), [3000]);
}
#[test]
fn a_flanged_valve_shows_its_centre_and_its_length() {
    let d = draw(&[
        on_x("PIPE", 0, 1000, ""),
        on_x("FLANGE", 1000, 1100, "  SKEY FLWN\n"),
        on_x("GASKET", 1100, 1103, ""),
        on_x("VALVE", 1103, 1503, "  SKEY VVFL\n"),
        on_x("GASKET", 1503, 1506, ""),
        on_x("FLANGE", 1506, 1606, "  SKEY FLWN\n"),
        on_x("PIPE", 1606, 2806, ""),
    ]);
    assert_eq!(dims(&d), [400, 1103, 1303, 1303, 1503]);
}
#[test]
fn supports_divide_a_second_string_without_its_last_part() {
    let foot = |x: i32| format!("SUPPORT\n  CO-ORDS {x} 0 0 6\n  SKEY 01HG\n");
    let d = draw(&[on_x("PIPE", 0, 6000, ""), foot(1500), foot(3700)]);
    // 2300 is what 6000 leaves.
    assert_eq!(dims(&d), [1500, 2200, 6000]);
}
#[test]
fn two_cuts_keep_their_lengths_and_the_overall_one() {
    let d = draw(&[
        on_x("PIPE", 0, 1400, ""),
        on_x("WELD", 1400, 1400, "  SKEY WW\n"),
        on_x("PIPE", 1400, 3500, ""),
    ]);
    assert_eq!(dims(&d), [1400, 2100, 3500]);
}
#[test]
fn a_weld_with_a_length_does_not_break_the_run() {
    let d = draw(&[
        on_x("PIPE", 0, 1400, ""),
        on_x("WELD", 1400, 1402, "  SKEY WW\n"),
        on_x("FLANGE", 1402, 1500, "  SKEY FLWN\n"),
    ]);
    assert_eq!(dims(&d), [1500]);
}
#[test]
fn a_gasket_without_dimension_counts_for_nothing() {
    let d = draw(&[
        on_x("PIPE", 0, 1000, ""),
        on_x("FLANGE", 1000, 1100, "  SKEY FLWN\n"),
        on_x("GASKET", 1100, 1105, "  STATUS UNDIMENSIONED\n"),
        on_x("FLANGE", 1105, 1205, "  SKEY FLWN\n"),
        on_x("PIPE", 1205, 2705, ""),
    ]);
    assert_eq!(dims(&d), [1100, 1600, 2700]);
}
#[test]
fn a_flange_at_the_end_is_not_measured_twice() {
    let d = draw(&[
        on_x("PIPE", 0, 1000, ""),
        on_x("FLANGE", 1000, 1100, "  SKEY FLWN\n"),
        on_x("GASKET", 1100, 1105, "  STATUS UNDIMENSIONED\n"),
    ]);
    assert_eq!(dims(&d), [1100]);
}
#[test]
fn an_angle_valve_is_measured_by_itself() {
    let d = draw(&[
        on_x("PIPE", 0, 1000, ""),
        "VALVE-ANGLE\n  END-POINT 1000 0 0 6\n  END-POINT 1300 -250 0 6\n  CENTRE-POINT 1300 0 0\n  SKEY RABW\n"
            .into(),
        "PIPE\n  END-POINT 1300 -250 0 6\n  END-POINT 1300 -2050 0 6\n".into(),
    ]);
    assert_eq!(dims(&d), [250, 300, 1000, 1800]);
}
#[test]
fn an_eccentric_reducer_counts_along_the_pipe() {
    let d = draw(&[
        on_x("PIPE", 0, 1000, ""),
        "REDUCER-ECCENTRIC\n  END-POINT 1000 0 0 6\n  END-POINT 1140 0 -30 4\n  SKEY REBW\n".into(),
        "PIPE\n  END-POINT 1140 0 -30 4\n  END-POINT 2640 0 -30 4\n".into(),
    ]);
    // Not 143, the length of its slanted centre line.
    assert_eq!(dims(&d), [1000, 1640, 2640]);
}
#[test]
fn an_eccentric_reducer_beside_a_tee_is_measured_with_it() {
    let d = draw(&[
        "TEE\n  END-POINT -200 0 0 6\n  END-POINT 200 0 0 6\n  CENTRE-POINT 0 0 0\n  BRANCH1-POINT 0 200 0 6\n  SKEY TEBW\n"
            .into(),
        "REDUCER-ECCENTRIC\n  END-POINT 200 0 0 6\n  END-POINT 340 0 -30 4\n  SKEY REBW\n".into(),
        "PIPE\n  END-POINT 0 200 0 6\n  END-POINT 0 1500 0 6\n".into(),
    ]);
    // The open leg of the tee, then tee and reducer apart and together.
    assert_eq!(dims(&d), [140, 200, 200, 340, 1500]);
}
#[test]
fn a_branch_between_the_axes_shows_how_the_tee_is_turned() {
    let tee = |y: i32, z: i32| {
        let adjoining = "  STATUS DOTTED-UNDIMENSIONED\n  MATERIAL-LIST EXCLUDE\n";
        draw(&[
            on_x("PIPE", 0, 800, ""),
            format!("TEE\n  END-POINT 800 0 0 6\n  END-POINT 1200 0 0 6\n  CENTRE-POINT 1000 0 0\n  BRANCH1-POINT 1000 {y} {z} 6\n  SKEY TEBW\n"),
            on_x("PIPE", 1200, 2300, ""),
            format!("PIPE\n  END-POINT 1000 {y} {z} 6\n  END-POINT 1000 {} {} 6\n{adjoining}", y * 4, z * 4),
        ])
    };
    assert_eq!(dims(&tee(200, 0)), [1000, 1300]);
    assert_eq!(dims(&tee(141, -141)), [141, 141, 1000, 1300]);
}
#[test]
fn a_run_ends_where_the_adjoining_line_begins() {
    let theirs = "  STATUS DOTTED-UNDIMENSIONED\n  MATERIAL-LIST EXCLUDE\n";
    let d = draw(&[
        on_x("PIPE", 0, 1000, ""),
        on_x("PIPE", 1000, 1900, theirs),
        "END-CONNECTION-PIPELINE\n  CO-ORDS 1000 0 0\n  CONNECTION-REFERENCE NEXT-LINE\n".into(),
    ]);
    assert_eq!(dims(&d), [1000]);
    // Written where this line ends, and not again at the far end of the part shown beyond.
    assert_eq!((text(&d, "SEE ISO"), text(&d, "NEXT-LINE")), (1, 1));
    assert_eq!((text(&d, "E 1000"), text(&d, "E 1900")), (1, 0));
    assert!(d.warnings.is_empty(), "{:?}", d.warnings);
}
#[test]
fn an_outlet_finds_its_sloping_header() {
    // Exporters round to 0.1 mm, which puts the outlet a little beside the axis of a header with a fall.
    let d = draw(&[
        "PIPE\n  END-POINT 0 0 0 6\n  END-POINT 8000 0 -40 6\n".into(),
        "OLET\n  CENTRE-POINT 3000 0 -14.7 6\n  BRANCH1-POINT 3000 100 -14.7 2\n  SKEY WTBW\n  ITEM-DESCRIPTION OUTLET\n"
            .into(),
        "PIPE\n  END-POINT 3000 100 -14.7 2\n  END-POINT 3000 900 -14.7 2\n".into(),
    ]);
    assert!(d.warnings.is_empty(), "{:?}", d.warnings);
    assert_eq!(dims(&d), [900, 3000, 5000]);
    // The list says which header the outlet is cut for.
    assert!(text(&d, "6 x 2") >= 1);
}
#[test]
fn an_outlet_with_a_flange_shows_its_weld() {
    let branch = |y: i32, z: i32, kind: &str, key: &str| {
        format!("{kind}\n  END-POINT 1000 {y} 0 2\n  END-POINT 1000 {z} 0 2\n  SKEY {key}\n")
    };
    let mut parts = vec![
        on_x("PIPE", 0, 2500, ""),
        "OLET\n  CENTRE-POINT 1000 0 0 6\n  BRANCH1-POINT 1000 130 0 2\n  SKEY WTBW\n".into(),
        branch(130, 700, "PIPE", "PIPE"),
    ];
    // To a pipe end the length from the header is enough.
    assert_eq!(dims(&draw(&parts)), [700, 1000, 1500]);
    // To a flange face the fitter also needs the piece that is welded together before.
    parts.push(branch(700, 760, "FLANGE", "FLWN"));
    assert_eq!(dims(&draw(&parts)), [130, 630, 760, 1000, 1500]);
}
#[test]
fn an_instrument_is_known_by_its_tag() {
    let d = draw(&[
        on_x("PIPE", 0, 1000, ""),
        on_x("INSTRUMENT", 1000, 1300, "  SKEY IIFL\n  TAG TI-0001\n"),
    ]);
    assert_eq!(text(&d, "TI-0001"), 1);
}
