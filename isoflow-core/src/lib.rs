//! MarkupFlow PCF subset. Positions in mm, nominal bore in inches.
pub mod digest;
pub mod graph;
pub mod symbol;
pub mod symbol_catalog;
pub mod symbol_io;
pub type Point = [f64; 3];
/// A drawing diagnostic. `code` and `item` are for callers that show it in their own words; `message` is for logs
/// and the sheet. Derefs to the message.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Warning {
    pub code: &'static str,
    /// PCF line of the component, 0 when the diagnostic concerns the whole sheet.
    pub line: usize,
    pub item: String,
    pub message: String,
}
impl Warning {
    pub fn of(code: &'static str, c: &Component, message: String) -> Self {
        Warning {
            code,
            line: c.line,
            item: c.label().to_owned(),
            message,
        }
    }
    pub fn sheet(code: &'static str, message: String) -> Self {
        Warning {
            code,
            line: 0,
            item: String::new(),
            message,
        }
    }
}
impl std::ops::Deref for Warning {
    type Target = str;
    fn deref(&self) -> &str {
        &self.message
    }
}
impl std::borrow::Borrow<str> for Warning {
    fn borrow(&self) -> &str {
        &self.message
    }
}
impl std::fmt::Display for Warning {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}
#[derive(Debug, Default)]
pub struct Pipeline {
    pub reference: String,
    pub attributes: Vec<(String, String)>,
    pub components: Vec<Component>,
}
#[derive(Debug, Default)]
pub struct Component {
    pub kind: String,
    pub skey: Option<String>,
    pub ports: Vec<Port>,
    pub centre: Option<Point>,
    /// Bore written at the centre. At an outlet this is the header, which the outlet has no port for.
    pub centre_bore: Option<f64>,
    pub location: Option<Port>,
    pub attributes: Vec<(String, String)>,
    pub line: usize,
}
impl Component {
    fn attribute(&self, k: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|a| a.0 == k)
            .map(|a| a.1.as_str())
    }
    /// What a reader calls this part.
    pub fn label(&self) -> &str {
        self.attribute("ITEM-DESCRIPTION")
            .filter(|t| !t.is_empty())
            .unwrap_or(&self.kind)
    }
    /// `MATERIAL-LIST EXCLUDE` parts are drawn and dimensioned but supplied elsewhere: never count them.
    pub fn in_materials(&self) -> bool {
        self.attribute("MATERIAL-LIST") != Some("EXCLUDE")
    }
    /// Parts of an adjoining line, shown broken for reference.
    pub fn dotted(&self) -> bool {
        self.attribute("STATUS")
            .is_some_and(|v| v.starts_with("DOTTED"))
    }
    pub fn undimensioned(&self) -> bool {
        self.attribute("STATUS")
            .is_some_and(|v| v.ends_with("UNDIMENSIONED"))
    }
}
#[derive(Debug)]
pub struct Port {
    pub role: String,
    pub point: Point,
    pub bore: f64,
}

fn number(s: Option<&str>, line: usize) -> Result<f64, String> {
    s.and_then(|v| v.parse::<f64>().ok())
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("line {line}: missing or invalid number"))
}

