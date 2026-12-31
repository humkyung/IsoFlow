use isoflow_core::{
    graph, parse,
    symbol::{self, Symbol},
};
use std::{env, fs, process::ExitCode};
fn run() -> Result<(), String> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if !(1..=2).contains(&args.len()) {
        return Err("usage: iso <line.pcf> [drawing.svg]".into());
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
            fs::write(file, drawing.svg).map_err(|e| e.to_string())?;
            for warning in drawing.warnings {
                eprintln!("Drawing {}: {warning}", i + 1);
            }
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
                g.warnings.push(format!(
                    "line {}: check {} SKEY {} and branch geometry",
                    c.line, c.kind, key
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
