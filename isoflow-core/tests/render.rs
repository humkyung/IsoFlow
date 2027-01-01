use isoflow_core::{parse, render::render};
const P: &str = include_str!("poc654.pcf");
const T: &str = include_str!("branch.pcf");
#[test]
fn original_dimensions_and_symbols() {
    let d = render(&parse(P).unwrap()[0]).unwrap();
    // The flange before the valve is measured with its pipe: 1229 + 140.
    for mm in [2229, 1958, 1369, 140, 267, 2000, 1500, 1000, 4500] {
        assert!(d.svg.contains(&format!(">{mm}</text>")), "{mm}")
    }
    assert_eq!(d.svg.matches(">140</text>").count(), 1);
    assert_eq!(d.warnings.len(), 1);
    assert!(d.warnings[0].contains("GLOBE"));
    let alt = render(&parse(&P.replace("SKEY VGFL", "SKEY VTFL")).unwrap()[0]).unwrap();
    assert!(alt.warnings.is_empty());
    assert_ne!(alt.svg, d.svg);
}
#[test]
fn branch_and_reordering() {
    let mut lines = parse(T).unwrap();
    for _ in 0..2 {
        let d = render(&lines[0]).unwrap();
        assert!(d.warnings.is_empty());
        assert_eq!(d.svg.matches(">2000</text>").count(), 2);
        assert!(d.svg.contains(">1850</text>"));
        assert!(d.svg.contains(">BRANCH</text>") || d.svg.contains("   BRANCH</text>"));
        assert!(!d.svg.contains("NaN"));
        lines[0].components.reverse();
    }
}
#[test]
fn unknown_is_reported() {
    // A checkout that turns the fixture into CRLF must not make the replacement a no-op.
    let text = T.replace("\r\n", "\n");
    assert!(text.contains("TEE\n"));
    let d = render(&parse(&text.replace("TEE\n", "UNKNOWN\n")).unwrap()[0]).unwrap();
    assert!(d.warnings.iter().any(|w| w.contains("UNKNOWN")));
}
#[test]
fn location_without_bore_weld_and_materials() {
    let data="UNITS-BORE INCH\nUNITS-CO-ORDS MM\nPIPELINE-REFERENCE W1\nPIPE\n END-POINT 0 0 0 6\n END-POINT 45 0 0 6\nWELD\n END-POINT 45 0 0 6\n END-POINT 45 0 0 6\nEND-CONNECTION-PIPELINE\n CO-ORDS 45 0 0\nMATERIALS\nITEM-CODE X";
    let p = &parse(data).unwrap()[0];
    assert_eq!(p.components.len(), 3);
    assert_eq!(isoflow_core::graph::build(p).terminals.len(), 1);
    assert!(render(p).unwrap().warnings.is_empty());
}
#[test]
fn a_socket_cap_may_be_written_before_its_pipe() {
    let mut line = parse("UNITS-BORE INCH\nUNITS-CO-ORDS MM\nPIPELINE-REFERENCE C1\nPIPE\n END-POINT 0 0 0 1\n END-POINT 500 0 0 1\nCAP\n END-POINT 500 0 0 1\n SKEY KASW").unwrap().remove(0);
    let bar = |d: &isoflow_core::render::Drawing| d.svg.matches("stroke-width='0.4'").count();
    let after = render(&line).unwrap();
    line.components.reverse();
    let before = render(&line).unwrap();
    assert!(bar(&after) > 0);
    assert_eq!(bar(&before), bar(&after));
    assert!(!before.svg.contains("NaN"));
}
