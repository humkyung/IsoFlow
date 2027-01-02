//! Symbol files in and out. All symbols and numbers are made up.
use isoflow_core::symbol_io::{export, import, Format, Options};
use serde_json::{json, Value};
use std::{fs, process::Command};

/// A record 501: key of its own, base key, operator, orientation.
fn head(new: &str, base: &str, top: &str, orientation: i64) -> String {
    let mut out = format!(" 501 {new:<5} {base:<4} {top:<4} ");
    for n in [100, orientation, 0, 0, 0, 0, 0, 0, 0, 0, 0] {
        out += &format!("{n:>8}")
    }
    out + "\n"
}
/// The records 502 of a symbol.
fn body(steps: &[(i64, i64, i64)]) -> String {
    let mut out = String::new();
    for part in steps.chunks(4) {
        out += &format!(" 502 {:>9}{:>8}{:>8}", part[0].0, part[0].1, part[0].2);
        for i in 1..4 {
            let (a, x, y) = part.get(i).copied().unwrap_or_default();
            out += &format!("{a:>8}{x:>8}{y:>8}")
        }
        out += &format!("{:>8}\n", 0)
    }
    out
}
/// Two triangles, a stem with a bar on it.
const GATE: &[(i64, i64, i64)] = &[
    (1, 0, 150),
    (2, 0, 300),
    (2, 600, 0),
    (2, 600, 300),
    (2, 0, 0),
    (2, 0, 150),
    (6, 300, 150),
    (1, 600, 150),
];
const STEM: &[(i64, i64, i64)] = &[
    (1, 0, 0),
    (2, 360, 0),
    (1, 360, 140),
    (2, 360, -140),
    (1, 360, 0),
];
fn read(text: &str) -> Value {
    with(text.as_bytes(), None, Some(100.))
}
fn with(bytes: &[u8], format: Option<Format>, unit: Option<f64>) -> Value {
    import(bytes, Options { format, unit })
}
fn item<'a>(v: &'a Value, key: &str) -> &'a Value {
    let all = v["items"].as_array().unwrap();
    all.iter()
        .find(|i| i["key"] == key)
        .unwrap_or_else(|| panic!("{key} in {v}"))
}
/// The drawing for a kind.
fn drawn<'a>(v: &'a Value, key: &str, kind: &str) -> Option<&'a Value> {
    let all = item(v, key)["drawings"].as_array().unwrap();
    all.iter()
        .map(|d| &d["definition"])
        .find(|d| d["kinds"].as_array().unwrap().iter().any(|k| *k == kind))
}
/// Code, line, column and slot of every problem.
fn places(v: &Value) -> Vec<(String, u64, u64, u64)> {
    let n = |p: &Value, k: &str| p[k].as_u64().unwrap();
    let list = v.as_array().unwrap().iter();
    list.map(|p| {
        let code = p["code"].as_str().unwrap().to_owned();
        (code, n(p, "line"), n(p, "column"), n(p, "slot"))
    })
    .collect()
}
fn codes(v: &Value) -> Vec<String> {
    places(v).into_iter().map(|p| p.0).collect()
}
/// A set in which every definition answers for a key of its own or the given one.
fn set(rules: &[(&str, &str, Value)]) -> String {
    let defs: Vec<Value> = rules
        .iter()
        .enumerate()
        .map(|(i, (kind, _, d))| {
            let mut d = d.clone();
            (d["id"], d["version"], d["kinds"]) = (json!(format!("d{i}")), json!(1), json!([kind]));
            d
        })
        .collect();
    let rules: Vec<Value> = rules
        .iter()
        .enumerate()
        .map(|(i, (kind, key, _))| {
            let family = if key.ends_with("**") { "family" } else { "exact" };
            json!({"id": format!("r{i}"), "scope": "project", "kind": kind, "match": family, "key": key, "symbolId": format!("d{i}"), "symbolVersion": 1})
        })
        .collect();
    json!({"schemaVersion": 1, "setId": "io", "revision": 1, "baseVersion": "isoflow-1", "rules": rules, "definitions": defs}).to_string()
}
fn line(points: Value, closed: bool) -> Value {
    json!({"type": "polyline", "points": points, "closed": closed, "fill": if closed { "paper" } else { "none" }, "width": 0.35})
}