pub fn parse(input: &str) -> Result<Vec<Pipeline>, String> {
    let mut materials = false;
    let mut lines: Vec<Pipeline> = Vec::new();
    let (mut mm, mut inch) = (false, false);
    for (idx, raw) in input.trim_start_matches('\u{feff}').lines().enumerate() {
        let n = idx + 1;
        let s = raw.trim();
        if s.is_empty() {
            continue;
        }
        let (k, v) = s.split_once(char::is_whitespace).unwrap_or((s, ""));
        let v = v.trim();
        if !raw.starts_with(char::is_whitespace) && k == "MATERIALS" {
            materials = true;
            continue;
        }
        if materials {
            if !raw.starts_with(char::is_whitespace) && k == "PIPELINE-REFERENCE" {
                materials = false
            } else {
                continue;
            }
        }
        if !raw.starts_with(char::is_whitespace) {
            match k {
                "UNITS-CO-ORDS" if v == "MM" => mm = true,
                "UNITS-BORE" if v == "INCH" => inch = true,
                "UNITS-CO-ORDS" | "UNITS-BORE" => {
                    return Err(format!("line {n}: unsupported {k} {v}"))
                }
                "PIPELINE-REFERENCE" => {
                    if v.is_empty() {
                        return Err(format!("line {n}: empty reference"));
                    }
                    lines.push(Pipeline {
                        reference: v.into(),
                        ..Default::default()
                    })
                }
                "ISOGEN-FILES" | "UNITS-WEIGHT" | "UNITS-BOLT-DIA" | "UNITS-BOLT-LENGTH" => {}
                _ => lines
                    .last_mut()
                    .ok_or_else(|| format!("line {n}: expected pipeline"))?
                    .components
                    .push(Component {
                        kind: k.into(),
                        line: n,
                        ..Default::default()
                    }),
            }
            continue;
        }
        let p = lines
            .last_mut()
            .ok_or_else(|| format!("line {n}: orphan attribute"))?;
        let Some(c) = p.components.last_mut() else {
            p.attributes.push((k.into(), v.into()));
            continue;
        };
        match k {
            "END-POINT" | "BRANCH1-POINT" | "BRANCH2-POINT" | "CO-ORDS" | "CENTRE-POINT" => {
                let mut a = v.split_whitespace();
                let point = [
                    number(a.next(), n)?,
                    number(a.next(), n)?,
                    number(a.next(), n)?,
                ];
                if k == "CENTRE-POINT" {
                    c.centre = Some(point);
                    c.centre_bore = a.next().and_then(|v| v.parse().ok()).filter(|b| *b > 0.);
                    continue;
                }
                let field = a.next();
                // A location is not a physical nozzle. Zero means unspecified only for CO-ORDS.
                let bore = if k == "CO-ORDS" && field.is_none() {
                    0.0
                } else {
                    number(field, n)?
                };
                if bore < 0.0 || (bore == 0.0 && k != "CO-ORDS") {
                    return Err(format!("line {n}: invalid bore"));
                }
                let port = Port {
                    role: k.into(),
                    point,
                    bore,
                };
                if k == "CO-ORDS" {
                    c.location = Some(port)
                } else {
                    c.ports.push(port)
                }
            }
            "SKEY" => c.skey = Some(v.into()),
            _ => c.attributes.push((k.into(), v.into())),
        }
    }
    if !mm || !inch || lines.is_empty() {
        return Err("expected MM coordinates, INCH bore and PIPELINE-REFERENCE".into());
    }
    for p in &lines {
        if p.components.is_empty() {
            return Err(format!("empty pipeline {}", p.reference));
        }
        for c in &p.components {
            let ends = c.ports.iter().filter(|a| a.role == "END-POINT").count();
            let invalid = match c.kind.as_str() {
                "TEE" | "CROSS" => {
                    ends != 2
                        || c.centre.is_none()
                        || !c.ports.iter().any(|a| a.role == "BRANCH1-POINT")
                        || (c.kind == "CROSS" && !c.ports.iter().any(|a| a.role == "BRANCH2-POINT"))
                }
                "PIPE" | "FLANGE" | "GASKET" | "REDUCER-CONCENTRIC" | "REDUCER-ECCENTRIC" => {
                    ends != 2
                }
                "ELBOW" | "BEND" => ends != 2 || c.centre.is_none(),
                "VALVE" => ends == 0,
                "END-CONNECTION-PIPELINE" | "END-CONNECTION-EQUIPMENT" | "SUPPORT" => {
                    c.location.is_none()
                }
                _ => false,
            };
            if invalid {
                return Err(format!("line {}: incomplete {}", c.line, c.kind));
            }
        }
    }
    Ok(lines)
}
pub mod render;
