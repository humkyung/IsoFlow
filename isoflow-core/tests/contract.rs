use isoflow_core::{graph::build, parse};
const MF: &str = include_str!("markupflow.pcf");
fn case(records: &str) -> String {
    format!("UNITS-BORE INCH\nUNITS-CO-ORDS MM\nPIPELINE-REFERENCE A\n{records}")
}
const PIPE: &str = "PIPE\n    END-POINT 0 0 0 6\n    END-POINT 100 0 0 6\n";
#[test]
fn actual_writer_contract() {
    let lines = parse(MF).unwrap();
    assert_eq!(lines.len(), 1);
    let p = &lines[0];
    assert_eq!(p.reference, "6-CS-654");
    assert_eq!(p.components.len(), 10);
    assert_eq!(p.components[1].attributes[0].1, "6-CS-655");
    assert_eq!(p.components[8].skey.as_deref(), Some("VTFL"));
    assert_eq!(p.components[3].centre, Some([2229., 0., 0.]));
    let g = build(p);
    assert_eq!(g.joints.len(), 9);
    assert_eq!(g.joints.iter().filter(|v| v.len() == 2).count(), 7);
    assert!(g.warnings.is_empty());
    assert_eq!(g.terminals.len(), 2);
}
#[test]
fn branch_and_reducer() {
    let input=case(&format!("{PIPE}TEE\n END-POINT 100.0005 0 0 6\n END-POINT 200 0 0 6\n CENTRE-POINT 150 0 0\n BRANCH1-POINT 150 50 0 4\nREDUCER-CONCENTRIC\n END-POINT 150 50 0 4\n END-POINT 150 150 0 2"));
    let g = build(&parse(&input).unwrap()[0]);
    assert!(g.joints.contains(&vec![(0, 1), (1, 0)]));
    assert!(g.joints.contains(&vec![(1, 2), (2, 0)]));
    assert_eq!(g.joints.len(), 5);
}
#[test]
fn isolate_lines_and_do_not_split_on_crossing() {
    let input = case(&format!(
        "{PIPE}PIPE\n END-POINT 50 -10 0 6\n END-POINT 50 10 0 6\nPIPELINE-REFERENCE B\n{PIPE}"
    ));
    let lines = parse(&input).unwrap();
    assert_eq!(lines.len(), 2);
    assert_eq!(build(&lines[0]).joints.len(), 4);
    assert_eq!(build(&lines[1]).joints.len(), 2);
}
#[test]
fn bore_mismatch_is_not_a_connection() {
    let inp = case(&format!(
        "{PIPE}PIPE\n END-POINT 100 0 0 4\n END-POINT 200 0 0 4"
    ));
    let g = build(&parse(&inp).unwrap()[0]);
    assert_eq!(g.joints.len(), 4);
    assert_eq!(g.warnings.len(), 1);
}
#[test]
fn four_way_and_support() {
    let p=parse(&case("CROSS\n END-POINT 0 0 0 6\n END-POINT 2 0 0 6\n BRANCH1-POINT 1 1 0 6\n BRANCH2-POINT 1 -1 0 6\n CENTRE-POINT 1 0 0\nSUPPORT\n CO-ORDS 0 0 0 6")).unwrap();
    assert_eq!(build(&p[0]).joints.len(), 4);
}
#[test]
fn bad_input() {
    for s in [
        "",
        "PIPE",
        "ELBOW\n END-POINT 0 0 0 4",
        "PIPE\n END-POINT NaN 0 0 6",
        "PIPE\n END-POINT 0 0 0 0",
    ] {
        assert!(parse(&case(s)).is_err());
    }
    assert!(parse(&MF.replace("INCH", "MM")).is_err());
}
#[test]
fn cli_status() {
    let iso = env!("CARGO_BIN_EXE_iso");
    assert!(!std::process::Command::new(iso)
        .arg("Cargo.toml")
        .output()
        .unwrap()
        .status
        .success());
    assert!(std::process::Command::new(iso)
        .arg("tests/markupflow.pcf")
        .output()
        .unwrap()
        .status
        .success());
}
#[test]
fn outlet_links_to_host_without_splitting_pipe() {
    let inp=case(&format!("{PIPE}OLET\n CENTRE-POINT 50 0 0\n BRANCH1-POINT 50 30 0 2\nPIPE\n END-POINT 50 30 0 2\n END-POINT 50 90 0 2"));
    let g = build(&parse(&inp).unwrap()[0]);
    assert_eq!(g.olet_hosts.get(&1), Some(&0));
    assert_eq!(g.joints.len(), 4);
    assert!(g.warnings.is_empty());
}
