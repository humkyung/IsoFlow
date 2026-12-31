//! MarkupFlow PCF subset. Positions in mm, nominal bore in inches.
pub mod graph;
pub mod symbol;
pub type Point = [f64; 3];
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
    pub location: Option<Port>,
    pub attributes: Vec<(String, String)>,
    pub line: usize,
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
