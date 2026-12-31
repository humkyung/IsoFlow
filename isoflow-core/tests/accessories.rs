use isoflow_core::{parse, render::render};
fn sheet(extra: &str) -> String {
    let f=format!("UNITS-CO-ORDS MM\nUNITS-BORE INCH\nPIPELINE-REFERENCE DEMO\nPIPE\n    END-POINT 0 0 0 4\n    END-POINT 1000 0 0 4\n    COMPONENT-IDENTIFIER 10\n{extra}");
    render(&parse(&f).unwrap()[0]).unwrap().svg
}
#[test]
fn arrow_directions() {
    let arrows = ["1", "2", "3", "0"]
        .map(|v| sheet(&format!("FLOW-ARROW\n    CO-ORDS 300 0 0\n    FLOW {v}")));
    assert_ne!(
        arrows[0].rsplit("</title>").next(),
        arrows[1].rsplit("</title>").next()
    );
    // Both ways: one head more than a one-way arrow.
    let heads = |s: &str| {
        let group = s.split("data-kind='FLOW-ARROW'").nth(1).unwrap();
        let group = group.split("</g>").next().unwrap();
        group.matches("<polyline").count()
    };
    assert_eq!((heads(&arrows[0]), heads(&arrows[2])), (1, 2));
    assert!(!arrows[3].contains("aux-"));
}
#[test]
fn accessory_records_are_not_pipe_segments() {
    let s=sheet("SUPPORT\n    CO-ORDS 200 0 0 4\n    SUPPORT-DIRECTION SOUTH\nBOLT\n    MASTER-COMPONENT-IDENTIFIER 10\n    CO-ORDS 0 0 0\n    BOLT-QUANTITY 12\nEND-POSITION-OPEN\n    CO-ORDS 1000 0 0\nEND-POSITION-CLOSED\n    CO-ORDS 0 0 0");
    assert_eq!(s.matches("data-host='4'").count(), 4);
    assert_eq!(s.matches("id='record-").count(), 1);
    assert!(s.contains(">12</text>"));
}
