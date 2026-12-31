use isoflow_core::{parse, render::render};
fn draw(kind: &str, key: &str) -> String {
    let data=format!("UNITS-CO-ORDS MM\nUNITS-BORE INCH\nPIPELINE-REFERENCE P\n{kind}\n    END-POINT 0 0 0 2\n    END-POINT 100 0 0 2\n    SKEY {key}\n");
    render(&parse(&data).unwrap()[0]).unwrap().svg
}
#[test]
fn actual_keys() {
    for (kind, key) in [
        ("COUPLING", "COSW"),
        ("COUPLING", "COCP "),
        ("COUPLING", "NRSC"),
        ("FLANGE-BLIND", "FLBL"),
    ] {
        let s = draw(kind, key);
        assert!(s.contains(&format!("data-p1='{kind}' data-key='{}'", key.trim())));
        assert!(!s.contains(">?</text>"));
    }
}
#[test]
fn wrong_family() {
    assert!(draw("COUPLING", "FLBL").contains(">?</text>"));
    assert!(draw("FLANGE-BLIND", "COSW").contains(">?</text>"))
}
