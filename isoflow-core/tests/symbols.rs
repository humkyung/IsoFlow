//! Symbol sets: reading them, choosing by them, and drawing what was chosen. The cases in `schema/` are shared with
//! callers that check a set before the engine does. Values are made up.
use isoflow_core::{
    digest, parse,
    render::{palette, preview, render, render_pages_with_catalog, Drawing},
    symbol::{clashes, topology, Topology, BUILTINS, ENDS, KNOWN},
    symbol_catalog::{Catalog, BUILTIN_PREFIX},
    Component,
};
use serde_json::{json, Value};

const EXAMPLE: &str = include_str!("../schema/example.json");
const CASES: &str = include_str!("../schema/iso-symbol-set-cases.json");
const HEAD: &str = "UNITS-BORE INCH\nUNITS-CO-ORDS MM\nPIPELINE-REFERENCE L1\n";

fn example() -> Catalog {
    Catalog::parse(EXAMPLE).expect("example set")
}
fn set(rules: Value) -> Catalog {
    let mut v: Value = serde_json::from_str(EXAMPLE).unwrap();
    v["rules"] = rules;
    Catalog::parse(&v.to_string()).unwrap()
}
fn rule(id: &str, scope: &str, kind: &str, how: &str, key: &str, symbol: &str) -> Value {
    let version = if symbol == "check-flap" { 2 } else { 1 };
    json!({"id": id, "scope": scope, "kind": kind, "match": how, "key": key, "symbolId": symbol, "symbolVersion": version})
}
fn line(parts: &str) -> Vec<Component> {
    parse(&format!("{HEAD}{parts}"))
        .unwrap()
        .remove(0)
        .components
}
fn sheet(parts: &str, set: &Catalog) -> Drawing {
    let p = parse(&format!("{HEAD}{parts}")).unwrap();
    render_pages_with_catalog(&p[0], set).unwrap().remove(0)
}
/// Pipe, valve, pipe along x. The valve is the second record.
fn with(kind: &str, key: &str, more: &str) -> String {
    format!("PIPE\n  END-POINT 0 0 0 4\n  END-POINT 1000 0 0 4\n{kind}\n  END-POINT 1000 0 0 4\n  END-POINT 1300 0 0 4\n  SKEY {key}\n{more}PIPE\n  END-POINT 1300 0 0 4\n  END-POINT 2500 0 0 4\n")
}
/// What was drawn for the record that starts at this line of the PCF.
fn record(d: &Drawing, line: usize) -> &str {
    let from = d.svg.find(&format!("<g id='record-{line}'")).unwrap();
    let rest = &d.svg[from..];
    &rest[..rest.find("</g>\n").unwrap()]
}
/// Dimension texts, cut list and material rows: all text that is not part of a symbol.
fn texts(d: &Drawing) -> Vec<&str> {
    let mut v: Vec<_> = d
        .svg
        .split("<text ")
        .skip(1)
        .map(|t| t.split(['>', '<']).nth(1).unwrap())
        .collect();
    v.sort_unstable();
    v
}
fn apply(v: &mut Value, patch: &Value) {
    for op in patch.as_array().unwrap() {
        let path = op["path"].as_str().unwrap();
        let (to, name) = path.rsplit_once('/').unwrap();
        let to = v.pointer_mut(to).unwrap();
        match (op["op"].as_str().unwrap(), to) {
            ("add" | "replace", Value::Object(o)) => {
                o.insert(name.into(), op["value"].clone());
            }
            ("remove", Value::Object(o)) => {
                o.remove(name).unwrap();
            }
            ("add", Value::Array(a)) if name == "-" => a.push(op["value"].clone()),
            ("replace", Value::Array(a)) => a[name.parse::<usize>().unwrap()] = op["value"].clone(),
            other => panic!("{other:?}"),
        }
    }
}
#[test]
fn shared_cases() {
    let cases: Value = serde_json::from_str(CASES).unwrap();
    for case in cases["valid"].as_array().unwrap() {
        let mut v = cases["base"].clone();
        apply(&mut v, &case["patch"]);
        let r = Catalog::parse(&v.to_string());
        assert!(r.is_ok(), "{}: {:?}", case["name"], r.err());
    }
    for case in cases["invalid"].as_array().unwrap() {
        let mut v = cases["base"].clone();
        apply(&mut v, &case["patch"]);
        let got: Vec<_> = Catalog::parse(&v.to_string())
            .err()
            .unwrap_or_default()
            .into_iter()
            .map(|f| json!({"path": f.path, "code": f.code}))
            .collect();
        assert_eq!(json!(got), case["faults"], "{}", case["name"]);
    }
}
#[test]
fn what_is_no_json_is_a_fault() {
    for text in ["", "{", "[1,2", "{\"schemaVersion\":1e999}"] {
        assert_eq!(Catalog::parse(text).unwrap_err()[0].code, "json", "{text}");
    }
    assert_eq!(Catalog::parse("[]").unwrap_err()[0].code, "type");
    assert!(Catalog::parse(&format!("\u{feff}{EXAMPLE}")).is_ok());
}
/// The first condition of MarkupFlow #1693: a set that changes VTFL alone leaves VGFL as it is.
#[test]
fn one_key_changes_and_its_neighbour_does_not() {
    let set = set(json!([rule(
        "r1",
        "project",
        "VALVE",
        "exact",
        "VTFL",
        "gate-wheel"
    )]));
    let (gate, globe) = (with("VALVE", "VTFL", ""), with("VALVE", "VGFL", ""));
    let plain = Catalog::default();
    assert_eq!(sheet(&globe, &set).svg, sheet(&globe, &plain).svg);
    let (new, old) = (sheet(&gate, &set), sheet(&gate, &plain));
    assert!(record(&new, 7).contains("data-symbol='gate-wheel' data-version='1' data-rule='r1'"));
    assert!(record(&old, 7).contains("data-valve='VTFL'"));
    // The same key on another kind is another part.
    let other = with("INSTRUMENT", "VTFL", "");
    assert_eq!(sheet(&other, &set).svg, sheet(&other, &plain).svg);
}
#[test]
fn a_symbol_changes_no_dimension_cut_or_material() {
    let plain = Catalog::default();
    for (kind, key, more) in [
        ("VALVE", "VTFL", "  SPINDLE-DIRECTION UP\n"),
        ("VALVE", "CKFL", "  FLOW 2\n"),
    ] {
        let parts = with(kind, key, more);
        let (a, b) = (sheet(&parts, &plain), sheet(&parts, &example()));
        assert_ne!(a.svg, b.svg);
        // The letter in the wheel is the only text that comes with the symbol.
        let own = |d: &Drawing| -> Vec<String> {
            texts(d)
                .iter()
                .filter(|t| **t != "G")
                .map(|t| t.to_string())
                .collect()
        };
        assert_eq!(own(&a), own(&b), "{key}");
        assert_eq!(a.warnings, b.warnings);
    }
}
/// Diagnostics, previews and sheets have to come to the same answer.
#[test]
fn one_answer_everywhere() {
    let set = example();
    for (kind, key) in [
        ("VALVE", "VTFL"),
        ("VALVE", "CK**"),
        ("VALVE", "ZBSW"),
        ("VALVE", "VGFL"),
        ("VALVE", "QQFL"),
        ("REDUCER-ECCENTRIC", "REBW"),
        ("TRAP", "TROF"),
        ("MISC-COMPONENT", "EXBW"),
    ] {
        let parts = with(kind, key, "  FLOW 1\n");
        let said = set.resolve(&line(&parts)[1]).unwrap();
        let drawn = sheet(&parts, &set);
        let on_sheet = &drawn.symbols[1];
        let shown = preview(kind, key, &set).unwrap();
        for other in [on_sheet, &shown.symbols[0]] {
            assert_eq!(
                (&said.symbol, said.version, &said.rule, said.reason),
                (&other.symbol, other.version, &other.rule, other.reason),
                "{kind} {key}"
            );
        }
        for w in &said.warnings {
            assert!(drawn.warnings.contains(w), "{kind} {key}: {w}");
        }
    }
}
#[test]
fn order_of_the_rules() {
    let all = [
        ("project", "exact", "VTFL", "project-exact"),
        ("standard", "exact", "VTFL", "standard-exact"),
        ("project", "family", "VT**", "project-family"),
        ("standard", "family", "VT**", "standard-family"),
    ];
    let c = &line(&with("VALVE", "VTFL", ""))[1];
    for from in 0..=all.len() {
        let rules: Vec<Value> = all[from..]
            .iter()
            .rev()
            .map(|(scope, how, key, id)| rule(id, scope, "VALVE", how, key, "gate-wheel"))
            .collect();
        let got = set(json!(rules)).resolve(c).unwrap();
        let want = all.get(from).map_or("builtin-family", |r| r.3);
        assert_eq!(got.reason, want);
        assert_eq!(got.rule.as_deref().unwrap_or("builtin-family"), want);
    }
}
#[test]
fn a_shared_key_is_not_taken_by_a_family() {
    let set = set(json!([
        rule(
            "ex",
            "project",
            "MISC-COMPONENT",
            "family",
            "EX**",
            "builtin:hose"
        ),
        rule("any", "project", "VALVE", "family", "EX**", "gate-wheel"),
    ]));
    let of = |kind: &str, key: &str| set.resolve(&line(&with(kind, key, ""))[1]).unwrap().symbol;
    // EXBW has a meaning of its own, other keys of the family have not.
    assert_eq!(of("MISC-COMPONENT", "EXBW"), "builtin:bellows");
    assert_eq!(of("MISC-COMPONENT", "EXSC"), "builtin:hose");
    assert!(clashes("VALVE", "EXBW"));
    assert_eq!(of("VALVE", "EXBW"), "builtin:unresolved");
}
#[test]
fn a_straight_symbol_does_not_stand_for_an_angle_valve() {
    let parts = "PIPE\n  END-POINT 0 0 0 4\n  END-POINT 1000 0 0 4\nVALVE\n  END-POINT 1000 0 0 4\n  END-POINT 1200 0 -200 4\n  CENTRE-POINT 1200 0 0\n  SKEY VTFL\n";
    let c = &line(parts)[1];
    assert_eq!(topology(c), Some(Topology::Angle));
    let d = sheet(parts, &example());
    assert_eq!(d.symbols[1].symbol, "builtin:valve.angle");
    let w: Vec<_> = d.warnings.iter().filter(|w| w.code == "rule").collect();
    assert_eq!((w.len(), w[0].line), (1, 7));
    assert!(w[0].contains("gate-flanged"));
}
#[test]
fn every_symbol_a_rule_may_name_is_drawn_where_it_fits() {
    for b in BUILTINS.iter().filter(|b| !b.fits.is_empty()) {
        for t in b.fits {
            // A kind nobody knows gets its symbol from the rule alone.
            let kind = match t {
                Topology::End => "CAP",
                _ => "FILTER-X",
            };
            let name = format!("{BUILTIN_PREFIX}{}", b.id);
            let set = set(json!([rule("r", "project", kind, "exact", "ZZ1", &name)]));
            let ends = match t {
                Topology::Inline => "  END-POINT 1000 0 0 4\n  END-POINT 1200 0 0 4\n",
                Topology::Angle => "  END-POINT 1000 0 0 4\n  END-POINT 1200 200 0 4\n  CENTRE-POINT 1200 0 0\n",
                Topology::Tee => "  END-POINT 1000 0 0 4\n  END-POINT 1400 0 0 4\n  CENTRE-POINT 1200 0 0\n  BRANCH1-POINT 1200 200 0 4\n",
                Topology::End => "  END-POINT 1000 0 0 4\n",
            };
            let d = sheet(
                &format!("PIPE\n  END-POINT 0 0 0 4\n  END-POINT 1000 0 0 4\n{kind}\n{ends}  SKEY ZZ1\n  FLOW 1\n  TEXT OPEN\n"),
                &set,
            );
            assert_eq!(d.symbols[1].symbol, name);
            assert_eq!(d.symbols[1].reason, "project-exact", "{name} {t:?}");
            assert!(!d.svg.contains(">?</text>"), "{name} {t:?}");
            assert!(
                d.warnings
                    .iter()
                    .all(|w| w.code != "symbol" && w.code != "rule"),
                "{name}: {:?}",
                d.warnings
            );
        }
    }
}
/// Points of the first polyline of a symbol of the set.
fn first(svg: &str) -> Vec<(f64, f64)> {
    let g = &svg[svg.find("data-symbol=").unwrap()..];
    let wide = g
        .split("<polyline points='")
        .skip(1)
        .find(|t| t.split('>').next().unwrap().contains("fill='white'"))
        .unwrap();
    wide.split('\'')
        .next()
        .unwrap()
        .split(' ')
        .map(|p| {
            let (x, y) = p.split_once(',').unwrap();
            (x.parse().unwrap(), y.parse().unwrap())
        })
        .collect()
}
#[test]
fn flow_turns_a_symbol_and_is_asked_for() {
    let set = example();
    let at = |more: &str| {
        let d = sheet(&with("VALVE", "CKFL", more), &set);
        (
            first(record(&d, 7)),
            d.warnings.iter().filter(|w| w.code == "flow").count(),
        )
    };
    let (with_it, a) = at("  FLOW 1\n");
    let (against, b) = at("  FLOW 2\n");
    let (unknown, c) = at("");
    assert_eq!((a, b, c), (0, 0, 1));
    // The corners change their ends; the upper side stays up.
    assert_eq!(with_it[0], against[1]);
    assert_eq!(with_it[2], against[3]);
    assert_eq!(unknown, with_it);
}
#[test]
fn a_symbol_without_a_side_is_never_mirrored() {
    let mut v: Value = serde_json::from_str(EXAMPLE).unwrap();
    v["definitions"][1]["direction"] = json!({"axis": "flow", "side": "none"});
    let set = Catalog::parse(&v.to_string()).unwrap();
    // Sense in which the corners follow each other on paper.
    let sense = |flow: &str| {
        let d = sheet(&with("VALVE", "CKFL", &format!("  FLOW {flow}\n")), &set);
        let p = first(record(&d, 7));
        ((p[1].0 - p[0].0) * (p[2].1 - p[1].1) - (p[1].1 - p[0].1) * (p[2].0 - p[1].0)).signum()
    };
    assert_eq!(sense("1"), sense("2"));
}
#[test]
fn a_reducer_symbol_starts_at_the_larger_end() {
    let set = example();
    let part = |a: f64, b: f64| {
        format!("PIPE\n  END-POINT 0 0 0 {a}\n  END-POINT 1000 0 0 {a}\nREDUCER-ECCENTRIC\n  END-POINT 1000 0 0 {a}\n  END-POINT 1200 0 0 {b}\n  SKEY REBW\n  FLAT-DIRECTION DOWN\nPIPE\n  END-POINT 1200 0 0 {b}\n  END-POINT 2000 0 0 {b}\n")
    };
    let side = |p: &[(f64, f64)], i: usize, j: usize| (p[i].0 - p[j].0).hypot(p[i].1 - p[j].1);
    for (a, b) in [(6., 4.), (4., 6.)] {
        let d = sheet(&part(a, b), &set);
        let p = first(record(&d, 7));
        // First and last corner lie at the larger end.
        assert!(side(&p, 0, 3) > side(&p, 1, 2));
        assert_eq!(p[0].0 < p[1].0, a > b, "x grows along the pipe on paper");
        // The flat side looks down.
        assert!(p[0].1 > p[3].1);
        assert!(d.svg.contains(">6 x 4</text>") && d.svg.contains(">FLAT DOWN</text>"));
    }
}
#[test]
fn a_large_operator_keeps_labels_away() {
    let mut v: Value = serde_json::from_str(EXAMPLE).unwrap();
    v["definitions"][0]["anchors"]["spindle"] = json!([0, 14]);
    v["definitions"][0]["shapes"] = json!([
        {"type": "polyline", "points": [[-3.2, 2], [-3.2, -2], [3.2, 2], [3.2, -2]], "closed": true, "fill": "paper"},
        {"type": "polyline", "points": [[-7, 6], [7, 6], [7, 14], [-7, 14]], "closed": true, "part": "operator"}
    ]);
    let set = Catalog::parse(&v.to_string()).unwrap();
    let d = sheet(
        &with(
            "VALVE",
            "VTFL",
            "  SPINDLE-DIRECTION UP\n  ITEM-DESCRIPTION GATE VALVE\n",
        ),
        &set,
    );
    assert_eq!(d.conflicts, 0);
    let p: Vec<_> = record(&d, 7).split("<polyline points='").skip(1).collect();
    let corners: Vec<(f64, f64)> = p
        .last()
        .unwrap()
        .split('\'')
        .next()
        .unwrap()
        .split(' ')
        .map(|q| {
            let (x, y) = q.split_once(',').unwrap();
            (x.parse().unwrap(), y.parse().unwrap())
        })
        .collect();
    let (x0, x1) = corners
        .iter()
        .fold((f64::MAX, f64::MIN), |r, c| (r.0.min(c.0), r.1.max(c.0)));
    let (y0, y1) = corners
        .iter()
        .fold((f64::MAX, f64::MIN), |r, c| (r.0.min(c.1), r.1.max(c.1)));
    for t in d.svg.split("<text x='").skip(1) {
        let n: Vec<f64> = t
            .splitn(4, '\'')
            .step_by(2)
            .filter_map(|v| v.parse().ok())
            .collect();
        if let [x, y] = n[..] {
            assert!(
                !(x > x0 && x < x1 && y > y0 && y < y1),
                "text in the operator: {}",
                t.split(['>', '<']).nth(1).unwrap()
            );
        }
    }
}
/// Straight strokes outside the parts that end in an arrow head: the leaders of numbers and notes.
fn leaders(svg: &str) -> Vec<[(f64, f64); 2]> {
    let mut free = String::new();
    let mut rest = svg;
    while let Some(i) = rest.find("<g id='record-") {
        free.push_str(&rest[..i]);
        rest = &rest[i + rest[i..].find("</g>\n").unwrap() + 5..]
    }
    free.push_str(rest);
    let strokes: Vec<(Vec<(f64, f64)>, bool)> = free
        .split("<polyline points='")
        .skip(1)
        .map(|t| {
            let points = t.split('\'').next().unwrap().split(' ');
            let points = points.map(|q| {
                let (x, y) = q.split_once(',').unwrap();
                (x.parse().unwrap(), y.parse().unwrap())
            });
            (points.collect(), t.contains("fill='#"))
        })
        .collect();
    strokes
        .windows(2)
        .filter(|w| w[0].0.len() == 2 && w[1].1 && w[1].0[0] == w[0].0[0])
        .map(|w| [w[0].0[0], w[0].0[1]])
        .collect()
}
/// Numbers of the neighbours lead around an operator, however large it is.
#[test]
fn leaders_go_around_a_large_operator() {
    let mut v: Value = serde_json::from_str(EXAMPLE).unwrap();
    v["definitions"][0]["anchors"]["spindle"] = json!([0, 14]);
    v["definitions"][0]["shapes"] = json!([
        {"type": "polyline", "points": [[-3.2, 2], [-3.2, -2], [3.2, 2], [3.2, -2]], "closed": true, "fill": "paper"},
        {"type": "polyline", "points": [[-7, 6], [7, 6], [7, 14], [-7, 14]], "closed": true, "part": "operator"}
    ]);
    let set = Catalog::parse(&v.to_string()).unwrap();
    let mut seen = 0;
    for axis in 0..3 {
        for (spindle, gap) in [
            ("UP", 0),
            ("UP", 150),
            ("NORTH", 0),
            ("NORTH", 150),
            ("EAST", 150),
        ] {
            let at = |d: i32| {
                let mut p = [0; 3];
                p[axis] = d;
                format!("  END-POINT {} {} {} 4\n", p[0], p[1], p[2])
            };
            let mut text = String::new();
            let mut from = 0;
            for (kind, key, long) in [
                ("PIPE", "", 900),
                ("FLANGE", "FLWN", 90),
                ("VALVE", "VTFL", 300),
                ("FLANGE", "FLWN", 90),
                ("PIPE", "", gap),
                ("FLANGE", "FLWN", 90),
                ("VALVE", "VTFL", 300),
                ("FLANGE", "FLWN", 90),
                ("PIPE", "", 900),
            ] {
                if long == 0 {
                    continue;
                }
                text += &format!("{kind}\n{}{}", at(from), at(from + long));
                if !key.is_empty() {
                    text += &format!("  SKEY {key}\n  ITEM-CODE {kind}{from}\n")
                }
                if kind == "VALVE" {
                    text += &format!("  SPINDLE-DIRECTION {spindle}\n")
                }
                from += long
            }
            let d = sheet(&text, &set);
            let plain = sheet(&text, &Catalog::default());
            assert_eq!(texts(&d), texts(&plain), "{axis} {spindle} {gap}");
            for valve in d.symbols.iter().filter(|r| r.key == "VTFL") {
                let drawn = record(&d, valve.line);
                let last = drawn.split("<polyline points='").last().unwrap();
                let q: Vec<(f64, f64)> = last
                    .split('\'')
                    .next()
                    .unwrap()
                    .split(' ')
                    .map(|q| q.split_once(',').unwrap())
                    .map(|(x, y)| (x.parse().unwrap(), y.parse().unwrap()))
                    .collect();
                for [a, b] in leaders(&d.svg) {
                    seen += 1;
                    for k in 1..100 {
                        let t = k as f64 / 100.;
                        let p = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
                        let turns = (0..4).map(|i| {
                            let (m, n) = (q[i], q[i + 1]);
                            (n.0 - m.0) * (p.1 - m.1) - (n.1 - m.1) * (p.0 - m.0)
                        });
                        let (lo, hi) =
                            turns.fold((f64::MAX, f64::MIN), |r, v| (r.0.min(v), r.1.max(v)));
                        assert!(
                            lo < 1e-3 && hi > -1e-3,
                            "{axis} {spindle} {gap}: {a:?} {b:?} in {q:?}"
                        )
                    }
                }
            }
        }
    }
    assert!(seen > 50, "{seen}");
}
#[test]
fn a_valve_without_a_set_is_the_same_by_both_ways() {
    let parts = with("VALVE", "VTFL", "  SPINDLE-DIRECTION UP\n");
    let p = parse(&format!("{HEAD}{parts}")).unwrap();
    assert_eq!(
        render(&p[0]).unwrap().svg,
        sheet(&parts, &Catalog::default()).svg
    );
}
#[test]
fn the_text_still_has_to_agree_with_the_key() {
    let set = set(json!([rule(
        "r",
        "project",
        "VALVE",
        "exact",
        "VGFL",
        "gate-wheel"
    )]));
    let d = sheet(
        &with("VALVE", "VGFL", "  ITEM-DESCRIPTION GATE VALVE\n"),
        &set,
    );
    assert_eq!(d.symbols[1].symbol, "gate-wheel");
    assert!(d
        .warnings
        .iter()
        .any(|w| w.code == "mismatch" && w.line == 7));
}
#[test]
fn a_kind_with_a_foreign_key_is_reported() {
    let d = sheet(&with("REDUCER-CONCENTRIC", "TROF", ""), &Catalog::default());
    assert_eq!(d.symbols[1].symbol, "builtin:reducer.concentric");
    assert!(d
        .warnings
        .iter()
        .any(|w| w.code == "symbol" && w.contains("TROF")));
}
#[test]
fn previews_show_every_direction() {
    for (kind, key, cells) in [
        ("VALVE", "VTFL", 18),
        ("VALVE", "CKFL", 12),
        ("REDUCER-ECCENTRIC", "REBW", 18),
        ("VALVE-ANGLE", "AVFL", 12),
        ("TEE", "TEBW", 12),
        ("CAP", "KABW", 6),
        ("INSTRUMENT-DIAL", "IDPL", 6),
    ] {
        let d = preview(kind, key, &example()).unwrap();
        assert_eq!(d.symbols.len(), cells, "{kind}");
        assert!(d.warnings.is_empty(), "{kind}: {:?}", d.warnings);
        assert!(!d.svg.contains("NaN") && !d.svg.contains("inf"));
        // What a person reads on the picture is the part, not the name of a rule or a symbol.
        let texts: Vec<&str> = d
            .svg
            .split("</text>")
            .filter_map(|s| s.rsplit_once('>'))
            .map(|s| s.1)
            .collect();
        assert!(
            texts.contains(&format!("{kind} {key}").as_str()),
            "{texts:?}"
        );
        let (symbol, reason) = (d.symbols[0].symbol.as_str(), d.symbols[0].reason);
        assert!(
            !texts
                .iter()
                .any(|s| s.contains(symbol) || s.contains(reason)),
            "{texts:?}"
        );
    }
    assert!(preview("PIPE", "", &Catalog::default()).is_err());
    let d = preview("VALVE", "QQFL", &Catalog::default()).unwrap();
    assert_eq!(d.warnings.len(), 1, "said once, not for every cell");
}
/// Every row turns one thing, and the symbol follows it. What it does not look at leaves it as it is.
#[test]
fn rows_of_a_preview_turn_what_they_say() {
    let shown = |kind: &str, key: &str, set: &Catalog| {
        let svg = preview(kind, key, set).unwrap().svg;
        let cells: Vec<Vec<(f64, f64)>> = svg.split("<g ").skip(1).map(first).collect();
        let said: Vec<String> = svg
            .split("</text>")
            .filter_map(|t| t.rsplit_once('>'))
            .map(|t| t.1.to_owned())
            .filter(|t| t.starts_with("EAST"))
            .collect();
        (cells, said)
    };
    // Corners against the middle of their cell, so that rows can be laid over each other.
    let form = |cells: &[Vec<(f64, f64)>], row: usize| -> Vec<(i64, i64)> {
        let p = &cells[row * 6];
        let m = p.iter().fold((0., 0.), |m, q| {
            (m.0 + q.0 / p.len() as f64, m.1 + q.1 / p.len() as f64)
        });
        p.iter()
            .map(|q| {
                (
                    ((q.0 - m.0) * 50.).round() as i64,
                    ((q.1 - m.1) * 50.).round() as i64,
                )
            })
            .collect()
    };
    let (gate, said) = shown("VALVE", "VTFL", &example());
    assert_eq!(
        said,
        [
            "EAST  FLOW 1 / UP",
            "EAST  FLOW 2 / UP",
            "EAST  FLOW 1 / NORTH"
        ]
    );
    assert_eq!(form(&gate, 0), form(&gate, 1), "a gate valve has no way");
    let (flap, said) = shown("VALVE", "CKFL", &example());
    assert_eq!(said, ["EAST  FLOW 1", "EAST  FLOW 2"]);
    assert_ne!(form(&flap, 0), form(&flap, 1), "a check valve has one");
    let (cone, said) = shown("REDUCER-ECCENTRIC", "REBW", &example());
    assert_eq!(
        said,
        [
            "EAST  4 x 2 / UP",
            "EAST  2 x 4 / UP",
            "EAST  4 x 2 / NORTH"
        ]
    );
    assert_ne!(
        form(&cone, 0),
        form(&cone, 1),
        "the larger end is elsewhere"
    );
    let (tee, said) = shown("TEE", "TEBW", &example());
    assert_eq!(said, ["EAST / UP", "EAST / NORTH"]);
    assert_ne!(form(&tee, 0), form(&tee, 1), "the branch goes elsewhere");
}
/// Nothing to say about the symbol. A blind without its state is told apart from that.
fn quiet(d: &Drawing) -> bool {
    d.warnings.iter().all(|w| w.code == "state")
}
/// Lines of the symbols in the first rows of a preview. A circle counts as the line from its centre to its rim. What lies on
/// the pipe is left out: there a drawing and the pipe share the work in another way.
fn off_the_pipe(svg: &str, rows: usize) -> Vec<[(f64, f64); 2]> {
    let num = |t: &str, name: &str| -> f64 {
        let t = t.split(&format!(" {name}='")).nth(1).unwrap();
        t.split('\'').next().unwrap().parse().unwrap()
    };
    let (mut pipes, mut out) = (vec![], vec![]);
    for t in svg.split('<') {
        if t.starts_with("polyline") {
            let points: Vec<(f64, f64)> = t
                .split('\'')
                .nth(1)
                .unwrap()
                .split(' ')
                .map(|p| {
                    let (x, y) = p.split_once(',').unwrap();
                    (x.parse().unwrap(), y.parse().unwrap())
                })
                .collect();
            let pipe = t.contains("stroke-width='0.55'");
            let to = if pipe { &mut pipes } else { &mut out };
            to.extend(points.windows(2).map(|w| [w[0], w[1]]))
        }
        if t.starts_with("circle") {
            let (x, y, r) = (num(t, "cx"), num(t, "cy"), num(t, "r"));
            out.push([(x, y), (x, y + r)])
        }
    }
    let on = |p: (f64, f64), [a, b]: &[(f64, f64); 2]| {
        let (d, e) = ((b.0 - a.0, b.1 - a.1), (p.0 - a.0, p.1 - a.1));
        e.0.hypot(e.1) < 20. && ((d.0 * e.1 - d.1 * e.0) / d.0.hypot(d.1).max(1e-9)).abs() < 0.03
    };
    out.retain(|[a, b]| {
        a.1 < 12. + 42. * rows as f64 && !pipes.iter().any(|l| on(*a, l) && on(*b, l))
    });
    out
}
/// How far the ends of the one lie from the lines of the other at most.
fn apart(a: &[[(f64, f64); 2]], b: &[[(f64, f64); 2]]) -> f64 {
    let gap = |p: (f64, f64), [a, b]: [(f64, f64); 2]| {
        let (d, e) = ((b.0 - a.0, b.1 - a.1), (p.0 - a.0, p.1 - a.1));
        let k = (d.0 * e.0 + d.1 * e.1) / (d.0 * d.0 + d.1 * d.1).max(1e-9);
        let k = k.clamp(0., 1.);
        (e.0 - d.0 * k).hypot(e.1 - d.1 * k)
    };
    let nearest = |p| b.iter().map(|l| gap(p, *l)).fold(f64::MAX, f64::min);
    a.iter().flatten().map(|p| nearest(*p)).fold(0., f64::max)
}
/// A person who opens a built-in symbol to change it has to see that symbol, and a sheet has to show it as before until
/// something is changed.
#[test]
fn a_drawing_looks_like_the_symbol_it_was_taken_from() {
    let p = palette(&Catalog::default()).unwrap();
    let mut seen = 0;
    for s in &p.symbols {
        let name = s.symbol.strip_prefix(BUILTIN_PREFIX).unwrap();
        // The question mark is no symbol; everything else a rule may name can be opened.
        for t in &s.fits {
            let of = |d: &&Value| d["topology"] == t.name();
            assert_eq!(s.drawings.iter().filter(of).count(), 1, "{name} {t:?}");
        }
        assert_eq!(name == "unresolved", s.drawings.is_empty(), "{name}");
        for d in &s.drawings {
            let kind = d["kinds"][0].as_str().unwrap();
            let known = p
                .known
                .iter()
                .find(|k| k.symbol == s.symbol && k.kind == kind && k.key.is_some());
            let key = known.and_then(|k| k.key).unwrap_or("ZZFL");
            let how = if key.ends_with("**") {
                "family"
            } else {
                "exact"
            };
            let set = |symbol: &str, definitions: &[&Value]| {
                let v = json!({"schemaVersion": 1, "setId": "t", "revision": 1, "baseVersion": "b", "definitions": definitions,
                    "rules": [rule("r", "project", kind, how, key, symbol)]});
                Catalog::parse(&v.to_string()).unwrap_or_else(|e| panic!("{name}: {e:?}"))
            };
            let own = preview(kind, key, &set(d["id"].as_str().unwrap(), &[d])).unwrap();
            assert!(own.warnings.is_empty(), "{name}: {:?}", own.warnings);
            // A tee or a reducer is not for a rule; its kind alone chooses it.
            let before = match s.fits.is_empty() {
                true => preview(kind, key, &Catalog::default()),
                false => preview(kind, key, &set(&s.symbol, &[])),
            }
            .unwrap();
            let slack = match name {
                // Looks at more than a drawing can say.
                _ if s.varies => continue,
                // Stays upright where a drawing leans with the spindle, or is not turned over with it.
                "valve.solenoid" | "valve.butterfly" => continue,
                // Legs that are not square on paper pull the sides of a drawing along with them.
                "valve.angle" | "valve.multiway" | "valve.relief" => 1.2,
                _ => 0.03,
            };
            let rows = before.symbols.len() / 6;
            let (a, b) = (
                off_the_pipe(&before.svg, rows),
                off_the_pipe(&own.svg, rows),
            );
            let far = apart(&a, &b).max(apart(&b, &a));
            assert!(far < slack, "{name} {far}");
            seen += 1;
        }
    }
    assert!(seen > 40, "{seen}");
}
/// A list to choose from has to offer what a rule may say, and nothing else.
#[test]
fn the_list_offers_what_a_rule_accepts() {
    let p = palette(&example()).unwrap();
    for s in &p.symbols {
        assert!(s.icon.starts_with("<svg") && s.icon.ends_with("</svg>"));
        assert!(
            !s.icon.contains("NaN") && !s.icon.contains("inf"),
            "{}",
            s.symbol
        );
        for t in &s.fits {
            let Some((kind, ..)) = KNOWN
                .iter()
                .find(|k| k.1 == *t && (s.kinds.is_empty() || s.kinds.iter().any(|n| n == k.0)))
            else {
                continue;
            };
            let mut r = rule("r", "project", kind, "exact", "QQ99", &s.symbol);
            r["symbolVersion"] = json!(s.version);
            let c = set(json!([r]));
            let d = preview(kind, "QQ99", &c).unwrap();
            assert_eq!(d.symbols[0].symbol, s.symbol, "{kind}");
            assert!(quiet(&d), "{kind} {}: {:?}", s.symbol, d.warnings);
        }
    }
    let offered = |id: &str| p.symbols.iter().any(|s| s.symbol == id);
    for b in BUILTINS {
        if !b.fits.is_empty() {
            assert!(offered(&format!("{BUILTIN_PREFIX}{}", b.id)), "{}", b.id)
        }
    }
    assert!(offered("gate-wheel"), "drawings of the set are there too");
    assert!(
        p.known.iter().all(|k| offered(&k.symbol)),
        "a picture for what is drawn now"
    );
    // Only a drawing makes sense for a tee or a reducer, so the list has to name them for whoever makes one.
    for (kind, key, symbol) in [
        ("TEE", "TE**", "tee"),
        ("REDUCER-CONCENTRIC", "RC**", "reducer.concentric"),
        ("REDUCER-ECCENTRIC", "RE**", "reducer.eccentric"),
    ] {
        let name = format!("{BUILTIN_PREFIX}{symbol}");
        let listed = |k: &&isoflow_core::render::Known| k.kind == kind && k.key == Some(key);
        assert_eq!(p.known.iter().find(listed).unwrap().symbol, name);
        let now = p.symbols.iter().find(|s| s.symbol == name).unwrap();
        assert!(now.fits.is_empty(), "no rule may name {symbol}");
    }
}
/// A list on the screen tells which keys a family would change without asking for each of them.
#[test]
fn the_family_of_a_key_is_the_one_that_decides() {
    for k in palette(&Catalog::default()).unwrap().known {
        let Some(key) = k.key.filter(|k| !k.ends_with("**")) else {
            assert!(k.family.is_none());
            continue;
        };
        let other = if k.fits == Topology::End {
            "cap"
        } else {
            "hose"
        };
        let family = format!("{}**", &key[..2]);
        if clashes(k.kind, &family) || key.len() != 4 {
            assert!(k.family.is_none(), "{} {key}", k.kind);
            continue;
        }
        let target = format!("{BUILTIN_PREFIX}{other}");
        let set = set(json!([rule(
            "f", "project", k.kind, "family", &family, &target
        )]));
        let got = preview(k.kind, key, &set).unwrap().symbols[0].reason;
        assert_eq!(
            got == "project-family",
            k.family.is_some(),
            "{} {key} {got}",
            k.kind
        );
    }
}
/// The table is written by hand, so it is held against the code that decides.
#[test]
fn known_keys_are_known() {
    for (kind, ends, keys) in KNOWN {
        for key in *keys {
            assert!(!clashes(kind, key), "{kind} {key}");
            let mut all = vec![key.to_string()];
            if let Some(head) = key.strip_suffix("**") {
                all.extend(ENDS.iter().map(|e| format!("{head}{e}")))
            }
            let drawn = |k: &str| {
                let d = preview(kind, k, &Catalog::default()).unwrap();
                assert!(quiet(&d), "{kind} {k}: {:?}", d.warnings);
                d.symbols[0].symbol.clone()
            };
            let first = drawn(&all[0]);
            for k in &all {
                assert_eq!(drawn(k), first, "{kind} {k}");
                let c = Component {
                    kind: kind.to_string(),
                    skey: Some(k.clone()),
                    ..Default::default()
                };
                assert!(topology(&c).is_none_or(|t| t == *ends), "{kind} {k}");
            }
        }
    }
}
mod cli {
    use super::*;
    use std::{fs, path::PathBuf, process::Command};
    fn run(args: &[&str]) -> (bool, String, String) {
        let o = Command::new(env!("CARGO_BIN_EXE_iso"))
            .args(args)
            .output()
            .unwrap();
        let text = |b: Vec<u8>| String::from_utf8(b).unwrap();
        (o.status.success(), text(o.stdout), text(o.stderr))
    }
    fn folder(name: &str) -> PathBuf {
        let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
        fs::create_dir_all(&d).unwrap();
        d
    }
    #[test]
    fn a_set_is_used_and_named_in_the_report() {
        let d = folder("cli-set");
        let of = |n: &str| d.join(n).to_str().unwrap().to_owned();
        fs::write(of("l.pcf"), format!("{HEAD}{}", with("VALVE", "VTFL", ""))).unwrap();
        let (svg, rep) = (of("l.svg"), of("l.json"));
        let (ok, _, err) = run(&[&of("l.pcf"), &svg, &rep, "--symbols", "schema/example.json"]);
        assert!(ok, "{err}");
        let r: Value = serde_json::from_str(&fs::read_to_string(&rep).unwrap()).unwrap();
        assert_eq!(
            r["symbols"],
            json!({"setId": "example", "revision": 3, "baseVersion": "isoflow-1", "sha256": digest::sha256(&fs::read("schema/example.json").unwrap())})
        );
        assert_eq!(
            r["resolutions"][1],
            json!({"sheet": 1, "line": 7, "kind": "VALVE", "key": "VTFL", "ruleId": "gate-flanged", "symbolId": "gate-wheel", "symbolVersion": 1, "reason": "project-exact"})
        );
        let (ok, ..) = run(&[&of("l.pcf"), &svg, &rep]);
        let r: Value = serde_json::from_str(&fs::read_to_string(&rep).unwrap()).unwrap();
        assert!(ok && r["symbols"].is_null());
        assert_eq!(r["resolutions"][1]["symbolId"], "builtin:valve.gate");
    }
    #[test]
    fn a_broken_set_draws_nothing() {
        let d = folder("cli-broken");
        let of = |n: &str| d.join(n).to_str().unwrap().to_owned();
        let bad = EXAMPLE.replace("\"key\": \"VTFL\"", "\"key\": \"EXBW\"");
        fs::write(of("s.json"), bad).unwrap();
        fs::write(of("l.pcf"), format!("{HEAD}{}", with("VALVE", "VTFL", ""))).unwrap();
        let _ = fs::remove_file(of("l.svg"));
        let (ok, _, err) = run(&[&of("l.pcf"), &of("l.svg"), "--symbols", &of("s.json")]);
        assert!(!ok && err.contains("/rules/0/key key_conflict"), "{err}");
        assert!(!d.join("l.svg").exists());
        let (ok, out, _) = run(&["--check-symbols", &of("s.json")]);
        let r: Value = serde_json::from_str(&out).unwrap();
        assert!(!ok && r["ok"] == false);
        assert_eq!(r["faults"][0]["code"], "key_conflict");
        // A set that is not there is no reason to fall back to the built-in symbols either.
        assert!(!run(&[&of("l.pcf"), &of("l.svg"), "--symbols", &of("none.json")]).0);
    }
    #[test]
    fn symbols_are_listed() {
        let (ok, out, err) = run(&["--list-symbols", "--symbols", "schema/example.json"]);
        assert!(ok, "{err}");
        let r: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(r["set"]["setId"], "example");
        let of = |id: &str| {
            let all = r["symbols"].as_array().unwrap();
            all.iter().find(|s| s["id"] == id).unwrap().clone()
        };
        let gate = of("builtin:valve.gate");
        assert_eq!(
            (&gate["version"], &gate["fits"], &gate["kinds"]),
            (&json!(1), &json!(["inline"]), &json!([]))
        );
        assert!(gate["icon"].as_str().unwrap().starts_with("<svg"));
        let drawn = &gate["drawings"][0];
        assert_eq!(
            (&drawn["topology"], &drawn["direction"]["side"]),
            (&json!("inline"), &json!("spindle"))
        );
        assert_eq!(gate["varies"], false);
        assert_eq!(of("builtin:gauge")["varies"], true, "shows its own letters");
        assert_eq!(of("check-flap")["drawings"], json!([]), "is one already");
        assert_eq!(of("check-flap")["version"], 2);
        assert_eq!(
            of("builtin:unresolved")["fits"],
            json!([]),
            "not for a rule"
        );
        let known = r["known"].as_array().unwrap();
        assert!(known.contains(&json!({"kind": "VALVE", "key": "VT**", "family": null, "fits": "inline", "symbolId": "builtin:valve.gate"})));
        assert!(known.contains(&json!({"kind": "VALVE", "key": null, "family": null, "fits": "inline", "symbolId": "builtin:valve.unknown"})));
        let (ok, out, _) = run(&["--list-symbols"]);
        let r: Value = serde_json::from_str(&out).unwrap();
        assert!(ok && r["set"].is_null() && r["ends"].as_array().unwrap().contains(&json!("FL")));
        for more in [&["a.pcf"][..], &["--preview"], &["--kind", "VALVE"]] {
            let args: Vec<&str> = ["--list-symbols"].iter().chain(more).copied().collect();
            assert!(!run(&args).0, "{args:?}");
        }
    }
    #[test]
    fn options_are_checked() {
        let (ok, out, _) = run(&["--check-symbols", "schema/example.json"]);
        let r: Value = serde_json::from_str(&out).unwrap();
        assert!(
            ok && r["symbols"]["sha256"]
                .as_str()
                .is_some_and(|t| t.len() == 64)
        );
        for args in [
            &["--symbols"][..],
            &["--what", "x"],
            &["--preview", "a.svg"],
            &["tests/markupflow.pcf", "a.svg", "b.json", "c"],
            &["tests/markupflow.pcf", "--key", "VTFL"],
        ] {
            let (ok, _, err) = run(args);
            assert!(!ok && err.contains("usage"), "{args:?}: {err}");
        }
    }
    #[test]
    fn the_printed_check_and_the_sheet_agree() {
        // A reducer with branch has no symbol: the check used to pass it while the sheet showed a question mark.
        let d = folder("cli-check");
        let file = d.join("l.pcf");
        fs::write(
            &file,
            format!(
                "{HEAD}{}",
                with(
                    "REDUCER-ECCENTRIC-TEED",
                    "EXBW",
                    "  BRANCH1-POINT 1150 100 0 2\n"
                )
            ),
        )
        .unwrap();
        let (_, _, err) = run(&[file.to_str().unwrap()]);
        assert!(
            err.contains("REDUCER-ECCENTRIC-TEED EXBW unsupported"),
            "{err}"
        );
    }
}
