//! One symbol in every direction of the plant, without a pipeline around it. It asks the same catalogue and uses the same
//! drawing code as a sheet, so what looks right here looks the same there.
use super::*;
use crate::Port;

const CELL: V = V(46., 42.);
const HEAD: f64 = 12.;
const WAYS: [(&str, Point); 6] = [
    ("EAST", [1., 0., 0.]),
    ("WEST", [-1., 0., 0.]),
    ("NORTH", [0., 1., 0.]),
    ("SOUTH", [0., -1., 0.]),
    ("UP", [0., 0., 1.]),
    ("DOWN", [0., 0., -1.]),
];
/// Two directions across a pipe: the more usual one for an operator or a branch first.
fn across(way: usize) -> [usize; 2] {
    match way {
        0 | 1 => [4, 2],
        2 | 3 => [4, 0],
        _ => [2, 0],
    }
}
/// Ends of a part without a rule, as far as its name tells them.
fn usual(kind: &str) -> Topology {
    match kind {
        "CAP" | "FLANGE-BLIND" | "INSTRUMENT-DIAL" => Topology::End,
        "TEE" | "CROSS" | "TEE-STUB" => Topology::Tee,
        k if k.ends_with("-3WAY") || k.ends_with("-TEED") => Topology::Tee,
        k if k.ends_with("-ANGLE") => Topology::Angle,
        _ => Topology::Inline,
    }
}
/// A made-up part of 200 mm that runs towards `way`.
fn part(kind: &str, key: &str, t: Topology, way: usize, other: usize, flow: &str) -> Component {
    let end = |role: &str, d: usize, l: f64, bore: f64| Port {
        role: role.into(),
        point: WAYS[d].1.map(|v| v * l),
        bore,
    };
    let (main, small) = if kind.starts_with("REDUCER") {
        (4., 2.)
    } else {
        (4., 4.)
    };
    let end_point = |d, l, bore| end("END-POINT", d, l, bore);
    let ports = match t {
        Topology::Inline => vec![end_point(way, -100., main), end_point(way, 100., small)],
        Topology::Angle => vec![end_point(way, -100., main), end_point(other, 100., small)],
        Topology::Tee => vec![
            end_point(way, -100., main),
            end_point(way, 100., main),
            end("BRANCH1-POINT", other, 100., small),
        ],
        Topology::End => vec![end_point(way, 0., main)],
    };
    let centred = matches!(t, Topology::Angle | Topology::Tee);
    let side = WAYS[other].0;
    Component {
        kind: kind.into(),
        skey: (!key.is_empty()).then(|| key.into()),
        ports,
        centre: centred.then_some([0.; 3]),
        attributes: [
            ("FLOW", flow),
            ("SPINDLE-DIRECTION", side),
            ("FLAT-DIRECTION", side),
        ]
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .into(),
        ..Default::default()
    }
}
/// Six directions side by side; the second row turns the flow for a part in line and the branch for one that has any.
pub fn preview(kind: &str, key: &str, catalog: &Catalog) -> Result<Drawing, String> {
    if symbol::fixed(kind) {
        return Err(format!("{kind} has no symbol of its own"));
    }
    let t = catalog.meant(kind, key).unwrap_or_else(|| usual(kind));
    let rows = if t == Topology::End { 1 } else { 2 };
    let (w, h) = (CELL.0 * 6., HEAD + CELL.1 * rows as f64);
    let mut s = Sheet::default();
    writeln!(
        s.svg,
        "<svg xmlns='http://www.w3.org/2000/svg' width='{w}mm' height='{h}mm' viewBox='0 0 {w} {h}' font-family='Helvetica' stroke-linejoin='round' stroke-linecap='round'>"
    )
    .unwrap();
    s.rect(V(0., 0.), w, h, "white");
    let mut warnings: Vec<Warning> = vec![];
    let mut symbols: Vec<Resolution> = vec![];
    for row in 0..rows {
        for (way, (name, d)) in WAYS.iter().enumerate() {
            let inline = t == Topology::Inline;
            let other = across(way)[if inline { 0 } else { row }];
            let flow = if inline && row == 1 { "2" } else { "1" };
            let c = part(kind, key, t, way, other, flow);
            let mut choice = catalog.resolve(&c).ok_or("no symbol")?;
            let middle = V(
                CELL.0 * (way as f64 + 0.5),
                HEAD + CELL.1 * (row as f64 + 0.42),
            );
            // As long on paper as on a sheet.
            let scale = if inline {
                layout::span(&c, 200.) / 200.
            } else {
                layout::span(&c, 100.) / 100.
            };
            let at = |q: Point| middle + project(q, 0) * scale;
            let (x, y) = match t {
                Topology::End => (middle, middle + project(*d, 0).unit() * 3.2),
                _ => (at(c.ports[0].point), at(c.ports[1].point)),
            };
            // The pipe the part is fitted into.
            for port in &c.ports {
                let out = match t {
                    Topology::End => project(*d, 0) * (-1.),
                    _ => project(port.point, 0),
                };
                let q = at(port.point);
                s.line(q, q + out.unit() * 7., PIPE, INK)
            }
            let side = project(WAYS[other].1, 0).unit();
            warnings.extend(choice.warnings.iter().cloned());
            sign(
                &mut s,
                &c,
                &mut choice,
                catalog,
                &Stand {
                    at: &at,
                    x,
                    y,
                    stem: Some(side),
                    flat: Some(side),
                    turned: false,
                    welded: [true, false],
                },
                &mut warnings,
            )?;
            s.k = 1.;
            let text = match t {
                Topology::Inline => format!("{name}  FLOW {flow}"),
                Topology::End => (*name).to_owned(),
                _ => format!("{name} / {}", WAYS[other].0),
            };
            s.mid(
                V(middle.0, HEAD + CELL.1 * (row as f64 + 0.95)),
                H,
                &text,
                INK,
            );
            symbols.push(choice);
        }
    }
    let first = &symbols[0];
    let title = format!(
        "{kind} {key}   {} v{}   {}",
        first.symbol, first.version, first.reason
    );
    let (title, size) = fit(&title, 3.6, w - 12.);
    s.text(V(6., 7.), size, &title, INK);
    s.svg.push_str("</svg>\n");
    // Every cell says the same about the part.
    let mut seen = BTreeSet::new();
    warnings.retain(|w| seen.insert(w.clone()));
    Ok(Drawing {
        conflicts: 0,
        svg: s.svg,
        warnings,
        symbols,
    })
}