#[test]
fn a_valve_gets_its_operator_and_its_anchors() {
    let text = head("", "VT", "01SP", 0) + &body(GATE) + &head("", "01SP", "", 0) + &body(STEM);
    let v = read(&text);
    assert_eq!((&v["format"], &v["unit"]), (&json!("ascii"), &json!(100.)));
    let i = item(&v, "VT**");
    assert_eq!(
        (&i["kinds"], &i["problems"]),
        (&json!(["VALVE"]), &json!([]))
    );
    let d = drawn(&v, "VT**", "VALVE").unwrap();
    assert_eq!(
        d["anchors"],
        json!({"arrive": [-3., 0.], "leave": [3., 0.], "spindle": [0., 3.6]})
    );
    assert_eq!(d["direction"], json!({"axis": "ports", "side": "spindle"}));
    // The body closes on itself, the operator stands upright on it.
    assert_eq!(d["shapes"][0]["closed"], true);
    assert_eq!(d["shapes"][0]["fill"], "paper");
    assert_eq!(d["shapes"][1]["points"], json!([[0., 0.], [0., 3.6]]));
    assert_eq!(d["shapes"][2]["points"], json!([[-1.4, 3.6], [1.4, 3.6]]));
    assert_eq!(d["shapes"][2]["part"], "operator");
    assert_eq!(item(&v, "01SP")["role"], "spindle");
}
#[test]
fn a_shape_over_another_stays_open_to_the_eye() {
    let over = [
        (1, 0, 100),
        (2, 400, 100),
        (1, 100, 0),
        (2, 300, 0),
        (2, 300, 200),
        (2, 100, 200),
        (2, 100, 0),
        (1, 400, 100),
    ];
    let v = read(&(head("", "PL", "", 0) + &body(&over)));
    let d = drawn(&v, "PL", "MISC-COMPONENT").unwrap();
    assert_eq!(d["shapes"][1]["closed"], true);
    assert_eq!(d["shapes"][1]["fill"], "none");
}
#[test]
fn the_flags_turn_the_symbol() {
    let arrow = [
        (1, 0, 0),
        (2, 400, 0),
        (1, 250, 90),
        (2, 400, 0),
        (2, 250, -90),
        (1, 400, 0),
    ];
    for (flag, axis) in [(0, "ports"), (1, "flow"), (2, "bore")] {
        let v = read(&(head("", "CK", "", flag) + &body(&arrow)));
        assert_eq!(
            drawn(&v, "CK**", "VALVE").unwrap()["direction"]["axis"],
            axis
        );
        assert_eq!(
            drawn(&v, "CK**", "REDUCER-CONCENTRIC").unwrap()["direction"]["axis"],
            "bore"
        );
    }
    // The flat side is where the small end lies, above or below.
    for up in [1, -1] {
        let cone = [
            (1, 0, 0),
            (1, 0, -200 * up),
            (2, 0, 200 * up),
            (2, 500, 200 * up),
            (2, 500, 0),
            (2, 0, -200 * up),
            (1, 500, 100 * up),
        ];
        let v = read(&(head("", "REBW", "", 2) + &body(&cone)));
        let d = drawn(&v, "REBW", "REDUCER-ECCENTRIC").unwrap();
        assert_eq!(d["direction"], json!({"axis": "bore", "side": "flat"}));
        assert_eq!(d["anchors"]["leave"], json!([2.5, 0.]));
        assert_eq!(
            d["shapes"][0]["points"],
            json!([[-2.5, -2.], [-2.5, 2.], [2.5, 2.], [2.5, 0.]])
        );
    }
}
#[test]
fn a_leg_is_repeated_on_every_end_and_a_cap_is_turned_round() {
    let leg = [
        (1, 0, 150),
        (2, 0, 0),
        (2, 400, 150),
        (2, 0, 300),
        (2, 0, 150),
        (1, 400, 150),
    ];
    let v = read(&(head("", "AV", "", 3) + &body(&leg)));
    let d = drawn(&v, "AV**", "VALVE-ANGLE").unwrap();
    assert_eq!(
        d["anchors"],
        json!({"arrive": [-4., 0.], "leave": [0., 4.]})
    );
    assert_eq!(
        d["shapes"][1]["points"],
        json!([[0., 4.], [-1.5, 4.], [0., 0.], [1.5, 4.]])
    );
    let d = drawn(&v, "AV**", "VALVE-3WAY").unwrap();
    assert_eq!(d["shapes"].as_array().unwrap().len(), 3);
    // Drawn from the closed end to the weld; the engine lets a cap begin at the weld.
    let cap = [
        (1, 0, 100),
        (2, 50, 0),
        (2, 200, 0),
        (2, 200, 200),
        (2, 50, 200),
        (2, 0, 100),
        (1, 200, 100),
    ];
    let v = read(&(head("", "KABW", "", 3) + &body(&cap)));
    let d = drawn(&v, "KABW", "CAP").unwrap();
    assert_eq!(d["anchors"], json!({"arrive": [0., 0.]}));
    assert_eq!(d["shapes"][0]["points"][0], json!([2., 0.]));
}
#[test]
fn every_fault_names_its_place() {
    let good = body(&[(1, 0, 0), (2, 400, 0), (1, 400, 0)]);
    let text = [
        good.clone(), // 1: nothing before it
        head("", "VT", "", 0),
        good.replace("     400", "     4O0"), // 3
        head("", "VG", "", 0),
        good.replacen("       2     400", "       2        ", 1), // 5: no x
        head("", "VB", "", 0),
        body(&[(1, 0, 0), (7, 400, 0), (1, 400, 0)]), // 7
        head("", "VY", "", 0),
        good.replacen("     400", "   1 400", 1), // 9: two words in one field
        head("", "VP", "", 0),
        body(&[(2, 0, 0), (2, 400, 0), (2, 400, 0)]), // 11
        head("", "VN", "", 0),
        good.replacen("     400", "    \u{e9}400", 1), // 13
        "what is this\n".into(),
    ]
    .concat();
    let v = with(text.as_bytes(), Some(Format::Ascii), Some(100.));
    let at = |c: &str, l, col, s| (c.to_owned(), l, col, s);
    assert_eq!(
        places(&v["problems"]),
        [at("orphan", 1, 1, 0), at("record", 14, 1, 0)]
    );
    let of = |key: &str| {
        assert_eq!(item(&v, key)["drawings"], json!([]), "{key}");
        places(&item(&v, key)["problems"])
    };
    assert_eq!(of("VT**"), [at("number", 3, 44, 2), at("number", 3, 68, 3)]);
    assert_eq!(of("VG**"), [at("slot", 5, 38, 2)]);
    assert_eq!(of("VB**"), [at("action", 7, 38, 2)]);
    assert_eq!(of("VY**"), [at("column", 9, 44, 2)]);
    assert_eq!(
        of("VP**"),
        [
            at("start", 11, 14, 1),
            at("end", 11, 62, 3),
            at("pen", 11, 14, 1),
            at("pen", 11, 38, 2),
            at("pen", 11, 62, 3)
        ]
    );
    // A line that is no plain ASCII: its columns are not those one sees.
    assert_eq!(item(&v, "VN**")["problems"][0]["code"], "encoding");
    assert_eq!(item(&v, "VN**")["problems"][0]["line"], 13);
}
#[test]
fn a_symbol_that_is_too_large_says_where() {
    let far = [(1, 0, 0), (2, 400, 0), (2, 400, 9000), (1, 400, 0)];
    let v = read(&(head("", "VT", "", 0) + &body(&far)));
    assert_eq!(
        places(&item(&v, "VT**")["problems"]),
        [("size".into(), 2, 62, 3)]
    );
}
#[test]
fn a_symbol_without_end_is_refused_at_once() {
    let steps: Vec<_> = (0..60_000)
        .map(|i| (1 + (i % 4 > 0 && i < 59_999) as i64, i % 300, i % 7 * 40))
        .collect();
    let v = read(&(head("", "VT", "", 0) + &body(&steps)));
    assert_eq!(codes(&item(&v, "VT**")["problems"]), ["count"]);
}
#[test]
fn an_idf_gives_its_symbols_and_nothing_else() {
    let line = |s: &str| format!("{s}\n");
    // The three keys stand between commas.
    let named = |keys: &str| format!(" 501 {keys:<16}{}", &head("", "", "", 0)[21..]);
    let mut text = [
        line("  -6  Lageplan M\u{fc}ller"),
        line("  35     1200     400"),
        named("ZZ01,VTFL,01SP"),
        body(GATE),
        named("NONE,01SP,NONE"),
        body(STEM),
        line("  -7  5010"),
        named("NONE,VGFL,NONE"),
        body(&[(1, 0, 0), (9, 400, 0), (1, 400, 0)]),
    ]
    .concat()
    .into_bytes();
    // A letter of an old code page in a note is none of our business.
    let at = text.iter().position(|c| *c == 0xc3).unwrap();
    text.splice(at..at + 2, [0xfc]);
    let v = with(&text, None, Some(100.));
    assert_eq!(
        (&v["format"], &v["skipped"], &v["problems"]),
        (&json!("idf"), &json!(3), &json!([]))
    );
    let own = item(&v, "ZZ01");
    assert_eq!(
        (&own["base"], &own["kinds"]),
        (&json!("VTFL"), &json!(["VALVE"]))
    );
    assert!(drawn(&v, "ZZ01", "VALVE").unwrap()["anchors"]["spindle"].is_array());
    let bad = item(&v, "VGFL");
    assert_eq!(
        (places(&bad["problems"]), &bad["drawings"]),
        (vec![("action".into(), 11, 38, 2)], &json!([]))
    );
}
#[test]
fn a_symbol_that_cannot_be_the_part_of_its_key_says_so() {
    // A valve whose ends lie on top of each other.
    let text = head("", "VTFL", "", 0) + &body(&[(1, 0, 0), (2, 400, 200), (2, 400, 0), (1, 0, 0)]);
    let v = read(&text);
    let i = item(&v, "VTFL");
    assert_eq!(
        (codes(&i["problems"]), &i["drawings"]),
        (vec!["ends".to_owned()], &json!([]))
    );
}
#[test]
fn what_cannot_be_told_from_the_key_is_left_open() {
    let bar = body(&[(1, 0, 0), (2, 400, 0), (1, 400, 0)]);
    let text = head("", "VT", "09SP", 0)
        + &body(GATE)
        + &head("", "QQFL", "", 0)
        + &bar
        + &head("", "QQFL", "", 0)
        + &bar
        + &head("", "ELBW", "", 0)
        + &bar
        + &head("", "VGFL", "", 0)
        + &format!("!{}", head("", "VBFL", "", 0))
        + &bar;
    let v = read(&text);
    assert_eq!(codes(&item(&v, "VT**")["problems"]), ["spindle"]);
    let open = item(&v, "QQFL");
    assert_eq!(
        (&open["kinds"], codes(&open["problems"])),
        (&json!([]), vec!["duplicate".to_owned()])
    );
    assert!(!open["drawings"].as_array().unwrap().is_empty());
    assert_eq!(codes(&item(&v, "ELBW")["problems"]), ["fixed"]);
    // What follows a symbol that was switched off belongs to it, not to the one before.
    assert_eq!(codes(&item(&v, "VGFL")["problems"]), ["empty"]);
}
#[test]
fn the_unit_is_told_by_the_file_or_by_its_size() {
    let small = [(1, 1000, 1000), (2, 1020, 1000), (1, 1020, 1000)];
    let v = with(
        (head("", "VT", "", 0) + &body(&small)).as_bytes(),
        None,
        None,
    );
    assert_eq!(v["unit"], 2.5);
    let v = with(
        (head("", "VT", "", 0) + &body(&small)).as_bytes(),
        None,
        Some(4.),
    );
    assert_eq!((&v["unit"], &v["usualUnit"]), (&json!(4.), &json!(2.5)));
    assert_eq!(
        drawn(&v, "VT**", "VALVE").unwrap()["anchors"]["leave"],
        json!([2.5, 0.])
    );
    let noted = format!(
        "! units per mm: 10\n{}{}",
        head("", "VT", "", 0),
        body(&small)
    );
    assert_eq!(with(noted.as_bytes(), None, None)["unit"], 10.);
}
/// One symbol of each arrangement and direction.
fn all() -> Vec<(&'static str, &'static str, Value)> {
    let leg = json!([[-4., 1.5], [-4., -1.5], [0., 0.]]);
    vec![
        (
            "VALVE",
            "VT**",
            json!({"topology": "inline", "anchors": {"arrive": [-3., 0.], "leave": [3., 0.], "spindle": [0.5, 3.]}, "direction": {"axis": "ports", "side": "spindle"},
            "shapes": [line(json!([[-3., 2.], [3., -2.], [3., 2.], [-3., -2.]]), true),
                {"type": "polyline", "points": [[0.5, 0.], [0.5, 3.], [1.25, 3.5]], "closed": false, "fill": "none", "width": 0.35, "part": "operator"}]}),
        ),
        (
            "VALVE",
            "ZQ01",
            json!({"topology": "inline", "anchors": {"arrive": [-2.51, 0.], "leave": [2.5, 0.]}, "direction": {"axis": "flow", "side": "none"},
            "shapes": [line(json!([[-2.51, 1.], [2.5, 0.], [-2.51, -1.]]), false)]}),
        ),
        (
            "REDUCER-ECCENTRIC",
            "REBW",
            json!({"topology": "inline", "anchors": {"arrive": [-2.5, 0.], "leave": [2.5, 0.]}, "direction": {"axis": "bore", "side": "flat"},
            "shapes": [line(json!([[-2.5, -2.], [-2.5, 2.], [2.5, 2.], [2.5, 0.4]]), true)]}),
        ),
        (
            "VALVE-ANGLE",
            "AV**",
            json!({"topology": "angle", "anchors": {"arrive": [-4., 0.], "leave": [0., 4.]}, "direction": {"axis": "ports", "side": "none"},
            "shapes": [line(leg.clone(), true), line(json!([[1.5, 4.], [-1.5, 4.], [0., 0.]]), true)]}),
        ),
        (
            "INSTRUMENT-3WAY",
            "C3**",
            json!({"topology": "tee", "anchors": {"arrive": [-4., 0.], "leave": [4., 0.], "tee": [0., 4.]}, "direction": {"axis": "ports", "side": "none"},
            "shapes": [line(leg, true), line(json!([[4., -1.5], [4., 1.5], [0., 0.]]), true), line(json!([[1.5, 4.], [-1.5, 4.], [0., 0.]]), true)]}),
        ),
        (
            "TEE",
            "TEBW",
            json!({"topology": "tee", "anchors": {"arrive": [-3., 0.], "leave": [2.5, 0.], "tee": [0., 2.]}, "direction": {"axis": "ports", "side": "none"},
            "shapes": [line(json!([[-3., 1.], [2.5, 1.], [2.5, -1.], [-3., -1.]]), true), line(json!([[-1., 1.], [-1., 2.], [1., 2.], [1., 1.]]), false)]}),
        ),
        (
            "CAP",
            "KABW",
            json!({"topology": "end", "anchors": {"arrive": [0., 0.]}, "direction": {"axis": "ports", "side": "none"},
            "shapes": [line(json!([[0., 1.5], [1.25, 1.], [1.25, -1.], [0., -1.5]]), true)]}),
        ),
        (
            "FLANGE-BLIND",
            "FLBL",
            json!({"topology": "end", "anchors": {"arrive": [0., 0.]}, "direction": {"axis": "ports", "side": "none"},
            "shapes": [line(json!([[0., 2.], [0.8, 2.], [0.8, -2.], [0., -2.]]), true)]}),
        ),
    ]
}
#[test]
fn what_goes_out_comes_back_the_same() {
    let rules = all();
    let out = export(&set(&rules), false).unwrap();
    for i in out["items"].as_array().unwrap() {
        assert_eq!(
            (&i["written"], &i["problems"]),
            (&json!(true), &json!([])),
            "{i}"
        );
    }
    let text = out["text"].as_str().unwrap();
    assert!(text.is_ascii());
    let back = with(text.as_bytes(), None, None);
    assert_eq!(
        (&back["unit"], &back["problems"]),
        (&json!(100.), &json!([]))
    );
    for (kind, key, was) in &rules {
        assert_eq!(codes(&item(&back, key)["problems"]), [""; 0], "{key}");
        // The kind is not in the file, but the key tells it, or the one it is based on.
        assert_eq!(item(&back, key)["kinds"], json!([kind]), "{key}");
        let now = drawn(&back, key, kind).unwrap_or_else(|| panic!("{key}"));
        for part in ["topology", "anchors", "direction", "shapes"] {
            assert_eq!(now[part], was[part], "{key} {part}")
        }
    }
}
#[test]
fn a_loss_is_told_and_keeps_the_symbol_out() {
    let bar = line(json!([[-2., 0.], [2., 0.]]), false);
    let ends = json!({"arrive": [-2., 0.], "leave": [2., 0.]});
    let text = json!({"topology": "inline", "anchors": ends, "shapes": [bar, {"type": "text", "at": [0., 1.], "height": 1.5, "text": "G"}]});
    let wheel = json!({"topology": "inline", "anchors": ends, "shapes": [bar, {"type": "circle", "centre": [0., 2.], "radius": 1.}]});
    let set = set(&[("VALVE", "VTFL", text), ("VALVE", "VGFL", wheel)]);
    let of = |lossy| {
        let out = export(&set, lossy).unwrap();
        let items = out["items"].as_array().unwrap().clone();
        let told: Vec<(Value, Value)> = items
            .iter()
            .flat_map(|i| i["problems"].as_array().unwrap().clone())
            .map(|p| (p["code"].clone(), p["severity"].clone()))
            .collect();
        assert_eq!(
            told,
            [
                (json!("text"), json!("loss")),
                // A closed line without paper under it gets some when it is read.
                (json!("paper"), json!("note")),
                (json!("curve"), json!("note"))
            ]
        );
        let written: Vec<bool> = items
            .iter()
            .map(|i| i["written"].as_bool().unwrap())
            .collect();
        (written, out["text"].as_str().unwrap().contains("VTFL"))
    };
    assert_eq!(of(false), (vec![false, true], false));
    assert_eq!(of(true), (vec![true, true], true));
}
#[test]
fn what_the_file_cannot_hold_stays_out_whatever_is_asked() {
    let bar = json!({"topology": "inline", "anchors": {"arrive": [-2., 0.], "leave": [2., 0.]}, "shapes": [line(json!([[-2., 0.], [2., 0.]]), false)]});
    let angle = json!({"topology": "angle", "anchors": {"arrive": [-2., 0.], "leave": [0., 2.]}, "shapes": [line(json!([[-2., 1.], [0., 0.]]), false)]});
    let out = export(
        &set(&[
            ("VALVE", "VTFLX", bar.clone()),
            ("VALVE", "ZV", bar.clone()),
            ("VALVE", "CVFL", bar.clone()),
            ("INSTRUMENT", "CVFL", bar),
            ("VALVE-ANGLE", "AVFL", angle),
        ]),
        true,
    )
    .unwrap();
    let told: Vec<(Value, Vec<String>)> = out["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| {
            let codes = i["problems"].as_array().unwrap().iter();
            (
                i["written"].clone(),
                codes.map(|p| p["code"].as_str().unwrap().into()).collect(),
            )
        })
        .collect();
    let no = |c: &str| (json!(false), vec![c.to_owned()]);
    assert_eq!(
        told,
        [
            no("key"),
            no("key"),
            no("duplicate"),
            no("duplicate"),
            no("legs")
        ]
    );
    assert_eq!(out["text"].as_str().unwrap().lines().count(), 2);
}
#[test]
fn a_built_in_symbol_goes_out_as_it_is_drawn() {
    let set = json!({"schemaVersion": 1, "setId": "io", "revision": 1, "baseVersion": "isoflow-1", "definitions": [],
        "rules": [{"id": "r", "scope": "project", "kind": "VALVE", "match": "exact", "key": "ZG01", "symbolId": "builtin:valve.gate", "symbolVersion": 1}]});
    let out = export(&set.to_string(), false).unwrap();
    assert_eq!(out["items"][0]["written"], true);
    let back = read(out["text"].as_str().unwrap());
    let d = drawn(&back, "ZG01", "VALVE").unwrap();
    assert_eq!(d["anchors"]["spindle"][0], 0.);
    assert_eq!(d["shapes"].as_array().unwrap().len(), 3);
}
#[test]
fn a_set_with_faults_is_not_written() {
    assert_eq!(export("{}", true).unwrap_err()[0].path, "/schemaVersion");
}
#[test]
fn nothing_in_a_file_stops_the_reader() {
    // Cut, doubled and mangled: an answer every time.
    let text = head("", "VT", "01SP", 3) + &body(GATE) + &head("", "01SP", "", 0) + &body(STEM);
    for n in 0..text.len() {
        read(&text[..n]);
        let mut bytes = text.clone().into_bytes();
        bytes[n] = b"9- \n\xff"[n % 5];
        with(&bytes, None, None);
    }
    assert_eq!(with(b"", None, None)["items"], json!([]));
    assert_eq!(with(&[0; 300], None, None)["items"], json!([]));
}
#[test]
fn the_program_reads_and_writes() {
    let dir = std::env::temp_dir().join(format!("iso-symbol-io-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let run = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_iso"))
            .args(args)
            .output()
            .unwrap();
        let answer = String::from_utf8(out.stdout).unwrap();
        (out.status.success(), answer)
    };
    let (json_file, asc) = (dir.join("set.json"), dir.join("out.asc"));
    fs::write(&json_file, set(&all())).unwrap();
    let (ok, answer) = run(&["--export-symbols", json_file.to_str().unwrap()]);
    let out: Value = serde_json::from_str(&answer).unwrap();
    assert!(ok && out["engine"].as_str().unwrap().starts_with("isoflow-core "));
    fs::write(&asc, out["text"].as_str().unwrap()).unwrap();
    let file = asc.to_str().unwrap();
    let (ok, answer) = run(&[
        "--import-symbols",
        file,
        "--format",
        "ascii",
        "--unit",
        "50",
    ]);
    let back: Value = serde_json::from_str(&answer).unwrap();
    assert!(ok);
    assert_eq!(back["unit"], 50.);
    for wrong in [
        &["--import-symbols", file, "--unit", "0"][..],
        &["--import-symbols", file, "--format", "pcf"],
        &["--import-symbols", file, "--lossy"],
        &["--export-symbols", file],
        &["--export-symbols", file, "--check-symbols", file],
        &["--list-symbols", "--unit", "3"],
    ] {
        assert!(!run(wrong).0, "{wrong:?}")
    }
    fs::remove_dir_all(&dir).unwrap()
}
