//! Symbol sets: which symbol a component gets, and the drawings a project brings along.
//! One `Catalog` answers for diagnostics, previews and sheets, so that they cannot disagree. Without a set it answers
//! with the built-in symbols alone. The file format is described by `schema/iso-symbol-set-v1.json`.
use crate::{
    digest,
    symbol::{self, Builtin, By, Topology, BUILTIN_VERSION},
    Component, Warning,
};
use serde_json::{Map, Value};
use std::collections::HashMap;

pub const SCHEMA_VERSION: u64 = 1;
/// Prefix of a `symbolId` that names a built-in symbol.
pub const BUILTIN_PREFIX: &str = "builtin:";
const MAX_RULES: usize = 2000;
const MAX_DEFINITIONS: usize = 500;
const MAX_SHAPES: usize = 200;
const MAX_POINTS: usize = 200;
const MAX_FAULTS: usize = 100;
/// Farthest coordinate from the origin, in millimetres on paper.
const REACH: f64 = 25.;
/// Longest text of a symbol.
const MAX_TEXT: usize = 6;

/// What is wrong with a set: where (JSON pointer), a stable code for callers, and a sentence for logs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fault {
    pub path: String,
    pub code: &'static str,
    pub message: String,
}
impl std::fmt::Display for Fault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let at = if self.path.is_empty() {
            "/"
        } else {
            &self.path
        };
        write!(f, "{at} {}: {}", self.code, self.message)
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Scope {
    Project,
    Standard,
}
#[derive(Debug, Clone, Copy)]
enum Target {
    Builtin(&'static Builtin),
    Own(usize),
}
#[derive(Debug)]
struct Rule {
    id: String,
    target: Target,
}
/// Which way a symbol looks along the pipe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Axis {
    /// From the first end to the second.
    Ports,
    /// From where the medium comes, as `FLOW` tells.
    Flow,
    /// From the larger end to the smaller.
    Bore,
}
/// Where the upper side of a symbol turns to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    /// It turns with the pipe and is never mirrored.
    None,
    /// To the top of the sheet.
    Up,
    /// To the spindle.
    Spindle,
    /// To the flat side of an eccentric reducer.
    Flat,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fill {
    None,
    Paper,
    Ink,
}
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Figure {
    Path {
        points: Vec<[f64; 2]>,
        fill: Fill,
    },
    Circle {
        centre: [f64; 2],
        radius: f64,
        fill: Fill,
    },
    Text {
        at: [f64; 2],
        height: f64,
        text: String,
        /// White letters, for a dark shape under them.
        paper: bool,
    },
}
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Shape {
    pub figure: Figure,
    pub width: f64,
    /// Follows the spindle instead of standing square on the pipe.
    pub operator: bool,
}
/// A drawing of the set. Coordinates are millimetres on paper, x from arrive to leave, y to the upper side.
#[derive(Debug)]
pub struct Definition {
    pub id: String,
    pub version: u32,
    pub(crate) topology: Topology,
    pub(crate) arrive: [f64; 2],
    pub(crate) leave: [f64; 2],
    pub(crate) tee: [f64; 2],
    pub(crate) spindle: Option<[f64; 2]>,
    pub(crate) axis: Axis,
    pub(crate) side: Side,
    pub(crate) shapes: Vec<Shape>,
    pub(crate) kinds: Vec<String>,
}
type Keyed = HashMap<(Scope, String, String), usize>;
/// Rules and drawings of one set. `Catalog::default()` has none and leaves everything to the built-in symbols.
#[derive(Debug, Default)]
pub struct Catalog {
    /// Empty when no set was read.
    pub set_id: String,
    pub revision: u64,
    pub base: String,
    /// Digest of the file as it was read.
    pub sha256: String,
    rules: Vec<Rule>,
    definitions: Vec<Definition>,
    exact: Keyed,
    family: Keyed,
}
#[derive(Debug, Clone, Copy)]
pub(crate) enum Draw {
    Builtin(&'static Builtin),
    Own(usize),
}
/// A rule as it was written.
#[derive(Debug, Clone)]
pub(crate) struct Chosen {
    pub kind: String,
    /// `VTFL`, or `VT**` for a family.
    pub key: String,
    pub symbol: String,
    pub version: u32,
    /// Place among the drawings of the set. None for a built-in symbol.
    pub own: Option<usize>,
}
/// The answer for one component.
#[derive(Debug, Clone)]
pub struct Resolution {
    pub line: usize,
    pub kind: String,
    /// As written in the PCF.
    pub key: String,
    /// `builtin:valve.gate` or the id of a drawing of the set.
    pub symbol: String,
    pub version: u32,
    pub rule: Option<String>,
    pub reason: &'static str,
    /// What to check about the choice. The sheet carries the same sentences.
    pub warnings: Vec<Warning>,
    pub(crate) draw: Draw,
}
impl Resolution {
    /// Drawn as a question mark after all, because nothing could be drawn on paper.
    pub(crate) fn give_up(&mut self, c: &Component) -> Warning {
        let none = symbol::named("unresolved").expect("built-in symbol");
        self.draw = Draw::Builtin(none);
        self.symbol = format!("{BUILTIN_PREFIX}{}", none.id);
        self.version = BUILTIN_VERSION;
        self.rule = None;
        self.reason = "unresolved";
        let w = unsupported(c);
        self.warnings.push(w.clone());
        w
    }
}
fn unsupported(c: &Component) -> Warning {
    let key = c.skey.as_deref().unwrap_or("");
    Warning::of("symbol", c, format!("{} {key} unsupported", c.kind))
}
impl Catalog {
    pub fn definition(&self, id: &str, version: u32) -> Option<&Definition> {
        self.definitions
            .iter()
            .find(|d| d.id == id && d.version == version)
    }
    pub(crate) fn definitions(&self) -> &[Definition] {
        &self.definitions
    }
    pub(crate) fn into_definitions(self) -> Vec<Definition> {
        self.definitions
    }
    /// The rules in their order.
    pub(crate) fn chosen(&self) -> Vec<Chosen> {
        let mut all: Vec<(usize, Chosen)> = self
            .exact
            .iter()
            .chain(&self.family)
            .map(|((_, kind, key), &r)| {
                let (symbol, version, own) = match self.rules[r].target {
                    Target::Builtin(b) => {
                        (format!("{BUILTIN_PREFIX}{}", b.id), BUILTIN_VERSION, None)
                    }
                    Target::Own(i) => {
                        let d = &self.definitions[i];
                        (d.id.clone(), d.version, Some(i))
                    }
                };
                let (kind, key) = (kind.clone(), key.clone());
                (
                    r,
                    Chosen {
                        kind,
                        key,
                        symbol,
                        version,
                        own,
                    },
                )
            })
            .collect();
        all.sort_by_key(|c| c.0);
        all.into_iter().map(|c| c.1).collect()
    }
    pub(crate) fn own(&self, i: usize) -> &Definition {
        &self.definitions[i]
    }
    pub fn len(&self) -> (usize, usize) {
        (self.rules.len(), self.definitions.len())
    }
    /// Arrangement a rule for this key is made for. Used to lay out a preview. A symbol that fits more than one is shown in
    /// the `usual` one of the kind.
    pub(crate) fn meant(&self, kind: &str, key: &str, usual: Topology) -> Option<Topology> {
        let key = symbol::normal(Some(key));
        self.candidates(kind, &key)
            .first()
            .and_then(|(r, _)| match self.rules[*r].target {
                Target::Builtin(b) if b.fits.contains(&usual) => Some(usual),
                Target::Builtin(b) => b.fits.first().copied(),
                Target::Own(i) => Some(self.definitions[i].topology),
            })
    }
    /// Rules for a key in the order in which they are asked.
    fn candidates(&self, kind: &str, key: &str) -> Vec<(usize, &'static str)> {
        if key.is_empty() || symbol::fixed(kind) || symbol::clashes(kind, key) {
            return vec![];
        }
        let family = if key.ends_with("**") {
            Some(key.to_owned())
        } else {
            symbol::generic(key)
        };
        let of = |map: &Keyed, scope, key: &str| {
            map.get(&(scope, kind.to_owned(), key.to_owned())).copied()
        };
        let mut out = vec![];
        out.extend(of(&self.exact, Scope::Project, key).map(|r| (r, "project-exact")));
        out.extend(of(&self.exact, Scope::Standard, key).map(|r| (r, "standard-exact")));
        if let Some(k) = family {
            out.extend(of(&self.family, Scope::Project, &k).map(|r| (r, "project-family")));
            out.extend(of(&self.family, Scope::Standard, &k).map(|r| (r, "standard-family")));
        }
        out
    }
    /// The symbol of a component. None for records that are no part of their own: line ends, welds, supports and bolts.
    /// Order: project exact, standard exact, project family, standard family, then the built-in family. A key that the
    /// engine knows as a whole counts as a standard exact match.
    pub fn resolve(&self, c: &Component) -> Option<Resolution> {
        if c.kind.starts_with("END-CONNECTION-")
            || symbol::accessory(c)
            || c.kind == "WELD" && !c.ports.is_empty()
        {
            return None;
        }
        let key = symbol::normal(c.skey.as_deref());
        let own = symbol::builtin(c);
        let mut out = Resolution {
            line: c.line,
            kind: c.kind.clone(),
            key: c.skey.clone().unwrap_or_default(),
            symbol: format!("{BUILTIN_PREFIX}{}", own.symbol.id),
            version: BUILTIN_VERSION,
            rule: None,
            reason: match own.by {
                By::Kind => "builtin-kind",
                By::Exact => "builtin-exact",
                By::Family => "builtin-family",
                By::Text => "builtin-text",
                By::Shape => "builtin-shape",
                By::Nothing => "unresolved",
            },
            warnings: vec![],
            draw: Draw::Builtin(own.symbol),
        };
        if c.ports.is_empty() {
            out.warnings
                .push(Warning::of("symbol", c, format!("{} not drawn", c.kind)));
            return Some(out);
        }
        let shape = symbol::topology(c);
        for (r, reason) in self.candidates(&c.kind, &key) {
            if own.by == By::Exact && reason.ends_with("-family") {
                break;
            }
            let rule = &self.rules[r];
            let (fits, id, version, draw) = match rule.target {
                Target::Builtin(b) => (
                    shape.is_some_and(|s| b.fits.contains(&s)),
                    format!("{BUILTIN_PREFIX}{}", b.id),
                    BUILTIN_VERSION,
                    Draw::Builtin(b),
                ),
                Target::Own(i) => {
                    let d = &self.definitions[i];
                    let fits = shape == Some(d.topology);
                    (fits, d.id.clone(), d.version, Draw::Own(i))
                }
            };
            if fits {
                out.symbol = id;
                out.version = version;
                out.rule = Some(rule.id.clone());
                out.reason = reason;
                out.draw = draw;
                break;
            }
            // A straight symbol must not stand for a body that turns. Say so and ask the next one.
            out.warnings.push(Warning::of(
                "rule",
                c,
                format!(
                    "{} {} line {}: rule {} does not fit the ends of the part",
                    c.kind, out.key, c.line, rule.id
                ),
            ));
        }
        let check = |text: String, code| Warning::of(code, c, text);
        match out.draw {
            Draw::Builtin(b) if b.id == "unresolved" => out.warnings.push(unsupported(c)),
            Draw::Builtin(b) if b.id == "valve.unknown" => out
                .warnings
                .push(check(format!("VALVE {key} unverified"), "symbol")),
            Draw::Builtin(b) if b.id == "special" => out.warnings.push(check(
                format!("{} line {} generic symbol", out.key, c.line),
                "symbol",
            )),
            _ => {}
        }
        if own.by == By::Kind && symbol::clashes(&c.kind, &key) {
            out.warnings.push(check(
                format!(
                    "{} line {}: SKEY {key} belongs to another kind",
                    c.kind, c.line
                ),
                "symbol",
            ))
        }
        // The key and the text contradict each other, whatever symbol is drawn for it.
        if own.symbol.id == "valve.globe" && c.label().to_ascii_uppercase().contains("GATE") {
            out.warnings
                .push(check(format!("{key}: GLOBE / GATE text"), "mismatch"))
        }
        Some(out)
    }
    /// Read and check a set. All faults are returned together, up to a hundred.
    pub fn parse(text: &str) -> Result<Catalog, Vec<Fault>> {
        let mut r = Reader::default();
        let root = match serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) {
            Ok(v) => v,
            Err(e) => {
                r.fault("", "json", e.to_string());
                return Err(r.faults);
            }
        };
        let set = r.set(&root);
        match set {
            Some(c) if r.faults.is_empty() => Ok(Catalog {
                sha256: digest::sha256(text.as_bytes()),
                ..c
            }),
            _ => Err(r.faults),
        }
    }
}
/// Walks the JSON and notes every fault with its place. A value that is missing or of the wrong type is reported once.
#[derive(Default)]
struct Reader {
    faults: Vec<Fault>,
}
type Object = Map<String, Value>;
impl Reader {
    fn fault(&mut self, path: &str, code: &'static str, message: impl Into<String>) {
        if self.faults.len() < MAX_FAULTS {
            self.faults.push(Fault {
                path: path.into(),
                code,
                message: message.into(),
            })
        }
    }
    /// An object with no other members than these. A misspelt member would be ignored without a word otherwise.
    fn object<'a>(&mut self, v: &'a Value, path: &str, known: &[&str]) -> Option<&'a Object> {
        let Some(o) = v.as_object() else {
            self.fault(path, "type", "expected an object");
            return None;
        };
        for k in o.keys().filter(|k| !known.contains(&k.as_str())) {
            let name = k.replace('~', "~0").replace('/', "~1");
            self.fault(&format!("{path}/{name}"), "unknown", "unknown member")
        }
        Some(o)
    }
    fn member<'a>(&mut self, o: &'a Object, path: &str, name: &str) -> Option<&'a Value> {
        let v = o.get(name);
        if v.is_none() {
            self.fault(&format!("{path}/{name}"), "missing", "required")
        }
        v
    }
    fn list<'a>(
        &mut self,
        o: &'a Object,
        path: &str,
        name: &str,
        range: std::ops::RangeInclusive<usize>,
    ) -> &'a [Value] {
        let Some(v) = self.member(o, path, name) else {
            return &[];
        };
        let path = format!("{path}/{name}");
        let Some(a) = v.as_array() else {
            self.fault(&path, "type", "expected an array");
            return &[];
        };
        if !range.contains(&a.len()) {
            self.fault(
                &path,
                "count",
                format!(
                    "{} entries, {} to {} allowed",
                    a.len(),
                    range.start(),
                    range.end()
                ),
            );
            return &[];
        }
        a
    }
    fn text(&mut self, o: &Object, path: &str, name: &str) -> Option<String> {
        let v = self.member(o, path, name)?;
        let t = v.as_str().map(str::to_owned);
        if t.is_none() {
            self.fault(&format!("{path}/{name}"), "type", "expected a string")
        }
        t
    }
    /// Letters, digits, dot, dash and underline: ids go into the drawing and into reports.
    fn id(&mut self, o: &Object, path: &str, name: &str) -> Option<String> {
        let t = self.text(o, path, name)?;
        let ok = (1..=64).contains(&t.len())
            && t.bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c));
        if !ok {
            self.fault(
                &format!("{path}/{name}"),
                "id",
                "1 to 64 letters, digits, dots, dashes or underlines",
            );
            return None;
        }
        Some(t)
    }
    fn whole(&mut self, o: &Object, path: &str, name: &str, max: u64) -> Option<u64> {
        let v = self.member(o, path, name)?;
        let n = v.as_u64().filter(|n| (1..=max).contains(n));
        if n.is_none() {
            self.fault(
                &format!("{path}/{name}"),
                "number",
                format!("expected a whole number from 1 to {max}"),
            )
        }
        n
    }
    fn size(&mut self, v: &Value, path: &str, range: std::ops::RangeInclusive<f64>) -> Option<f64> {
        let n = v.as_f64().filter(|n| range.contains(n));
        if n.is_none() {
            self.fault(
                path,
                "number",
                format!(
                    "expected a number from {} to {}",
                    range.start(),
                    range.end()
                ),
            )
        }
        n
    }
    fn number(
        &mut self,
        o: &Object,
        path: &str,
        name: &str,
        range: std::ops::RangeInclusive<f64>,
    ) -> Option<f64> {
        let v = self.member(o, path, name)?;
        self.size(v, &format!("{path}/{name}"), range)
    }
    /// One of a few words; `first` is used when the member is absent and may be.
    fn word<T: Copy>(
        &mut self,
        o: &Object,
        path: &str,
        name: &str,
        words: &[(&str, T)],
        first: Option<T>,
    ) -> Option<T> {
        if let (None, Some(t)) = (o.get(name), first) {
            return Some(t);
        }
        let t = self.text(o, path, name)?;
        let hit = words.iter().find(|w| w.0 == t).map(|w| w.1);
        if hit.is_none() {
            let all: Vec<_> = words.iter().map(|w| w.0).collect();
            self.fault(
                &format!("{path}/{name}"),
                "value",
                format!("expected one of {}", all.join(", ")),
            )
        }
        hit
    }
    fn point(&mut self, v: &Value, path: &str) -> Option<[f64; 2]> {
        let Some([x, y]) = v.as_array().map(Vec::as_slice) else {
            self.fault(path, "type", "expected [x, y]");
            return None;
        };
        let x = self.size(x, &format!("{path}/0"), -REACH..=REACH);
        let y = self.size(y, &format!("{path}/1"), -REACH..=REACH);
        Some([x?, y?])
    }
    fn kind(&mut self, v: &Value, path: &str) -> Option<String> {
        let Some(t) = v.as_str() else {
            self.fault(path, "type", "expected a string");
            return None;
        };
        let ok = (1..=40).contains(&t.len())
            && t.bytes()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'-');
        if !ok {
            self.fault(path, "kind", "expected a PCF component name in capitals");
            return None;
        }
        if symbol::fixed(t) {
            self.fault(
                path,
                "kind_fixed",
                format!("{t} is drawn from its geometry and has no symbol to replace"),
            );
            return None;
        }
        Some(t.into())
    }
    fn set(&mut self, root: &Value) -> Option<Catalog> {
        let o = self.object(
            root,
            "",
            &[
                "schemaVersion",
                "setId",
                "revision",
                "baseVersion",
                "rules",
                "definitions",
            ],
        )?;
        // A newer format may mean anything by the same members: stop here.
        let version = self.member(o, "", "schemaVersion")?;
        if version.as_u64() != Some(SCHEMA_VERSION) {
            self.fault(
                "/schemaVersion",
                "schema_version",
                format!("this engine reads version {SCHEMA_VERSION}"),
            );
            return None;
        }
        let set_id = self.id(o, "", "setId");
        let revision = self.whole(o, "", "revision", (1 << 53) - 1);
        let base = self.id(o, "", "baseVersion");
        let mut definitions: Vec<Definition> = vec![];
        // Drawings with a fault of their own still count as present, so that one fault does not cause others.
        let mut broken: Vec<(String, u64)> = vec![];
        for (i, v) in self
            .list(o, "", "definitions", 0..=MAX_DEFINITIONS)
            .iter()
            .enumerate()
        {
            let path = format!("/definitions/{i}");
            match self.definition(v, &path) {
                Some(d) => {
                    if definitions
                        .iter()
                        .any(|e| (&e.id, e.version) == (&d.id, d.version))
                    {
                        self.fault(
                            &format!("{path}/id"),
                            "duplicate_id",
                            format!("{} version {} is defined twice", d.id, d.version),
                        )
                    }
                    definitions.push(d)
                }
                None => broken.extend(
                    v["id"]
                        .as_str()
                        .zip(v["version"].as_u64())
                        .map(|(t, n)| (t.to_owned(), n)),
                ),
            }
        }
        let mut out = Catalog {
            definitions,
            ..Default::default()
        };
        for (i, v) in self.list(o, "", "rules", 0..=MAX_RULES).iter().enumerate() {
            self.rule(v, &format!("/rules/{i}"), &mut out, &broken)
        }
        out.set_id = set_id?;
        out.revision = revision?;
        out.base = base?;
        Some(out)
    }
    fn rule(&mut self, v: &Value, path: &str, out: &mut Catalog, broken: &[(String, u64)]) {
        let Some(o) = self.object(
            v,
            path,
            &[
                "id",
                "scope",
                "kind",
                "match",
                "key",
                "symbolId",
                "symbolVersion",
            ],
        ) else {
            return;
        };
        let id = self.id(o, path, "id");
        if let Some(id) = &id {
            if out.rules.iter().any(|r| r.id == *id) {
                self.fault(
                    &format!("{path}/id"),
                    "duplicate_id",
                    format!("{id} is used twice"),
                )
            }
        }
        let scope = self.word(
            o,
            path,
            "scope",
            &[("project", Scope::Project), ("standard", Scope::Standard)],
            None,
        );
        let kind = self
            .member(o, path, "kind")
            .and_then(|v| self.kind(v, &format!("{path}/kind")));
        let family = self.word(
            o,
            path,
            "match",
            &[("exact", false), ("family", true)],
            None,
        );
        let key = self.text(o, path, "key").and_then(|t| {
            let t = symbol::normal(Some(&t));
            let at = format!("{path}/key");
            let plain = |t: &str| t.bytes().all(|c| c.is_ascii_alphanumeric());
            match family {
                Some(true)
                    if !(t.len() == 4
                        && t.get(..2).is_some_and(plain)
                        && t.get(2..) == Some("**")) =>
                {
                    self.fault(&at, "key", "a family is two characters and **, as VT**");
                    None
                }
                Some(false) if !((2..=8).contains(&t.len()) && plain(&t)) => {
                    self.fault(
                        &at,
                        "key",
                        "expected 2 to 8 letters or digits; use match family for VT**",
                    );
                    None
                }
                _ => Some(t),
            }
        });
        if let (Some(kind), Some(key)) = (&kind, &key) {
            if symbol::clashes(kind, key) {
                self.fault(
                    &format!("{path}/key"),
                    "key_conflict",
                    format!("{key} has another meaning and cannot stand for a {kind}"),
                )
            }
        }
        let symbol = self.text(o, path, "symbolId");
        let version = self.whole(o, path, "symbolVersion", u32::MAX as u64);
        let (Some(name), Some(version)) = (symbol, version) else {
            return;
        };
        let at = format!("{path}/symbolId");
        let target = if let Some(id) = name.strip_prefix(BUILTIN_PREFIX) {
            match symbol::named(id) {
                None => {
                    self.fault(&at, "symbol", format!("no built-in symbol {id}"));
                    return;
                }
                Some(b) if b.fits.is_empty() => {
                    self.fault(
                        &at,
                        "symbol_fixed",
                        format!("{id} is drawn from the geometry of its own kind"),
                    );
                    return;
                }
                Some(_) if version != BUILTIN_VERSION as u64 => {
                    self.fault(
                        &format!("{path}/symbolVersion"),
                        "symbol_version",
                        format!("built-in symbols have version {BUILTIN_VERSION}"),
                    );
                    return;
                }
                Some(b) => Target::Builtin(b),
            }
        } else {
            let hit = out
                .definitions
                .iter()
                .position(|d| d.id == name && d.version as u64 == version);
            let Some(d) = hit else {
                if broken.iter().any(|b| b.0 == name && b.1 == version) {
                    return;
                }
                if out.definitions.iter().any(|d| d.id == name)
                    || broken.iter().any(|b| b.0 == name)
                {
                    self.fault(
                        &format!("{path}/symbolVersion"),
                        "symbol_version",
                        format!("{name} has no version {version}"),
                    )
                } else {
                    self.fault(&at, "symbol", format!("no definition {name}"))
                }
                return;
            };
            if let Some(kind) = &kind {
                if !out.definitions[d].kinds.contains(kind) {
                    self.fault(
                        &at,
                        "symbol_kind",
                        format!("{name} is not made for a {kind}"),
                    );
                    return;
                }
            }
            Target::Own(d)
        };
        let (Some(id), Some(scope), Some(kind), Some(family), Some(key)) =
            (id, scope, kind, family, key)
        else {
            return;
        };
        let n = out.rules.len();
        let map = if family {
            &mut out.family
        } else {
            &mut out.exact
        };
        if let Some(first) = map.insert((scope, kind.clone(), key.clone()), n) {
            let other = &out.rules[first].id;
            let text = format!("rule {other} already answers for {kind} {key}");
            self.fault(&format!("{path}/key"), "duplicate_rule", text)
        }
        out.rules.push(Rule { id, target });
    }
    fn definition(&mut self, v: &Value, path: &str) -> Option<Definition> {
        let before = self.faults.len();
        let o = self.object(
            v,
            path,
            &[
                "id",
                "version",
                "kinds",
                "topology",
                "anchors",
                "direction",
                "shapes",
            ],
        )?;
        let id = self.id(o, path, "id");
        let version = self.whole(o, path, "version", u32::MAX as u64);
        let kinds: Vec<String> = self
            .list(o, path, "kinds", 1..=40)
            .iter()
            .enumerate()
            .filter_map(|(i, v)| self.kind(v, &format!("{path}/kinds/{i}")))
            .collect();
        let topology = self.word(
            o,
            path,
            "topology",
            &Topology::ALL.map(|t| (t.name(), t)),
            None,
        );
        let (axis, side) = self.direction(o, path);
        let anchors = topology.and_then(|t| self.anchors(o, path, t));
        let shapes: Vec<Shape> = self
            .list(o, path, "shapes", 1..=MAX_SHAPES)
            .iter()
            .enumerate()
            .filter_map(|(i, v)| self.shape(v, &format!("{path}/shapes/{i}")))
            .collect();
        let (topology, [arrive, leave, tee, spindle]) = (topology?, anchors?);
        // What the directions mean depends on the ends.
        let (axis, side) = (axis?, side?);
        let at = format!("{path}/direction");
        if axis != Axis::Ports && !matches!(topology, Topology::Inline | Topology::Angle)
            || axis == Axis::Bore && topology != Topology::Inline
        {
            self.fault(
                &format!("{at}/axis"),
                "direction",
                format!("not for a symbol with topology {}", topology.name()),
            )
        }
        if side != Side::None && topology != Topology::Inline {
            self.fault(
                &format!("{at}/side"),
                "direction",
                format!("not for a symbol with topology {}", topology.name()),
            )
        } else if (side == Side::Spindle) != spindle.is_some() {
            self.fault(
                &format!("{at}/side"),
                "direction",
                "side spindle and the spindle anchor belong together",
            )
        }
        for (i, _) in shapes.iter().enumerate().filter(|(_, s)| s.operator) {
            if spindle.is_none() {
                self.fault(
                    &format!("{path}/shapes/{i}/part"),
                    "anchor",
                    "an operator needs the spindle anchor",
                )
            }
        }
        let (id, version) = (id?, version?);
        (self.faults.len() == before).then(|| Definition {
            id,
            version: version as u32,
            topology,
            arrive: arrive.unwrap_or_default(),
            leave: leave.unwrap_or_default(),
            tee: tee.unwrap_or_default(),
            spindle,
            axis,
            side,
            shapes,
            kinds,
        })
    }
    fn direction(&mut self, o: &Object, path: &str) -> (Option<Axis>, Option<Side>) {
        let Some(v) = o.get("direction") else {
            return (Some(Axis::Ports), Some(Side::None));
        };
        let path = format!("{path}/direction");
        let Some(o) = self.object(v, &path, &["axis", "side"]) else {
            return (None, None);
        };
        let axis = self.word(
            o,
            &path,
            "axis",
            &[
                ("ports", Axis::Ports),
                ("flow", Axis::Flow),
                ("bore", Axis::Bore),
            ],
            Some(Axis::Ports),
        );
        let side = self.word(
            o,
            &path,
            "side",
            &[
                ("none", Side::None),
                ("up", Side::Up),
                ("spindle", Side::Spindle),
                ("flat", Side::Flat),
            ],
            Some(Side::None),
        );
        (axis, side)
    }
    /// The points where the line meets the symbol. Each topology has its own, and each has to lie on its axis, because
    /// the symbol is turned into the line by them.
    fn anchors(&mut self, o: &Object, path: &str, t: Topology) -> Option<[Option<[f64; 2]>; 4]> {
        const NAMES: [&str; 4] = ["arrive", "leave", "tee", "spindle"];
        let v = self.member(o, path, "anchors")?;
        let path = format!("{path}/anchors");
        let o = self.object(v, &path, &NAMES)?;
        let (needed, allowed): (&[&str], &[&str]) = match t {
            Topology::Inline => (&["arrive", "leave"], &["arrive", "leave", "spindle"]),
            Topology::Angle => (&["arrive", "leave"], &["arrive", "leave"]),
            Topology::Tee => (&["arrive", "leave", "tee"], &["arrive", "leave", "tee"]),
            Topology::End => (&["arrive"], &["arrive"]),
        };
        let before = self.faults.len();
        let points = NAMES.map(|name| {
            let at = format!("{path}/{name}");
            let Some(v) = o.get(name) else {
                if needed.contains(&name) {
                    self.fault(&at, "missing", "required")
                }
                return None;
            };
            if !allowed.contains(&name) {
                self.fault(
                    &at,
                    "anchor",
                    format!("a symbol with topology {} has none", t.name()),
                );
                return None;
            }
            self.point(v, &at)
        });
        if self.faults.len() > before {
            return None;
        }
        let [arrive, leave, tee, spindle] = points.map(|p| p.unwrap_or_default());
        let (on_x, on_y) = (|p: [f64; 2]| p[1] == 0., |p: [f64; 2]| p[0] == 0.);
        let mut wrong = |name: &str, text: &str| {
            self.fault(&format!("{path}/{name}"), "anchor", text);
        };
        if !on_x(arrive) {
            wrong("arrive", "has to lie on the x axis")
        }
        match t {
            Topology::Inline => {
                if !on_x(leave) {
                    wrong("leave", "has to lie on the x axis")
                } else if leave[0] - arrive[0] < 0.5 {
                    wrong("leave", "has to lie at least 0.5 mm behind arrive")
                }
                if points[3].is_some() && spindle[1] < 0.5 {
                    wrong("spindle", "has to lie at least 0.5 mm above the x axis")
                }
            }
            Topology::Angle | Topology::Tee => {
                if arrive[0] > -0.5 {
                    wrong("arrive", "has to lie at least 0.5 mm before the corner")
                }
                if t == Topology::Angle && !(on_y(leave) && leave[1] >= 0.5) {
                    wrong("leave", "has to lie at least 0.5 mm up the y axis")
                }
                if t == Topology::Tee && !(on_x(leave) && leave[0] >= 0.5) {
                    wrong("leave", "has to lie at least 0.5 mm behind the centre")
                }
                if t == Topology::Tee && !(on_y(tee) && tee[1] >= 0.5) {
                    wrong("tee", "has to lie at least 0.5 mm up the y axis")
                }
            }
            Topology::End => {}
        }
        Some(points)
    }
    fn shape(&mut self, v: &Value, path: &str) -> Option<Shape> {
        const COMMON: [&str; 3] = ["type", "part", "width"];
        #[derive(Clone, Copy, PartialEq)]
        enum Type {
            Polyline,
            Circle,
            Arc,
            Text,
        }
        let Some(o) = v.as_object() else {
            self.fault(path, "type", "expected an object");
            return None;
        };
        let t = self.word(
            o,
            path,
            "type",
            &[
                ("polyline", Type::Polyline),
                ("circle", Type::Circle),
                ("arc", Type::Arc),
                ("text", Type::Text),
            ],
            None,
        )?;
        let own: &[&str] = match t {
            Type::Polyline => &["points", "closed", "fill"],
            Type::Circle => &["centre", "radius", "fill"],
            Type::Arc => &["centre", "radius", "from", "to", "closed", "fill"],
            Type::Text => &["at", "height", "text", "fill"],
        };
        // A text has no line width.
        let common = if t == Type::Text {
            &COMMON[..2]
        } else {
            &COMMON[..]
        };
        self.object(v, path, &[common, own].concat())?;
        let operator = self.word(
            o,
            path,
            "part",
            &[("body", false), ("operator", true)],
            Some(false),
        );
        let width = match o.get("width") {
            Some(v) => self.size(v, &format!("{path}/width"), 0.05..=1.5),
            None => Some(0.35),
        };
        const FILLS: [(&str, Fill); 3] = [
            ("none", Fill::None),
            ("paper", Fill::Paper),
            ("ink", Fill::Ink),
        ];
        // Letters are always filled.
        let (fills, usual) = if t == Type::Text {
            (&FILLS[1..], Fill::Ink)
        } else {
            (&FILLS[..], Fill::None)
        };
        let fill = self.word(o, path, "fill", fills, Some(usual));
        let closed = match o.get("closed") {
            None => Some(false),
            Some(v) => {
                if v.as_bool().is_none() {
                    self.fault(&format!("{path}/closed"), "type", "expected true or false")
                }
                v.as_bool()
            }
        };
        let figure = match t {
            Type::Text => {
                let height = self.number(o, path, "height", 1.2..=5.);
                let at = self
                    .member(o, path, "at")
                    .and_then(|v| self.point(v, &format!("{path}/at")));
                let text = self.text(o, path, "text").filter(|t: &String| {
                    let ok = (1..=MAX_TEXT).contains(&t.len())
                        && t.bytes().all(|c| c.is_ascii_graphic());
                    if !ok {
                        self.fault(
                            &format!("{path}/text"),
                            "text",
                            format!("1 to {MAX_TEXT} printable ASCII characters"),
                        )
                    }
                    ok
                });
                Figure::Text {
                    at: at?,
                    height: height?,
                    text: text?,
                    paper: fill? == Fill::Paper,
                }
            }
            Type::Circle | Type::Arc => {
                let radius = self.number(o, path, "radius", 0.05..=REACH);
                let turn = (t == Type::Arc).then(|| {
                    [("from", -720.0..=720.), ("to", -720.0..=720.)]
                        .map(|(name, range)| self.number(o, path, name, range))
                });
                let centre = self
                    .member(o, path, "centre")
                    .and_then(|v| self.point(v, &format!("{path}/centre")));
                match turn {
                    None => Figure::Circle {
                        centre: centre?,
                        radius: radius?,
                        fill: fill?,
                    },
                    Some([from, to]) => {
                        let (from, to) = (from?, to?);
                        if from == to || (to - from).abs() > 360. {
                            self.fault(
                                &format!("{path}/to"),
                                "number",
                                "an arc turns by more than 0 and at most 360 degrees",
                            );
                            return None;
                        }
                        Figure::Path {
                            points: arc(centre?, radius?, from, to, closed?),
                            fill: fill?,
                        }
                    }
                }
            }
            Type::Polyline => {
                let list = self.list(o, path, "points", 2..=MAX_POINTS);
                let mut points: Vec<[f64; 2]> = list
                    .iter()
                    .enumerate()
                    .filter_map(|(i, v)| self.point(v, &format!("{path}/points/{i}")))
                    .collect();
                if points.is_empty() || points.len() != list.len() {
                    return None;
                }
                if points.iter().all(|p| *p == points[0]) {
                    self.fault(&format!("{path}/points"), "points", "all points are equal");
                    return None;
                }
                if closed? && points.last() != points.first() {
                    points.push(points[0])
                }
                Figure::Path {
                    points,
                    fill: fill?,
                }
            }
        };
        Some(Shape {
            figure,
            width: width?,
            operator: operator?,
        })
    }
}
/// An arc as a polyline no point of which is farther than 0.02 mm from it: the PDF writer knows no other curve.
pub(crate) fn arc(c: [f64; 2], r: f64, from: f64, to: f64, closed: bool) -> Vec<[f64; 2]> {
    let sweep = (to - from).to_radians();
    let step = 2. * (1. - (0.02 / r).min(0.5)).acos();
    let n = (sweep.abs() / step).ceil().max(2.) as usize;
    let mut out: Vec<[f64; 2]> = (0..=n)
        .map(|i| {
            let a = from.to_radians() + sweep * i as f64 / n as f64;
            [c[0] + r * a.cos(), c[1] + r * a.sin()]
        })
        .collect();
    if closed {
        out.push(out[0])
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn arcs_keep_their_tolerance() {
        for r in [0.05, 1., 25.] {
            let pts = arc([1., 2.], r, 0., 360., false);
            let far = pts.windows(2).map(|w| {
                let m = [(w[0][0] + w[1][0]) / 2. - 1., (w[0][1] + w[1][1]) / 2. - 2.];
                r - m[0].hypot(m[1])
            });
            for gap in far {
                assert!((-1e-9..=0.02 + 1e-9).contains(&gap), "{r} {gap}")
            }
            assert!(pts.len() < 200);
        }
    }
    #[test]
    fn faults_are_limited() {
        let rules = vec!["0"; 500].join(",");
        let text = format!(
            "{{\"schemaVersion\":1,\"setId\":\"a\",\"revision\":1,\"baseVersion\":\"b\",\"rules\":[{rules}],\"definitions\":[]}}"
        );
        assert_eq!(Catalog::parse(&text).unwrap_err().len(), MAX_FAULTS);
    }
}
