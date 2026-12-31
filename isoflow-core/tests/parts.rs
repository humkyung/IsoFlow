use isoflow_core::{parse, render::render};
fn draw(kind: &str, key: &str) -> String {
    let data=format!("UNITS-CO-ORDS MM\nUNITS-BORE INCH\nPIPELINE-REFERENCE P\n{kind}\n    END-POINT 0 0 0 2\n    END-POINT 100 0 0 2\n    SKEY {key}\n");
    render(&parse(&data).unwrap()[0]).unwrap().svg
}
#[test]
fn supported_keys() {
    for (kind, key) in [
        ("CAP", "KA**"),
        ("PIPE-FIXED", "FPPL"),
        ("PIPE-FIXED", "FPFL"),
        ("INSTRUMENT", "II**"),
        ("INSTRUMENT", "OP"),
        ("INSTRUMENT", "SV**"),
        ("INSTRUMENT", "CV**"),
    ] {
        let s = draw(kind, key);
        assert!(s.contains(&format!("data-p0='{kind}' data-key='{key}'")));
        assert!(!s.contains(">?</text>"));
    }
}
#[test]
fn unknown_keys() {
    assert!(draw("CAP", "OP").contains(">?</text>"))
}
