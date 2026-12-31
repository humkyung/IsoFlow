use isoflow_core::{
    graph, parse,
    symbol::{self, Symbol},
};
use std::{env, fmt::Write, fs, process::ExitCode};
/// JSON string. Written by hand to keep the crate free of dependencies.
fn json(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => write!(out, "\\u{:04x}", c as u32).unwrap(),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
fn run() -> Result<(), String> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if !(1..=3).contains(&args.len()) {
        return Err("usage: iso <line.pcf> [drawing.svg [report.json]]".into());
    }
    let input = fs::read_to_string(&args[0]).map_err(|e| e.to_string())?;
    let lines = parse(&input)?;
    if let Some(out) = args.get(1) {
        if lines.len() != 1 {
            return Err("SVG requires one pipeline".into());
        }
        let drawings = isoflow_core::render::render_pages(&lines[0])?;
        if std::path::Path::new(out).extension() != Some(std::ffi::OsStr::new("svg")) {
            return Err("output extension must be .svg".into());
        }
        let path = std::path::Path::new(out);
        let (mut sheets, mut notes) = (vec![], vec![]);
        for (i, drawing) in drawings.into_iter().enumerate() {
            let file = if i == 0 {
                path.to_path_buf()
            } else {
                path.with_file_name(format!(
                    "{}-{:02}.svg",
                    path.file_stem().unwrap().to_string_lossy(),
                    i + 1
                ))
            };
            sheets.push(format!(
                "{{\"file\":{},\"conflicts\":{}}}",
                json(&file.file_name().unwrap().to_string_lossy()),
                drawing.conflicts
            ));
            fs::write(&file, drawing.svg).map_err(|e| e.to_string())?;
            for w in drawing.warnings {
                notes.push(format!(
                    "{{\"sheet\":{},\"code\":{},\"line\":{},\"item\":{},\"message\":{}}}",
                    i + 1,
                    json(w.code),
                    w.line,
                    json(&w.item),
                    json(&w.message)
                ));
                eprintln!("Drawing {}: {w}", i + 1);
            }
        }
        if let Some(report) = args.get(2) {
            let text = format!(
                "{{\"engine\":{},\"line\":{},\"sheets\":[{}],\"warnings\":[{}]}}\n",
                json(concat!("isoflow-core ", env!("CARGO_PKG_VERSION"))),
                json(&lines[0].reference),
                sheets.join(","),
                notes.join(",")
            );
            fs::write(report, text).map_err(|e| e.to_string())?;
        }
    }
    for p in lines {
        let mut g = graph::build(&p);
        for c in &p.components {
            let Some(key) = &c.skey else { continue };
            let s = symbol::resolve(&c.kind, key);
            if s == Symbol::Unresolved
                || (s == Symbol::TeedEccentricReducer
                    && !c.ports.iter().any(|a| a.role == "BRANCH1-POINT"))
            {
                g.warnings.push(isoflow_core::Warning::of(
                    "symbol",
                    c,
                    format!(
                        "line {}: check {} SKEY {} and branch geometry",
                        c.line, c.kind, key
                    ),
                ));
            }
        }
        let open = g.joints.iter().filter(|j| j.len() == 1).count() - g.terminals.len();
        println!(
            "{} records={} joints={} external={} open={} warnings={}",
            p.reference,
            p.components.len(),
            g.joints.len(),
            g.terminals.len(),
            open,
            g.warnings.len()
        );
        for w in g.warnings {
            eprintln!("{}: {w}", p.reference)
        }
    }
    Ok(())
}
fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
