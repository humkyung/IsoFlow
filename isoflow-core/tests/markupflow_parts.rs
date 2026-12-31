//! Every component kind and SKEY MarkupFlow's PcfWriter can emit (pcf/skeys.json) must resolve to a drawn symbol.
//! Keys carry a real end suffix (KABW, CVFL), not the catalogue wildcard (KA**), and closing parts have a single end.
use isoflow_core::{parse, render::render};

const HEAD: &str = "UNITS-BORE INCH\r\nUNITS-CO-ORDS MM\r\nPIPELINE-REFERENCE P\r\n";
const PIPE: &str = "PIPE\r\n    END-POINT 0 0 0 6\r\n    END-POINT 1000 0 0 6\r\n";

/// A pipe followed by the part, so a single-ended part has a run to close.
fn check(name: &str, record: &str) -> Option<String> {
    let text = format!("{HEAD}{PIPE}{}", record.replace('\n', "\r\n"));
    let d = match parse(&text).and_then(|l| render(&l[0])) {
        Ok(d) => d,
        Err(e) => return Some(format!("{name}: {e}")),
    };
    let bad: Vec<_> = d
        .warnings
        .iter()
        .filter(|w| {
            ["unsupported", "unverified", "not drawn", "generic"]
                .iter()
                .any(|b| w.contains(b))
        })
        .cloned()
        .collect();
    (d.svg.contains(">?</text>") || !bad.is_empty()).then(|| format!("{name}: {bad:?}"))
}
fn two(kind: &str, key: &str) -> String {
    format!("{kind}\n    END-POINT 1000 0 0 6\n    END-POINT 1200 0 0 6\n    SKEY {key}\n")
}
fn one(kind: &str, key: &str) -> String {
    format!("{kind}\n    END-POINT 1000 0 0 6\n    SKEY {key}\n")
}
#[test]
fn every_writer_part_is_drawn() {
    let mut failed = vec![];
    for (kind, key) in [
        ("REDUCER-CONCENTRIC", "RCBW"),
        ("REDUCER-ECCENTRIC", "REBW"),
        ("FLANGE", "FLWN"),
        ("GASKET", "GASK"),
        ("VALVE", "VTFL"),
        ("VALVE", "VGFL"),
        ("VALVE", "VBFL"),
        ("VALVE", "VVFL"),
        ("VALVE", "VVBW"),
        ("VALVE", "VVSW"),
        ("VALVE", "VVSC"),
        ("VALVE", "VNFL"),
        ("VALVE", "VPFL"),
        ("VALVE", "VYFL"),
        ("VALVE", "VDFL"),
        ("INSTRUMENT", "CVFL"),
        ("INSTRUMENT", "MVFL"),
        ("INSTRUMENT", "IIFL"),
        ("CAP", "KABW"),
        ("CAP", "KASW"),
        ("CAP", "KASC"),
        ("FLANGE-BLIND", "FLBL"),
        ("MISC-COMPONENT", "SB"),
        ("FILTER", "FIFL"),
        ("FILTER", "FIBW"),
        ("COUPLING", "COSC"),
    ] {
        failed.extend(check(&format!("{kind} {key}"), &two(kind, key)));
    }
    for (kind, key) in [
        ("FLANGE-BLIND", "FLBL"),
        ("INSTRUMENT", "IIFL"),
        ("CAP", "KABW"),
    ] {
        failed.extend(check(&format!("{kind} {key} one end"), &one(kind, key)));
    }
    for key in ["AVFL", "AVBW", "AVSW", "AVSC", "ARFL"] {
        let r = format!("VALVE-ANGLE\n    END-POINT 1000 0 0 6\n    END-POINT 1200 200 0 6\n    CENTRE-POINT 1200 0 0\n    SKEY {key}\n");
        failed.extend(check(&format!("VALVE-ANGLE {key}"), &r));
    }
    for (kind, key, branch2) in [
        ("TEE", "TEBW", ""),
        ("VALVE-3WAY", "V3FL", ""),
        ("VALVE-4WAY", "V4FL", "    BRANCH2-POINT 1100 -100 0 6\n"),
    ] {
        let r = format!("{kind}\n    END-POINT 1000 0 0 6\n    END-POINT 1200 0 0 6\n    CENTRE-POINT 1100 0 0\n    BRANCH1-POINT 1100 100 0 6\n{branch2}    SKEY {key}\n");
        failed.extend(check(&format!("{kind} {key}"), &r));
    }
    for key in ["WTBW", "SKSW", "THSC"] {
        let r = format!(
            "OLET\n    CENTRE-POINT 500 0 0\n    BRANCH1-POINT 500 100 0 2\n    SKEY {key}\n"
        );
        failed.extend(check(&format!("OLET {key}"), &r));
    }
    for key in ["SKID", "GUID", "01HG", "ANCH", "SPRG", "01LS"] {
        let r = format!("SUPPORT\n    CO-ORDS 500 0 0 6\n    SKEY {key}\n");
        failed.extend(check(&format!("SUPPORT {key}"), &r));
    }
    // Uncoded parts from a source model carry no SKEY at all.
    let r = "MISC-COMPONENT\n    END-POINT 1000 0 0 6\n    END-POINT 1200 0 0 6\n    ITEM-DESCRIPTION SP01\n";
    let d = render(&parse(&format!("{HEAD}{PIPE}{r}")).unwrap()[0]).unwrap();
    assert!(d.warnings.iter().any(|w| w.contains("MISC-COMPONENT")));
    assert!(
        failed.is_empty(),
        "{} parts have no symbol:\n{}",
        failed.len(),
        failed.join("\n")
    );
}

/// A strainer between a pipe and a flanged joint. MarkupFlow writes no SKEY for it, because no key names two different ends.
fn strainer(skey: &str) -> isoflow_core::render::Drawing {
    let r = format!(
        "FILTER\n    END-POINT 1000 0 0 6\n    END-POINT 1300 0 0 6\n{skey}    ITEM-DESCRIPTION STRAINER T-TYPE BWxFLGD\n\
         GASKET\n    END-POINT 1300 0 0 6\n    END-POINT 1303 0 0 6\n    SKEY GASK\n\
         FLANGE\n    END-POINT 1303 0 0 6\n    END-POINT 1390 0 0 6\n    SKEY FLWN\n\
         PIPE\n    END-POINT 1390 0 0 6\n    END-POINT 2390 0 0 6\n"
    );
    render(&parse(&format!("{HEAD}{PIPE}{r}").replace('\n', "\r\n")).unwrap()[0]).unwrap()
}
#[test]
fn a_strainer_without_key_is_drawn_and_keeps_its_weld() {
    // Butt welds are the only circles filled with the pen colour.
    let welds = |d: &isoflow_core::render::Drawing| {
        d.svg
            .lines()
            .filter(|l| l.starts_with("<circle") && l.contains("fill='#16191d'"))
            .count()
    };
    let d = strainer("");
    assert!(d.warnings.is_empty(), "{:?}", d.warnings);
    assert!(d.svg.contains(">STR</text>") && !d.svg.contains(">?</text>"));
    // Welded to the pipe, bolted at the other side: one weld more than with flanges on both ends.
    assert_eq!(welds(&d), welds(&strainer("    SKEY FIFL\n")) + 1);
    // A key that is not a strainer's is still reported.
    assert!(!strainer("    SKEY ZZFL\n").warnings.is_empty());
}
