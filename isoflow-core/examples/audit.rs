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
    // Thousands of independent files: share them among threads, but leave the machine usable.
    let workers = std::thread::available_parallelism().map_or(1, |n| (n.get() / 2).max(1));
    let size = files.len().div_ceil(workers).max(1);
    let rows: Vec<_> = std::thread::scope(|scope| {
        let jobs: Vec<_> = files
            .chunks(size)
            .map(|part| scope.spawn(move || part.iter().map(|f| check(f)).collect::<Vec<_>>()))
            .collect();
        jobs.into_iter().flat_map(|j| j.join().unwrap()).collect()
    });
    for (path, status, details) in rows {
        *counts.entry(status).or_insert(0usize) += 1;
        writeln!(report, "{path}\t{status}\t{details}")?;
    }
    eprintln!("{counts:?}");
    Ok(())
}
fn check(f: &std::path::Path) -> (String, &'static str, String) {
    let result = fs::read(f)
        .map_err(|e| e.to_string())
        .and_then(|data| String::from_utf8(data).map_err(|_| "encoding".to_string()))
        .and_then(|text| parse(&text));
    let (status, details) = match result {
        Err(e) => ("parse-error", e),
        Ok(lines) if lines.len() != 1 => ("multiple", lines.len().to_string()),
        Ok(lines) => match render::render_pages(&lines[0]) {
            Err(e) => ("layout-error", e),
            Ok(d) if d.iter().any(|p| p.svg.contains("NaN")) => ("invalid-geometry", String::new()),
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
    (f.display().to_string(), status, details)
}
