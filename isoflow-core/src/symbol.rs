//! Built-in symbols: what the engine draws for a component when no symbol set says otherwise.
//! A key is read together with its kind, because ISOGEN uses some keys for several kinds. What is not known is reported,
//! never guessed. Diagnostics, previews and sheets all ask `symbol_catalog`, which asks here.
use crate::{graph::TOL_MM, Component, Point};
use Topology::*;

/// Drawing routine of a built-in symbol and the code it works by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    Pipe,
    Bend,
    Branch,
    Flange {
        neck: bool,
    },
    Gasket,
    Reducer,
    Valve(&'static str),
    Inline(&'static str),
    Coupling(&'static str),
    Special(&'static str),
    /// A question mark in the warning colour.
    Unknown,
}
/// How the ends of a part lie. A symbol made for one arrangement cannot stand for another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Topology {
    /// Two ends in line.
    Inline,
    /// Two ends whose legs meet in a corner.
    Angle,
    /// Two ends and a branch.
    Tee,
    /// One end: the part closes the pipe.
    End,
}
impl Topology {
    pub const ALL: [Topology; 4] = [Inline, Angle, Tee, End];
    pub fn name(self) -> &'static str {
        match self {
            Inline => "inline",
            Angle => "angle",
            Tee => "tee",
            End => "end",
        }
    }
}
#[derive(Debug, PartialEq, Eq)]
pub struct Builtin {
    pub id: &'static str,
    pub form: Form,
    /// Parts a rule may point at this symbol. Empty: the symbol follows from the geometry of its own kind.
    pub fits: &'static [Topology],
}
/// Raised when a built-in symbol changes its look. Rules name it, so that a published set says what it was checked with.
pub const BUILTIN_VERSION: u32 = 1;
const fn b(id: &'static str, form: Form, fits: &'static [Topology]) -> Builtin {
    Builtin { id, form, fits }
}
pub const BUILTINS: &[Builtin] = &[
    b("unresolved", Form::Unknown, &[]),
    b("pipe", Form::Pipe, &[]),
    b("bend", Form::Bend, &[]),
    b("tee", Form::Branch, &[]),
    b("cross", Form::Branch, &[]),
    b("olet", Form::Branch, &[]),
    b("flange.neck", Form::Flange { neck: true }, &[]),
    b("flange.plate", Form::Flange { neck: false }, &[]),
    b("gasket", Form::Gasket, &[]),
    b("reducer.concentric", Form::Reducer, &[]),
    b("reducer.eccentric", Form::Reducer, &[]),
    // Valves, by the first two letters of the key.
    b("valve.general", Form::Valve("VV"), &[Inline]),
    b("valve.gate", Form::Valve("VT"), &[Inline]),
    b("valve.globe", Form::Valve("VG"), &[Inline]),
    b("valve.ball", Form::Valve("VB"), &[Inline]),
    b("valve.butterfly", Form::Valve("VY"), &[Inline]),
    b("valve.plug", Form::Valve("VP"), &[Inline]),
    b("valve.needle", Form::Valve("VN"), &[Inline]),
    b("valve.diaphragm", Form::Valve("VD"), &[Inline]),
    b("valve.spring", Form::Valve("VR"), &[Inline]),
    b("valve.check", Form::Valve("CK"), &[Inline]),
    b("valve.check.plain", Form::Valve("VC"), &[Inline]),
    b("valve.unknown", Form::Valve(""), &[]),
    // In-line parts and the operators that come as instruments.
    b("cap", Form::Inline("KA**"), &[End]),
    b("pipe.fixed", Form::Inline("FPPL"), &[Inline]),
    b("pipe.fixed.flanged", Form::Inline("FPFL"), &[Inline]),
    b("instrument", Form::Inline("II**"), &[Inline]),
    b("orifice", Form::Inline("OP"), &[Inline]),
    b("valve.solenoid", Form::Inline("SV**"), &[Inline]),
    b("valve.control", Form::Inline("CV**"), &[Inline]),
    b("valve.motor", Form::Inline("MV**"), &[Inline]),
    b("coupling.socket", Form::Coupling("COSW"), &[Inline]),
    b("coupling.threaded", Form::Coupling("COSC"), &[Inline]),
    b("coupling.compression", Form::Coupling("COCP"), &[Inline]),
    b("nipple", Form::Coupling("NRSC"), &[Inline]),
    b("flange.blind", Form::Coupling("FLBL"), &[End]),
    b("plug", Form::Special("PLUG"), &[Inline]),
    b("blind.spectacle", Form::Special("FIG8"), &[Inline]),
    b("blind.spacer", Form::Special("SPACER"), &[Inline]),
    b("trap", Form::Special("TRAP"), &[Inline]),
    b("strainer", Form::Special("FILTER"), &[Inline, Angle]),
    b("valve.angle", Form::Special("ANGLE"), &[Angle]),
    b("valve.relief", Form::Special("RELIEF"), &[Angle]),
    b("valve.control.angle", Form::Special("ANGLE-I"), &[Angle]),
    b("valve.multiway", Form::Special("ANGLE"), &[Tee]),
    b("valve.control.3way", Form::Special("3WAY"), &[Tee]),
    b("instrument.return", Form::Special("RETURN"), &[]),
    b("gauge", Form::Special("DIAL"), &[End]),
    b("tee.pad", Form::Special("PAD"), &[]),
    b("tee.stub", Form::Special("STUB"), &[]),
    b("flange.lap", Form::Special("LAP"), &[]),
    b("reducer.branched", Form::Special("RED-TEE"), &[]),
    b("elbolet", Form::Special("ELBOLET"), &[]),
    b("latrolet", Form::Special("LAT"), &[]),
    b("bellmouth", Form::Special("BELL"), &[Inline]),
    b("outlet", Form::Special("OUT"), &[Inline]),
    b("hose", Form::Special("HOSE"), &[Inline]),
    b("bellows", Form::Special("EXP"), &[Inline]),
    b("sprinkler", Form::Special("SPRINKLER"), &[Inline]),
    b("nozzle", Form::Special("NOZZLE"), &[Inline]),
    b("isolation", Form::Special("ISO"), &[Inline]),
    b("rupture.disc", Form::Special("DISC"), &[Inline, Angle]),
    b("flame.arrester", Form::Special("FA"), &[Inline, Angle]),
    b("silencer", Form::Special("SIL"), &[Inline, Angle]),
    b("sight.glass", Form::Special("SG"), &[Inline, Angle]),
    b("screen", Form::Special("SCR"), &[Inline, Angle]),
    b("injector", Form::Special("INJ"), &[Inline, Angle]),
    b("sampling", Form::Special("SMP"), &[Inline, Angle]),
    // A circle with the key in it, for a part that says no more.
    b("special", Form::Special("OTHER"), &[]),
];
/// Kinds whose symbol can be chosen, how their ends usually lie, and the keys the engine knows on them. For lists that
/// people choose from: a rule may name other kinds and keys as well. Tees and reducers follow from their own geometry, so
/// only a drawing of the set makes sense for them.
pub const KNOWN: &[(&str, Topology, &[&str])] = &[
    (
        "VALVE",
        Inline,
        &[
            "VV**", "VT**", "VG**", "VB**", "VY**", "VP**", "VN**", "VD**", "VR**", "CK**", "VC**",
        ],
    ),
    ("VALVE-ANGLE", Angle, &["AV**", "AR**"]),
    ("VALVE-3WAY", Tee, &[]),
    (
        "INSTRUMENT",
        Inline,
        &["CV**", "MV**", "SV**", "II**", "OP"],
    ),
    ("INSTRUMENT-ANGLE", Angle, &["CA**", "RA**"]),
    ("INSTRUMENT-3WAY", Tee, &["C3**"]),
    ("INSTRUMENT-DIAL", End, &["IDPL"]),
    ("FILTER", Inline, &["FI**"]),
    ("TRAP", Inline, &["TROF", "TOSO"]),
    ("EXPANSION-JOINT", Inline, &["EXBW", "EXFL", "EX**"]),
    ("COUPLING", Inline, &["COSW", "COSC", "COCP", "NRSC"]),
    ("CAP", End, &["KA**"]),
    ("FLANGE-BLIND", End, &["FLBL"]),
    ("PIPE-FIXED", Inline, &["FPPL", "FPFL"]),
    ("MISC-COMPONENT", Inline, &["PL", "OB", "SB", "SP"]),
    ("MISC-COMPONENT-ANGLE", Angle, &[]),
    ("TEE", Tee, &["TE**"]),
    ("REDUCER-CONCENTRIC", Inline, &["RC**"]),
    ("REDUCER-ECCENTRIC", Inline, &["RE**"]),
];
/// Two letters that spell an end connection. A family answers for a key that ends with one of them.
pub const ENDS: [&str; 8] = ["BW", "SW", "SC", "FL", "CP", "PL", "CL", "GL"];
pub fn named(id: &str) -> Option<&'static Builtin> {
    BUILTINS.iter().find(|b| b.id == id)
}
/// What decided on a built-in symbol.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    /// The kind alone.
    Kind,
    /// The whole key.
    Exact,
    /// The key without its end connection.
    Family,
    /// The description.
    Text,
    /// The ends: a body that turns is an angle valve whatever it was exported as.
    Shape,
    Nothing,
}
#[derive(Clone, Copy, Debug)]
pub struct Found {
    pub symbol: &'static Builtin,
    pub by: By,
}
/// Keys are compared without regard to case or surrounding space.
pub fn normal(key: Option<&str>) -> String {
    key.unwrap_or("").trim().to_ascii_uppercase()
}
/// Catalogue form of a key that spells its end connection: `KABW` is `KA**`.
/// Only for lookups that found no exact entry, because some full keys carry their own meaning.
pub fn generic(key: &str) -> Option<String> {
    let head = key.get(..2)?;
    ENDS.contains(&key.get(2..)?).then(|| format!("{head}**"))
}
/// The family whose rule answers for a key that has none of its own. A shared key always has to be named itself.
pub fn family(key: &str) -> Option<String> {
    generic(key).filter(|_| shared(key).is_none())
}
/// Keys that mean something else on another kind, and the kinds on which they have a meaning.
fn shared(key: &str) -> Option<&'static [&'static str]> {
    match key {
        "EXBW" | "EXFL" => Some(&[
            "REDUCER-ECCENTRIC-TEED",
            "REDUCER-ECCENTRIC",
            "MISC-COMPONENT",
            "EXPANSION-JOINT",
        ]),
        "TROF" | "TOSO" => Some(&["TEE", "TRAP", "TRAP-RETURN", "TRAP-OFFSET"]),
        _ => None,
    }
}
/// The key belongs to other kinds. It must not choose a symbol here, neither built in nor by a rule.
pub fn clashes(kind: &str, key: &str) -> bool {
    shared(key).is_some_and(|kinds| !kinds.contains(&kind))
}
/// Kinds on which the engine knows a key: itself, or its family. `VTFL` and `VT**` belong to a `VALVE`.
pub fn kinds_of(key: &str) -> Vec<&'static str> {
    let family = family(key);
    KNOWN
        .iter()
        .filter(|(kind, _, keys)| {
            (keys.contains(&key) || family.as_deref().is_some_and(|f| keys.contains(&f)))
                && !clashes(kind, key)
        })
        .map(|k| k.0)
        .collect()
}
/// Keys of parts whose symbol follows from their geometry: bends, crosses, flanges and welds.
pub fn geometric(key: &str) -> bool {
    ["EL", "BE", "PB", "CR", "FL"]
        .iter()
        .any(|p| key.starts_with(p))
        || key.starts_with('W') && key[1..].starts_with(['W', 'S', 'F', 'O'])
}
/// Kinds whose drawing is the line itself or belongs to a bolted joint. Their symbol cannot be replaced.
pub fn fixed(kind: &str) -> bool {
    matches!(
        kind,
        "PIPE"
            | "ELBOW"
            | "BEND"
            | "CROSS"
            | "OLET"
            | "FLANGE"
            | "GASKET"
            | "LAPJOINT-STUBEND"
            | "WELD"
            | "BOLT"
            | "SUPPORT"
            | "FLOW-ARROW"
    ) || kind.starts_with("END-")
}
/// Records without ports that mark something on a pipe.
pub(crate) fn accessory(c: &Component) -> bool {
    c.ports.is_empty()
        && matches!(
            c.kind.as_str(),
            "BOLT" | "FLOW-ARROW" | "SUPPORT" | "END-POSITION-OPEN" | "END-POSITION-CLOSED"
        )
}
fn apart(a: Point, b: Point) -> f64 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt()
}
/// The corner of a part that turns or branches.
pub(crate) fn corner(c: &Component) -> Option<Point> {
    let q = c.centre?;
    let way = |p: Point| {
        let l = apart(q, p).max(1e-9);
        [0, 1, 2].map(|i| (p[i] - q[i]) / l)
    };
    let bent = c.ports.len() != 2 || {
        let (u, v) = (way(c.ports[0].point), way(c.ports[1].point));
        u.iter().zip(v).map(|(x, y)| x * y).sum::<f64>().abs() < 0.9999
    };
    bent.then_some(q)
}
/// Turns or branches within its body. Some exporters put the centre on one end: that is no turn.
pub(crate) fn turns(c: &Component) -> bool {
    corner(c).is_some_and(|q| c.ports.iter().all(|t| apart(t.point, q) > TOL_MM))
}
/// An angle valve turns within its body. The pipe ends at its weld, and its legs are measured by themselves.
/// A control or relief valve comes as an instrument and is measured alike.
pub(crate) fn angled(c: &Component) -> bool {
    (c.kind.starts_with("VALVE") || c.kind.starts_with("INSTRUMENT")) && turns(c)
}
/// None for an arrangement no exchangeable symbol is made for.
pub fn topology(c: &Component) -> Option<Topology> {
    let closes = matches!(c.kind.as_str(), "CAP" | "FLANGE-BLIND" | "INSTRUMENT-DIAL");
    match c.ports.len() {
        1 if c.centre.is_none() => Some(End),
        2 if closes => Some(End),
        2 if turns(c) => Some(Angle),
        2 => Some(Inline),
        3 if c.centre.is_some()
            && c.ports.iter().filter(|t| t.role == "END-POINT").count() == 2
            && c.ports.iter().any(|t| t.role == "BRANCH1-POINT") =>
        {
            Some(Tee)
        }
        _ => None,
    }
}
/// The two ends are far enough from each other to give a direction. Nearer ones fall together on paper.
fn directed(c: &Component) -> bool {
    match c.ports.len() {
        1 => c.centre.is_none(),
        2 => apart(c.ports[0].point, c.ports[1].point) >= 0.2,
        _ => false,
    }
}
/// What the engine draws by itself.
pub fn builtin(c: &Component) -> Found {
    let key = normal(c.skey.as_deref());
    let kind = c.kind.as_str();
    let found = |id: &str, by| Found {
        symbol: named(id).expect("built-in symbol"),
        by,
    };
    let none = found("unresolved", By::Nothing);
    if c.ports.is_empty() {
        return none;
    }
    let by_kind = match kind {
        "PIPE" => "pipe",
        "ELBOW" | "BEND" => "bend",
        "TEE" => "tee",
        "CROSS" => "cross",
        "OLET" => "olet",
        "FLANGE" if key.starts_with("FLWN") || key.is_empty() => "flange.neck",
        "FLANGE" => "flange.plate",
        "GASKET" => "gasket",
        "REDUCER-CONCENTRIC" => "reducer.concentric",
        "REDUCER-ECCENTRIC" => "reducer.eccentric",
        _ => "",
    };
    if !by_kind.is_empty() {
        return found(by_kind, By::Kind);
    }
    if clashes(kind, &key) {
        return none;
    }
    // A key such as EXBW has a meaning of its own, others are told by their first two letters.
    let by = if shared(&key).is_none() && (generic(&key).is_some() || key.ends_with("**")) {
        By::Family
    } else {
        By::Exact
    };
    let full = generic(&key).unwrap_or_else(|| key.clone());
    let angle = c.ports.len() == 2 && angled(c);
    if directed(c) {
        let id = match (kind, key.as_str(), full.as_str()) {
            ("COUPLING", "COSW", _) if c.ports.len() == 2 => "coupling.socket",
            ("COUPLING", "COSC", _) if c.ports.len() == 2 => "coupling.threaded",
            ("COUPLING", "COCP", _) if c.ports.len() == 2 => "coupling.compression",
            ("COUPLING", "NRSC", _) if c.ports.len() == 2 => "nipple",
            ("FLANGE-BLIND", "FLBL", _) => "flange.blind",
            ("CAP", _, "KA**") => "cap",
            ("PIPE-FIXED", "FPPL", _) => "pipe.fixed",
            ("PIPE-FIXED", "FPFL", _) => "pipe.fixed.flanged",
            ("INSTRUMENT", _, "II**") if !angle => "instrument",
            ("INSTRUMENT", _, "OP") if !angle => "orifice",
            ("INSTRUMENT", _, "SV**") if !angle => "valve.solenoid",
            ("INSTRUMENT", _, "CV**") if !angle => "valve.control",
            ("INSTRUMENT", _, "MV**") if !angle => "valve.motor",
            _ => "",
        };
        if !id.is_empty() {
            return found(id, by);
        }
    }
    if kind == "VALVE" && !angle {
        // Alias ISOGEN Symbol Keys pp. 82-85.
        let id = match full.as_str() {
            "VV**" => "valve.general",
            "VT**" => "valve.gate",
            "VG**" => "valve.globe",
            "VB**" => "valve.ball",
            "VY**" => "valve.butterfly",
            "VP**" => "valve.plug",
            "VN**" => "valve.needle",
            "VD**" => "valve.diaphragm",
            "VR**" => "valve.spring",
            "CK**" => "valve.check",
            "VC**" => "valve.check.plain",
            _ => return found("valve.unknown", By::Nothing),
        };
        return found(id, by);
    }
    if angle && matches!(kind, "VALVE" | "INSTRUMENT") {
        return found("valve.angle", By::Shape);
    }
    let special = |k: &str| {
        Some(match (kind, k) {
            ("MISC-COMPONENT", "PL") => "plug",
            ("MISC-COMPONENT", "OB" | "SB") => "blind.spectacle",
            ("MISC-COMPONENT", "SP") => "blind.spacer",
            ("TRAP-OFFSET", "TO**") | ("TRAP" | "TRAP-RETURN" | "TRAP-OFFSET", "TROF" | "TOSO") => {
                "trap"
            }
            ("EXPANSION-JOINT", "EX**") => "bellows",
            ("VALVE-ANGLE", "AV**") => "valve.angle",
            ("VALVE-ANGLE", "AR**") => "valve.relief",
            ("INSTRUMENT-ANGLE", "CA**") => "valve.control.angle",
            // Relief and pressure control valves: issued sheets show the body and tell them by their tag.
            ("INSTRUMENT-ANGLE", "RA**") => "valve.angle",
            ("INSTRUMENT-3WAY", "C3**") => "valve.control.3way",
            ("INSTRUMENT-RETURN", "IR**") => "instrument.return",
            ("INSTRUMENT-DIAL", "IDPL") => "gauge",
            ("TEE-STUB", "TERF") => "tee.pad",
            ("TEE-STUB", "TESO") => "tee.stub",
            ("LAPJOINT-STUBEND", "FLSE") => "flange.lap",
            ("REDUCER-CONCENTRIC-TEED", "CB**") => "reducer.branched",
            ("ELBOLET", "CE**") => "elbolet",
            ("FILTER", "FI**") => "strainer",
            _ => return None,
        })
    };
    if let Some(id) = special(&key).or_else(|| special(&full)) {
        return found(id, by);
    }
    match kind {
        "VALVE-3WAY" | "VALVE-4WAY" if c.centre.is_some() => found("valve.multiway", By::Kind),
        // MarkupFlow writes no key when the two ends of a strainer differ: the kind alone tells what it is.
        "FILTER" if key.is_empty() => found("strainer", By::Kind),
        "MISC-COMPONENT"
            if matches!(full.as_str(), "NC**" | "ND**" | "FX**" | "EX**" | "MC" | "") =>
        {
            described(c, &key, by)
        }
        "MISC-COMPONENT-ANGLE" if full == "ND**" => described(c, &key, by),
        _ => none,
    }
}
/// A miscellaneous part is told by its description, since its key only says that it is one.
fn described(c: &Component, key: &str, by: By) -> Found {
    let text = ["ITEM-DESCRIPTION", "TEXT", "ITEM-CODE"]
        .map(|k| c.attribute(k).unwrap_or(""))
        .join(" ")
        .to_ascii_uppercase();
    let has = |v: &str| text.contains(v);
    let (id, by) = if has("STEAM TRAP") {
        ("trap", By::Text)
    } else if has("BELL MOUTH") {
        ("bellmouth", By::Text)
    } else if has("TO F-") {
        ("outlet", By::Text)
    } else if has("HOSE") {
        ("hose", By::Text)
    } else if has("SPRINKLER") {
        ("sprinkler", By::Text)
    } else if has("NOZZLE") {
        ("nozzle", By::Text)
    } else if has("ISOLATION KIT") {
        ("isolation", By::Text)
    } else if has("RUPTURE") || has("PSE-") {
        ("rupture.disc", By::Text)
    } else if has("EXPANSION") {
        ("bellows", By::Text)
    } else if has("STRAINER") {
        ("strainer", By::Text)
    } else if has("FLAME ARR") {
        ("flame.arrester", By::Text)
    } else if has("SILENCER") {
        ("silencer", By::Text)
    } else if has("LATROLET") {
        ("latrolet", By::Text)
    } else if has("TO FUNNEL") || has("TO ATM") || has("TO. ATM") || has("TO GRADE") {
        ("outlet", By::Text)
    } else if has("SIGHT GLASS") {
        ("sight.glass", By::Text)
    } else if has("SCREEN") {
        ("screen", By::Text)
    } else if has("INJECTOR") {
        ("injector", By::Text)
    } else if has("SAMPLING") {
        ("sampling", By::Text)
    } else if key.starts_with("EX") {
        // Bellows, also when the description does not say so.
        ("bellows", by)
    } else if key.is_empty() {
        // Neither a key nor a telling description: leave it to be reported as unknown.
        ("unresolved", By::Nothing)
    } else {
        ("special", by)
    };
    Found {
        symbol: named(id).expect("built-in symbol"),
        by,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::Port;
    fn part(kind: &str, key: &str) -> Component {
        Component {
            kind: kind.into(),
            skey: (!key.is_empty()).then(|| key.into()),
            ports: [0., 200.]
                .map(|x| Port {
                    role: "END-POINT".into(),
                    point: [x, 0., 0.],
                    bore: 2.,
                })
                .into(),
            ..Default::default()
        }
    }
    fn id(kind: &str, key: &str) -> &'static str {
        builtin(&part(kind, key)).symbol.id
    }
    #[test]
    fn connection_suffix() {
        assert_eq!(generic("KABW").as_deref(), Some("KA**"));
        assert_eq!(generic("KA**"), None);
        assert_eq!(generic("OP"), None);
    }
    #[test]
    fn identifiers_are_unique() {
        for (i, s) in BUILTINS.iter().enumerate() {
            assert!(BUILTINS[..i].iter().all(|t| t.id != s.id), "{}", s.id)
        }
    }
    #[test]
    fn the_same_key_on_different_kinds() {
        for k in ["EXFL", "EXBW"] {
            assert_eq!(id("REDUCER-ECCENTRIC", k), "reducer.eccentric");
            assert_eq!(id("MISC-COMPONENT", k), "bellows");
            assert_eq!(id("EXPANSION-JOINT", k), "bellows");
            for kind in ["VALVE", "TRAP", "INSTRUMENT"] {
                assert_eq!(id(kind, k), "unresolved", "{kind} {k}")
            }
            assert!(clashes("PIPE", k) && !clashes("REDUCER-ECCENTRIC-TEED", k));
        }
        for k in ["TROF", "TOSO"] {
            assert_eq!(id("TEE", k), "tee");
            assert_eq!(id("TRAP", k), "trap");
            assert_eq!(id("MISC-COMPONENT", k), "unresolved");
        }
    }
    #[test]
    fn a_shared_key_counts_as_a_whole() {
        assert_eq!(builtin(&part("MISC-COMPONENT", "EXBW")).by, By::Exact);
        assert_eq!(builtin(&part("VALVE", "VTFL")).by, By::Family);
        assert_eq!(builtin(&part("COUPLING", "COSW")).by, By::Family);
        assert_eq!(builtin(&part("INSTRUMENT", "OP")).by, By::Exact);
    }
    #[test]
    fn valve_keys() {
        assert_eq!(id("VALVE", " vtfl "), "valve.gate");
        assert_eq!(id("VALVE", "VT**"), "valve.gate");
        assert_eq!(id("VALVE", "VGFL"), "valve.globe");
        // The first two letters alone say nothing.
        assert_eq!(id("VALVE", "VTXX"), "valve.unknown");
        assert_eq!(id("VALVE", ""), "valve.unknown");
    }
    #[test]
    fn a_body_that_turns_is_an_angle_valve() {
        let mut c = part("VALVE", "VVFL");
        c.ports[1].point = [200., 0., -150.];
        c.centre = Some([200., 0., 0.]);
        assert_eq!(builtin(&c).symbol.id, "valve.angle");
        assert_eq!(builtin(&c).by, By::Shape);
        assert_eq!(topology(&c), Some(Topology::Angle));
        // The centre on one end is no turn.
        c.centre = Some(c.ports[0].point);
        assert_eq!(builtin(&c).symbol.id, "valve.general");
        assert_eq!(topology(&c), Some(Topology::Inline));
    }
    #[test]
    fn miscellaneous_parts_are_told_by_their_description() {
        let mut c = part("MISC-COMPONENT", "NC**");
        assert_eq!(builtin(&c).symbol.id, "special");
        c.attributes
            .push(("ITEM-DESCRIPTION".into(), "Pilot Sprinkler".into()));
        for (text, want) in [
            ("Pilot Sprinkler", "sprinkler"),
            ("Steam trap X1", "trap"),
            ("Bell mouth X2", "bellmouth"),
        ] {
            c.attributes[0].1 = text.into();
            assert_eq!(builtin(&c).symbol.id, want);
            assert_eq!(builtin(&c).by, By::Text);
        }
        c.skey = None;
        c.attributes.clear();
        assert_eq!(builtin(&c).symbol.id, "unresolved");
    }
    #[test]
    fn ends_tell_the_arrangement() {
        let mut c = part("CAP", "KABW");
        assert_eq!(topology(&c), Some(Topology::End));
        c.ports.pop();
        assert_eq!(topology(&c), Some(Topology::End));
        let mut c = part("TEE", "TEBW");
        c.centre = Some([100., 0., 0.]);
        c.ports.push(Port {
            role: "BRANCH1-POINT".into(),
            point: [100., 50., 0.],
            bore: 2.,
        });
        assert_eq!(topology(&c), Some(Topology::Tee));
        c.ports.push(Port {
            role: "BRANCH2-POINT".into(),
            point: [100., -50., 0.],
            bore: 2.,
        });
        assert_eq!(topology(&c), None);
    }
}
