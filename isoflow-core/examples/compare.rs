use isoflow_core::{parse, render};
use std::{
    fs,
    io::{BufWriter, Write},
};
fn main() -> std::io::Result<()> {
    let mut files = fs::read_dir("../examples")?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pcf")))
        .collect::<Vec<_>>();
    files.sort();
    fs::create_dir_all("output/p0/after")?;
    let mut out = BufWriter::new(fs::File::create("output/p0/after/pages.dat")?);
    let mut report = BufWriter::new(fs::File::create("output/p0/after/result.tsv")?);
    for f in files {
        let data = fs::read_to_string(&f)?;
        let lines = parse(&data).unwrap();
        assert_eq!(lines.len(), 1);
        let name = f.file_name().unwrap().to_string_lossy();
        match render::render_pages(&lines[0]) {
            Ok(pages) => {
                let mut w = 0;
                let mut conflict = 0;
                let mut drawn = 0;
                let mut msgs = std::collections::BTreeSet::new();
                for d in &pages {
                    if d.svg.contains("NaN") || d.svg.contains("Infinity") {
                        panic!("invalid {name}")
                    }
                    drawn += d.svg.matches("<g id='record-").count();
                    writeln!(out, "{name}\t{}", d.svg.replace('\n', " "))?;
                    w += d.warnings.len();
                    conflict += d.conflicts;
                    for msg in &d.warnings {
                        msgs.insert(msg.clone());
                    }
                }
                let expected = lines[0]
                    .components
                    .iter()
                    .filter(|c| {
                        !c.ports.is_empty()
                            && c.kind != "WELD"
                            && !c.kind.starts_with("END-CONNECTION-")
                    })
                    .count();
                assert_eq!(drawn, expected, "{name}");
                writeln!(
                    report,
                    "{name}\t{}\t{w}\t{conflict}\t{drawn}\t{}",
                    pages.len(),
                    msgs.into_iter().collect::<Vec<_>>().join(" | ")
                )?;
            }
            Err(e) => writeln!(report, "{name}\t0\t{e}")?,
        }
    }
    Ok(())
}
