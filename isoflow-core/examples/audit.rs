use isoflow_core::{parse, render};
use std::{
    collections::BTreeMap,
    env, fs,
    io::{self, Write},
};
fn main() -> io::Result<()> {
    let dir = env::args_os()
        .nth(1)
        .expect("usage: audit examples-directory");
    let mut counts = BTreeMap::new();
    let mut files = fs::read_dir(dir)?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pcf")))
        .collect::<Vec<_>>();
    files.sort();
    let mut report = io::BufWriter::new(io::stdout().lock());
    writeln!(report, "file\tstatus\tdetails")?;
    for f in files {
        let path = f.display();
        let data = fs::read(&f)?;
        let result = std::str::from_utf8(&data)
            .map_err(|_| "encoding".to_string())
            .and_then(parse);
        let (status, details) = match result {
            Err(e) => ("parse-error", e),
            Ok(lines) if lines.len() != 1 => ("multiple", lines.len().to_string()),
            Ok(lines) => match render::render_pages(&lines[0]) {
                Err(e) => ("layout-error", e),
                Ok(d) if d.iter().any(|p| p.svg.contains("NaN")) => {
                    ("invalid-geometry", String::new())
                }
                Ok(d) if d.iter().any(|p| !p.warnings.is_empty()) => (
                    "review",
                    d.iter()
                        .flat_map(|p| p.warnings.iter().cloned())
                        .collect::<Vec<_>>()
                        .join(" | "),
                ),
                Ok(_) => ("rendered", String::new()),
            },
        };
        *counts.entry(status).or_insert(0usize) += 1;
        writeln!(report, "{path}\t{status}\t{details}")?;
    }
    eprintln!("{counts:?}");
    Ok(())
}
