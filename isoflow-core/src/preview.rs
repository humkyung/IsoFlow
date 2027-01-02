//! One symbol in every direction of the plant, without a pipeline around it. It asks the same catalogue and uses the same
//! drawing code as a sheet, so what looks right here looks the same there.
use super::*;
use crate::symbol_catalog::{Axis, Side};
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
/// What the second row of a preview turns round on a part in line.
#[derive(Clone, Copy, PartialEq)]
enum Turn {
    Nothing,
    Flow,
    /// The smaller end comes first.
    Bores,
}
/// A made-up part of 200 mm that runs towards `way`.
fn part(kind: &str, key: &str, t: Topology, way: usize, other: usize, turn: Turn) -> Component {
    let end = |role: &str, d: usize, l: f64, bore: f64| Port {
        role: role.into(),
        point: WAYS[d].1.map(|v| v * l),
        bore,
    };
    let (main, small) = match turn {
        _ if !kind.starts_with("REDUCER") => (4., 4.),
        Turn::Bores => (2., 4.),
        _ => (4., 2.),
    };
    let flow = if turn == Turn::Flow { "2" } else { "1" };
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
/// The part with `pipe` mm of the pipe it is fitted into on each end, `middle` being the place of its centre.
#[allow(clippy::too_many_arguments)]
fn stand(
    s: &mut Sheet,
    c: &Component,
    t: Topology,
    [way, other]: [usize; 2],
    middle: V,
    pipe: f64,
    choice: &mut Resolution,
    catalog: &Catalog,
    warnings: &mut Vec<Warning>,
) -> Result<(), String> {
    // As long on paper as on a sheet.
    let scale = if t == Topology::Inline {
        layout::span(c, 200.) / 200.
    } else {
        layout::span(c, 100.) / 100.
    };
    let at = |q: Point| middle + project(q, 0) * scale;
    let (x, y) = match t {
        Topology::End => (middle, middle + project(WAYS[way].1, 0).unit() * CLOSING),
        _ => (at(c.ports[0].point), at(c.ports[1].point)),
    };
    // The pipe the part is fitted into.
    for port in &c.ports {
        let out = match t {
            Topology::End => project(WAYS[way].1, 0) * (-1.),
            _ => project(port.point, 0),
        };
        let q = at(port.point);
        s.line(q, q + out.unit() * pipe, PIPE, INK)
    }
    let side = project(WAYS[other].1, 0).unit();
    warnings.extend(choice.warnings.iter().cloned());
    sign(
        s,
        c,
        choice,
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
        warnings,
    )?;
    s.k = 1.;
    Ok(())
}
/// Something a rule may point at, with a small picture of it.
pub struct Choice {
    /// As a rule writes it: `builtin:valve.gate` or the id of a drawing of the set.
    pub symbol: String,
    pub version: u32,
    /// Empty for a symbol that only the engine itself can choose.
    pub fits: Vec<Topology>,
    /// Kinds a drawing of the set is made for. Empty for built-in symbols, which fit by their ends alone.
    pub kinds: Vec<String>,
    pub icon: String,
    /// A built-in symbol as drawings of a set, one for every arrangement it is used with, to go on from. Empty for a drawing
    /// of the set, which is one already.
    pub drawings: Vec<serde_json::Value>,
    /// The built-in symbol looks at more of a part than a drawing can, so that a drawing keeps one of its looks.
    pub varies: bool,
}
/// What the engine draws for a kind and a key when no rule says otherwise. Without a key: for a key it does not know.
pub struct Known {
    pub kind: &'static str,
    pub key: Option<&'static str>,
    /// The family that answers for this key when it has no rule of its own. None for a family itself and for a key
    /// that no family covers.
    pub family: Option<String>,
    pub fits: Topology,
    pub symbol: String,
}
pub struct Palette {
    pub symbols: Vec<Choice>,
    pub known: Vec<Known>,
}
/// How far a part that closes the pipe reaches on paper when nothing follows it.
pub(super) const CLOSING: f64 = 3.2;
/// The part a built-in symbol is traced on. A blind is taken as open, because without a state it would say so.
pub(super) fn sample_part(kind: &str, t: Topology) -> Component {
    let other = if t == Topology::Inline { 4 } else { 5 };
    let mut c = part(kind, "", t, 0, other, Turn::Nothing);
    c.attributes.push(("TEXT".into(), "OPEN".into()));
    c
}
/// A kind for the picture of a symbol that says nothing about kinds.
fn sample(t: Topology) -> &'static str {
    match t {
        Topology::Inline => "VALVE",
        Topology::Angle => "VALVE-ANGLE",
        Topology::Tee => "VALVE-3WAY",
        Topology::End => "CAP",
    }
}
const ICON: V = V(20., 16.);
/// The symbol on a pipe that runs east, as a sheet shows it.
fn icon(kind: &str, t: Topology, draw: Draw, catalog: &Catalog) -> Result<String, String> {
    let other = across(0)[0];
    let c = part(kind, "", t, 0, other, Turn::Nothing);
    let mut choice = catalog.resolve(&c).ok_or("no symbol")?;
    choice.draw = draw;
    let (w, h) = (ICON.0, ICON.1);
    let mut s = Sheet::default();
    write!(
        s.svg,
        "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 {w} {h}' font-family='Helvetica' stroke-linejoin='round' stroke-linecap='round'>"
    )
    .unwrap();
    // A branch that goes up needs the room above it.
    let low = matches!(t, Topology::Angle | Topology::Tee);
    let middle = V(w / 2., h * if low { 0.7 } else { 0.56 });
    stand(
        &mut s,
        &c,
        t,
        [0, other],
        middle,
        2.5,
        &mut choice,
        catalog,
        &mut vec![],
    )?;
    s.svg.push_str("</svg>");
    Ok(s.svg)
}
/// The symbol as drawings. It is taken from a part that has it by itself, because parts differ in length on paper.
fn drawings(b: &'static symbol::Builtin, known: &[Known]) -> Vec<serde_json::Value> {
    let name = format!("{}{}", crate::symbol_catalog::BUILTIN_PREFIX, b.id);
    Topology::ALL
        .iter()
        .filter_map(|&t| {
            let used = known.iter().find(|k| k.symbol == name && k.fits == t);
            let kind = match used {
                Some(k) => k.kind,
                None if b.fits.contains(&t) => sample(t),
                None => return None,
            };
            trace::definition(b, kind, t)
        })
        .collect()
}
/// Everything a rule can choose from, and what it would replace.
pub fn palette(catalog: &Catalog) -> Result<Palette, String> {
    let plain = Catalog::default();
    let mut known = vec![];
    for &(kind, t, keys) in symbol::KNOWN {
        for key in keys.iter().copied().map(Some).chain([None]) {
            // Two letters that no kind knows.
            let c = part(kind, key.unwrap_or("ZZ"), t, 0, across(0)[0], Turn::Nothing);
            let r = plain.resolve(&c).ok_or("no symbol")?;
            known.push(Known {
                kind,
                key,
                family: key
                    .and_then(symbol::family)
                    .filter(|f| Some(f.as_str()) != key),
                fits: t,
                symbol: r.symbol,
            })
        }
    }
    let mut symbols = vec![];
    for b in symbol::BUILTINS {
        let name = format!("{}{}", crate::symbol_catalog::BUILTIN_PREFIX, b.id);
        let used = known.iter().find(|k| k.symbol == name);
        if b.fits.is_empty() && used.is_none() {
            continue;
        }
        let (kind, t) = match (b.form, used) {
            // What follows from the geometry of its own kind is shown on a part of that kind.
            (Form::Branch | Form::Reducer, Some(k)) => (k.kind, k.fits),
            _ => {
                let t = b.fits.first().copied().unwrap_or(Topology::Inline);
                (sample(t), t)
            }
        };
        symbols.push(Choice {
            symbol: name,
            version: symbol::BUILTIN_VERSION,
            fits: b.fits.to_vec(),
            kinds: vec![],
            icon: icon(kind, t, Draw::Builtin(b), &plain)?,
            drawings: drawings(b, &known),
            varies: trace::varies(b.form),
        })
    }
    for (i, d) in catalog.definitions().iter().enumerate() {
        symbols.push(Choice {
            symbol: d.id.clone(),
            version: d.version,
            fits: vec![d.topology],
            kinds: d.kinds.clone(),
            icon: icon(&d.kinds[0], d.topology, Draw::Own(i), catalog)?,
            drawings: vec![],
            varies: false,
        })
    }
    Ok(Palette { symbols, known })
}
/// Six directions side by side. For a part in line the second row turns the flow, or the ends of a reducer; where the
/// symbol looks to the spindle or the flat side, a third row turns that. For a part with a branch or a corner the second
/// row turns the branch.
pub fn preview(kind: &str, key: &str, catalog: &Catalog) -> Result<Drawing, String> {
    if symbol::fixed(kind) {
        return Err(format!("{kind} has no symbol of its own"));
    }
    let usual = usual(kind);
    let t = catalog.meant(kind, key, usual).unwrap_or(usual);
    let first = catalog
        .resolve(&part(kind, key, t, 0, across(0)[0], Turn::Nothing))
        .ok_or("no symbol")?;
    let (by_flow, sided) = match first.draw {
        Draw::Own(i) => {
            let d = catalog.own(i);
            (
                d.axis == Axis::Flow,
                matches!(d.side, Side::Spindle | Side::Flat),
            )
        }
        Draw::Builtin(b) => (false, b.id == "reducer.eccentric"),
    };
    let turned = if kind.starts_with("REDUCER") && !by_flow {
        Turn::Bores
    } else {
        Turn::Flow
    };
    // Which of the two directions across the pipe is taken, and what is turned round.
    let rows: &[(usize, Turn)] = match t {
        Topology::End => &[(0, Turn::Nothing)],
        Topology::Inline if sided => &[(0, Turn::Nothing), (0, turned), (1, Turn::Nothing)],
        Topology::Inline => &[(0, Turn::Nothing), (0, turned)],
        _ => &[(0, Turn::Nothing), (1, Turn::Nothing)],
    };
    let (w, h) = (CELL.0 * 6., HEAD + CELL.1 * rows.len() as f64);
    let mut s = Sheet::default();
    writeln!(
        s.svg,
        "<svg xmlns='http://www.w3.org/2000/svg' width='{w}mm' height='{h}mm' viewBox='0 0 {w} {h}' font-family='Helvetica' stroke-linejoin='round' stroke-linecap='round'>"
    )
    .unwrap();
    s.rect(V(0., 0.), w, h, "white");
    let mut warnings: Vec<Warning> = vec![];
    let mut symbols: Vec<Resolution> = vec![];
    for (row, &(side, turn)) in rows.iter().enumerate() {
        for (way, (name, _)) in WAYS.iter().enumerate() {
            let other = across(way)[side];
            let c = part(kind, key, t, way, other, turn);
            let mut choice = catalog.resolve(&c).ok_or("no symbol")?;
            let middle = V(
                CELL.0 * (way as f64 + 0.5),
                HEAD + CELL.1 * (row as f64 + 0.42),
            );
            stand(
                &mut s,
                &c,
                t,
                [way, other],
                middle,
                7.,
                &mut choice,
                catalog,
                &mut warnings,
            )?;
            let text = match t {
                Topology::Inline => {
                    let what = if turned == Turn::Bores {
                        format!("{} x {}", c.ports[0].bore, c.ports[1].bore)
                    } else {
                        format!("FLOW {}", if turn == Turn::Flow { 2 } else { 1 })
                    };
                    let side = if sided {
                        format!(" / {}", WAYS[other].0)
                    } else {
                        String::new()
                    };
                    format!("{name}  {what}{side}")
                }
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
    // Names of symbols and rules are for programs and logs; the picture itself is for people.
    let first = &symbols[0];
    let said = format!("{} v{} {}", first.symbol, first.version, first.reason);
    writeln!(s.svg, "<desc>{}</desc>", escape(&said)).unwrap();
    let (title, size) = fit(&format!("{kind} {key}"), 3.6, w - 12.);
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
