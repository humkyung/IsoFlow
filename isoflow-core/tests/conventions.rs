//! Conventions of issued isometrics: what is measured, what is listed and what is written at the ends.
use isoflow_core::{
    parse,
    render::{render, Drawing},
};
const HEAD: &str = "UNITS-BORE INCH\nUNITS-CO-ORDS MM\nPIPELINE-REFERENCE L1\n";
fn draw(body: &str) -> Drawing {
    render(&parse(&format!("{HEAD}{body}")).unwrap()[0]).unwrap()
}
fn count(d: &Drawing, text: &str) -> usize {
    d.svg.matches(&format!(">{text}</text>")).count()
}
fn part(kind: &str, a: &str, b: &str, rest: &str) -> String {
    format!("{kind}\n  END-POINT {a} 6\n  END-POINT {b} 6\n{rest}")
}
#[test]
fn flanges_and_gaskets_are_measured_with_their_pipe() {
    let d = draw(
        &[
            part("FLANGE", "0 0 0", "100 0 0", ""),
            part("PIPE", "100 0 0", "1100 0 0", ""),
            part("FLANGE", "1100 0 0", "1200 0 0", ""),
            part("GASKET", "1200 0 0", "1203 0 0", ""),
            part("VALVE", "1203 0 0", "1500 0 0", "  SKEY VTFL\n"),
        ]
        .concat(),
    );
    assert_eq!(count(&d, "1203"), 1);
    assert_eq!(count(&d, "297"), 1);
    assert_eq!(count(&d, "100"), 0);
    // The cut list keeps the real pipe length.
    assert_eq!(count(&d, "1000"), 2);
}
#[test]
fn a_branch_outlet_divides_the_dimension() {
    let d = draw(&format!(
        "{}OLET\n  CENTRE-POINT 1911 0 0\n  BRANCH1-POINT 1911 60 0 2\n  SKEY WTBW\n{}",
        part("PIPE", "0 0 0", "3211 0 0", ""),
        "PIPE\n  END-POINT 1911 60 0 2\n  END-POINT 1911 400 0 2\n"
    ));
    assert_eq!((count(&d, "1911"), count(&d, "1300")), (1, 1));
}
#[test]
fn a_line_that_starts_on_another_header_is_complete() {
    let d = draw(
        "OLET\n  CENTRE-POINT 0 0 0\n  BRANCH1-POINT 0 60 0 2\n  SKEY WTBW\nPIPE\n  END-POINT 0 60 0 2\n  END-POINT 0 900 0 2\nEND-CONNECTION-PIPELINE\n  CO-ORDS 0 0 0\n  CONNECTION-REFERENCE HEADER-1\n",
    );
    assert!(d.warnings.is_empty(), "{:?}", d.warnings);
    assert_eq!(count(&d, "SEE ISO"), 1);
    assert_eq!(count(&d, "HEADER-1"), 1);
}
#[test]
fn a_skewed_run_shows_its_legs() {
    let d = draw(&part("PIPE", "0 0 0", "0 701 702", ""));
    assert_eq!((count(&d, "701"), count(&d, "702")), (1, 1));
    // Sloped piping is not skewed: it gets its fall instead of a box.
    let d = draw(&part("PIPE", "0 0 0", "5000 0 -20", ""));
    assert!(d.svg.contains("SLOPE 1:250"));
    assert_eq!(count(&d, "20"), 0);
}
#[test]
fn ends_carry_their_place() {
    let d = draw(&part(
        "PIPE",
        "101500 202500 -1250",
        "102500 202500 -1250",
        "",
    ));
    for t in ["E 101500", "E 102500", "N 202500", "EL -1250"] {
        assert!(count(&d, t) >= 1, "{t}")
    }
}
#[test]
fn excluded_parts_are_drawn_but_not_listed() {
    let body = |x: &str| {
        part("PIPE", "0 0 0", "1000 0 0", "  ITEM-DESCRIPTION OURS\n")
            + &part(
                "PIPE",
                "1000 0 0",
                "1700 0 0",
                &format!("  ITEM-DESCRIPTION THEIRS\n{x}"),
            )
    };
    let d = draw(&body("  MATERIAL-LIST EXCLUDE\n"));
    assert_eq!(count(&d, "THEIRS"), 0);
    assert_eq!(count(&d, "&lt;2&gt;"), 0);
    assert_eq!(count(&d, "700"), 1);
    assert_eq!(count(&draw(&body("")), "THEIRS"), 1);
}
#[test]
fn adjoining_parts_are_broken_lines_without_dimensions() {
    let d = draw(
        &(part("PIPE", "0 0 0", "1000 0 0", "")
            + &part(
                "PIPE",
                "1000 0 0",
                "1700 0 0",
                "  STATUS DOTTED-UNDIMENSIONED\n  MATERIAL-LIST EXCLUDE\n",
            )),
    );
    assert_eq!(d.svg.matches("stroke-dasharray").count(), 1);
    assert_eq!(count(&d, "700"), 0);
}
#[test]
fn closed_ends_need_one_port_only() {
    for (kind, key) in [
        ("CAP", "KABW"),
        ("FLANGE-BLIND", "FLBL"),
        ("INSTRUMENT", "IIFL"),
    ] {
        let d = draw(
            &(part("PIPE", "0 0 0", "1000 0 0", "")
                + &format!("{kind}\n  END-POINT 1000 0 0 6\n  SKEY {key}\n")),
        );
        assert!(d.warnings.is_empty(), "{kind}: {:?}", d.warnings);
        assert_eq!(count(&d, "?"), 0);
        assert!(!d.svg.contains("NaN"));
    }
}
#[test]
fn an_unknown_part_without_key_is_reported() {
    let d = draw(&part("MISC-COMPONENT", "0 0 0", "300 0 0", ""));
    assert_eq!(d.warnings[0].code, "symbol");
    assert_eq!(count(&d, "?"), 1);
    let d = draw(&part(
        "MISC-COMPONENT",
        "0 0 0",
        "300 0 0",
        "  ITEM-DESCRIPTION Y-STRAINER\n",
    ));
    assert!(d.warnings.is_empty());
}
#[test]
fn a_blind_without_state_is_not_drawn_as_closed() {
    let d = draw(&part("MISC-COMPONENT", "0 0 0", "20 0 0", "  SKEY SB\n"));
    assert_eq!(d.warnings[0].code, "state");
    assert_eq!(count(&d, "NA"), 1);
}
#[test]
fn text_stays_inside_the_sheet() {
    let long =
        "가나다라마바사 배관 스풀 설명이 매우 길어서 한 줄에 들어가지 않는 품목 <A&B> 'x' \u{1}끝";
    let d = draw(&part(
        "PIPE",
        "0 0 0",
        "1000 0 0",
        &format!("  ITEM-DESCRIPTION {long}\n"),
    ));
    // No raw control character or quote may reach the XML.
    assert!(!d.svg.contains('\u{1}'));
    assert!(d.svg.contains("&lt;A&amp;B&gt; &apos;x&apos;"));
    // Two lines in the table, neither wider than its column at one em per Hangul.
    let rows: Vec<_> = d
        .svg
        .lines()
        .filter(|l| l.starts_with("<text x='318.000'"))
        .collect();
    let hangul = |l: &&&str| l.chars().any(|c| ('가'..='힣').contains(&c));
    let wrapped = rows.iter().filter(hangul).count();
    // "DESCRIPTION", the "PIPE" group, and the text itself.
    assert_eq!((rows.len(), wrapped), (4, 2), "{rows:#?}");
}
/// Points of the first line drawn for a record of this kind.
fn shape(d: &Drawing, kind: &str) -> Vec<(f64, f64)> {
    let group = d
        .svg
        .split(&format!("<title>{kind}</title>"))
        .nth(1)
        .unwrap();
    let points = group
        .split("points='")
        .nth(1)
        .unwrap()
        .split('\'')
        .next()
        .unwrap();
    points
        .split(' ')
        .map(|p| p.split_once(',').unwrap())
        .map(|(x, y)| (x.parse().unwrap(), y.parse().unwrap()))
        .collect()
}
#[test]
fn symbols_keep_one_paper_size() {
    // Issued isometrics are not to scale: a 30 inch elbow is as small as a 3 inch one, beside any length of pipe.
    let size = |bore: f64, pipe: f64| {
        let (r, far) = (bore * 38.1, pipe + bore * 38.1);
        let d = draw(&format!(
            "PIPE\n END-POINT 0 0 0 {bore}\n END-POINT {pipe} 0 0 {bore}\nELBOW\n END-POINT {pipe} 0 0 {bore}\n END-POINT {far} {r} 0 {bore}\n CENTRE-POINT {far} 0 0\n SKEY ELBW\nPIPE\n END-POINT {far} {r} 0 {bore}\n END-POINT {far} {} 0 {bore}\n",
            r + pipe
        ));
        let p = shape(&d, "ELBOW");
        let (a, b) = (p[0], p[p.len() - 1]);
        ((a.0 - b.0).hypot(a.1 - b.1) * 100.).round() / 100.
    };
    let first = size(3., 900.);
    assert!((7. ..11.).contains(&first), "{first} mm");
    for (bore, pipe) in [(30., 900.), (3., 40000.), (30., 40000.)] {
        assert_eq!(size(bore, pipe), first, "{bore} inch, {pipe} mm")
    }
}
#[test]
fn a_coupled_riser_is_measured_once() {
    let mut body = String::new();
    let mut z = 0;
    for (kind, l) in [
        ("PIPE", 4000),
        ("COUPLING", 20),
        ("PIPE", 6000),
        ("COUPLING", 20),
        ("PIPE", 6000),
        ("COUPLING", 20),
        ("PIPE", 5000),
    ] {
        body += &part(
            kind,
            &format!("0 0 {z}"),
            &format!("0 0 {}", z + l),
            if kind == "PIPE" { "" } else { "  SKEY COSW\n" },
        );
        z += l
    }
    let d = draw(&body);
    let dims: usize = ["4020", "6020", "5000"].iter().map(|t| count(&d, t)).sum();
    // Every run once; the last pipe is also in the cut list.
    assert_eq!((dims, count(&d, "6020")), (5, 2), "{}", d.svg);
    assert_eq!(d.conflicts, 0);
}
#[test]
fn a_bolted_joint_has_one_arrow() {
    let d = draw(
        &[
            part("PIPE", "0 0 0", "1000 0 0", ""),
            part("FLANGE", "1000 0 0", "1080 0 0", "  SKEY FLWN\n  ITEM-DESCRIPTION WN\n"),
            part(
                "GASKET",
                "1080 0 0",
                "1083 0 0",
                "  ITEM-DESCRIPTION SPIRAL\n  BOLT-ITEM-DESCRIPTION STUD\n  BOLT-DIA 0.625\n  BOLT-LENGTH 105\n  BOLT-QUANTITY 8\n",
            ),
            part("FLANGE", "1083 0 0", "1163 0 0", "  SKEY FLWN\n  ITEM-DESCRIPTION WN\n"),
            part("PIPE", "1163 0 0", "2163 0 0", ""),
        ]
        .concat(),
    );
    // Flange, gasket and bolts are named together, and both flanges are the same item.
    assert_eq!((count(&d, "G3"), count(&d, "B4")), (1, 1));
    assert_eq!(count(&d, "F2"), 2);
    assert_eq!(count(&d, "5/8 x 105"), 1);
}
#[test]
fn a_bolt_length_is_written_without_padding() {
    let bolted = |z: i32, length: &str| {
        part(
            "GASKET",
            &format!("{z} 0 0"),
            &format!("{} 0 0", z + 3),
            &format!("  BOLT-DIA 0.625\n  BOLT-LENGTH {length}\n  BOLT-QUANTITY 8\n"),
        ) + &part(
            "PIPE",
            &format!("{} 0 0", z + 3),
            &format!("{} 0 0", z + 1000),
            "",
        )
    };
    let d = draw(
        &[
            part("PIPE", "0 0 0", "1000 0 0", ""),
            bolted(1000, "89.0000"),
            bolted(2000, "89"),
            bolted(3000, "88.9000"),
            bolted(4000, "100"),
            // Not a number: as it came.
            bolted(5000, "3-1/2"),
        ]
        .concat(),
    );
    // The first two are one item of 16, so the length is there once.
    for t in ["5/8 x 89", "5/8 x 88.9", "5/8 x 100", "5/8 x 3-1/2", "16"] {
        assert_eq!(count(&d, t), 1, "{t}");
    }
    assert!(!d.svg.contains(".0000"));
}
#[test]
fn a_support_type_is_written_once() {
    let mut body = part("PIPE", "0 0 0", "20000 0 0", "");
    for i in 1..=5 {
        body += &format!(
            "SUPPORT\n  CO-ORDS {} 0 0 6\n  SUPPORT-DIRECTION DOWN\n  NAME WP1\n",
            i * 3000
        )
    }
    let d = draw(&(body + "SUPPORT\n  CO-ORDS 19000 0 0 6\n  NAME G1-77\n"));
    assert_eq!((count(&d, "WP1 (TYP.)"), count(&d, "WP1")), (1, 0));
    assert_eq!(count(&d, "G1-77"), 1);
}
#[test]
fn title_block_shows_revision() {
    let text = format!(
        "{HEAD}  REVISION C2\n{}",
        part("PIPE", "0 0 0", "1000 0 0", "")
    );
    let d = render(&parse(&text).unwrap()[0]).unwrap();
    assert_eq!(count(&d, "C2"), 1);
}
#[test]
fn title_block_shows_pid_number() {
    let pipe = part("PIPE", "0 0 0", "1000 0 0", "");
    let d = render(&parse(&format!("{HEAD}  PID-NO D-100-01\n{pipe}")).unwrap()[0]).unwrap();
    assert_eq!(count(&d, "D-100-01"), 1);
}
#[test]
fn title_block_lists_pipe_sizes_largest_first() {
    let sized = |bores: &[&str]| {
        let parts: String = bores
            .iter()
            .enumerate()
            .map(|(i, b)| {
                let (from, to) = (i * 2000, i * 2000 + 1000);
                format!("PIPE\n  END-POINT {from} 0 0 {b}\n  END-POINT {to} 0 0 {b}\n")
            })
            .collect();
        // The flange is a part of another size: only the pipe is listed.
        let flange = "FLANGE\n  END-POINT 90000 0 0 12\n  END-POINT 90100 0 0 12\n";
        render(&parse(&format!("{HEAD}{parts}{flange}")).unwrap()[0]).unwrap()
    };
    assert_eq!(
        count(&sized(&["0.75", "6", "1.5", "6"]), "6, 1-1/2, 3/4"),
        1
    );
    // Sizes that do not fit are counted, never cut in the middle of a number.
    let many = sized(&["0.5", "0.75", "1.5", "2", "3", "4", "6", "10"]);
    assert_eq!(count(&many, "10, 6, 4, 3, 2, 1-1/2 +2"), 1);
}
#[test]
fn title_block_takes_sizes_of_parts_without_pipe() {
    let text = format!("{HEAD}FLANGE\n  END-POINT 0 0 0 4\n  END-POINT 100 0 0 4\nREDUCER-CONCENTRIC\n  END-POINT 100 0 0 4\n  END-POINT 250 0 0 3\n");
    let d = render(&parse(&text).unwrap()[0]).unwrap();
    assert_eq!(count(&d, "4, 3"), 1);
}
#[test]
fn caller_notes_are_printed_first() {
    let text = format!(
        "{HEAD}  REVIEW-NOTE1 NOT DRAWN: 밸브 V-1\n  REVIEW-NOTE2 MIXED PIPING SPEC\n{}",
        part("PIPE", "0 0 0", "1000 0 0", "")
    );
    let d = render(&parse(&text).unwrap()[0]).unwrap();
    let codes: Vec<_> = d.warnings.iter().map(|w| w.code).collect();
    assert_eq!(codes, ["note", "note"]);
    assert_eq!(count(&d, "NOT DRAWN: 밸브 V-1"), 1);
    assert_eq!(count(&d, "MIXED PIPING SPEC"), 1);
    assert_eq!(count(&d, "NO OPEN ITEMS"), 0);
}
#[test]
fn report_lists_sheets_and_codes() {
    let dir = std::env::temp_dir().join(format!("isoflow-report-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (pcf, svg, report) = (dir.join("a.pcf"), dir.join("a.svg"), dir.join("a.json"));
    std::fs::write(
        &pcf,
        format!(
            "{HEAD}{}",
            part(
                "MISC-COMPONENT",
                "0 0 0",
                "20 0 0",
                "  SKEY SB\n  ITEM-DESCRIPTION 6\" \\ 맹판\n"
            )
        ),
    )
    .unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_iso"))
        .args([&pcf, &svg, &report])
        .output()
        .unwrap();
    assert!(out.status.success());
    let text = std::fs::read_to_string(&report).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(
        text.contains(r#""sheets":[{"file":"a.svg","conflicts":"#),
        "{text}"
    );
    assert!(
        text.contains(r#""code":"state","line":4,"item":"6\" \\ 맹판""#),
        "{text}"
    );
}
