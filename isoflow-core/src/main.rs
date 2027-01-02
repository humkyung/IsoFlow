use isoflow_core::{
    graph, parse, render, symbol,
    symbol_catalog::{Catalog, Fault, Resolution},
    symbol_io, Warning,
};
use std::{env, ffi::OsString, fmt::Write, fs, path::Path, process::ExitCode};

const USAGE: &str = "usage: iso <line.pcf> [drawing.svg [report.json]] [--symbols set.json]
       iso --preview <drawing.svg> [report.json] --kind VALVE --key VTFL [--symbols set.json]
       iso --check-symbols <set.json>
       iso --list-symbols [--symbols set.json]
       iso --import-symbols <file> [--format ascii|idf] [--unit 100]
       iso --export-symbols <set.json> [--lossy]";
const ENGINE: &str = concat!("isoflow-core ", env!("CARGO_PKG_VERSION"));
/// JSON string.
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
fn list<T>(items: &[T], f: impl Fn(&T) -> String) -> String {
    format!("[{}]", items.iter().map(f).collect::<Vec<_>>().join(","))
}
#[derive(Default)]
struct Options {
    files: Vec<OsString>,
    symbols: Option<OsString>,
    check: Option<OsString>,
    import: Option<OsString>,
    export: Option<OsString>,
    read: symbol_io::Options,
    lossy: bool,
    preview: bool,
    list: bool,
    kind: Option<String>,
    key: Option<String>,
}
fn options() -> Result<Options, String> {
    let mut out = Options::default();
    let mut args = env::args_os().skip(1);
    while let Some(a) = args.next() {
        let name = a.to_string_lossy().into_owned();
        if !name.starts_with("--") {
            out.files.push(a);
            continue;
        }
        if name == "--preview" {
            out.preview = true;
            continue;
        }
        if name == "--list-symbols" {
            out.list = true;
            continue;
        }
        if name == "--lossy" {
            out.lossy = true;
            continue;
        }
        let value = args
            .next()
            .ok_or_else(|| format!("{name} needs a value\n{USAGE}"))?;
        let word = || value.to_string_lossy().into_owned();
        match name.as_str() {
            "--symbols" => out.symbols = Some(value),
            "--check-symbols" => out.check = Some(value),
            "--import-symbols" => out.import = Some(value),
            "--export-symbols" => out.export = Some(value),
            "--format" => {
                let f = symbol_io::Format::named(&word());
                out.read.format = Some(f.ok_or_else(|| format!("unknown format\n{USAGE}"))?)
            }
            "--unit" => {
                let n = word().parse().ok().filter(|n| (0.001..=1e6).contains(n));
                out.read.unit = Some(n.ok_or("--unit needs a number of units per millimetre")?)
            }
            "--kind" => out.kind = Some(word()),
            "--key" => out.key = Some(word()),
            _ => return Err(format!("unknown option {name}\n{USAGE}")),
        }
    }
    Ok(out)
}
fn load(path: &OsString) -> Result<Result<Catalog, Vec<Fault>>, String> {
    let name = Path::new(path).display();
    let text = fs::read_to_string(path).map_err(|e| format!("{name}: {e}"))?;
    Ok(Catalog::parse(&text))
}
/// The set that was read, null without one.
fn head(c: &Catalog) -> String {
    if c.set_id.is_empty() {
        return "null".into();
    }
    format!(
        "{{\"setId\":{},\"revision\":{},\"baseVersion\":{},\"sha256\":{}}}",
        json(&c.set_id),
        c.revision,
        json(&c.base),
        json(&c.sha256)
    )
}
fn choice(sheet: usize, r: &Resolution) -> String {
    format!(
        "{{\"sheet\":{sheet},\"line\":{},\"kind\":{},\"key\":{},\"ruleId\":{},\"symbolId\":{},\"symbolVersion\":{},\"reason\":{}}}",
        r.line,
        json(&r.kind),
        json(&r.key),
        r.rule.as_deref().map_or("null".into(), json),
        json(&r.symbol),
        r.version,
        json(r.reason)
    )
}
fn note(sheet: usize, w: &Warning) -> String {
    format!(
        "{{\"sheet\":{sheet},\"code\":{},\"line\":{},\"item\":{},\"message\":{}}}",
        json(w.code),
        w.line,
        json(&w.item),
        json(&w.message)
    )
}
/// Write the sheets and, if asked for, the report. The first sheet has the given name, the others a number.
fn save(
    drawings: &[render::Drawing],
    line: &str,
    catalog: &Catalog,
    out: &OsString,
    report: Option<&OsString>,
) -> Result<(), String> {
    let path = Path::new(out);
    if path.extension() != Some(std::ffi::OsStr::new("svg")) {
        return Err("output extension must be .svg".into());
    }
    let (mut sheets, mut notes, mut symbols) = (vec![], vec![], vec![]);
    for (i, drawing) in drawings.iter().enumerate() {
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
        fs::write(&file, &drawing.svg).map_err(|e| e.to_string())?;
        for w in &drawing.warnings {
            notes.push(note(i + 1, w));
            eprintln!("Drawing {}: {w}", i + 1);
        }
        symbols.extend(drawing.symbols.iter().map(|r| choice(i + 1, r)))
    }
    if let Some(report) = report {
        let text = format!(
            "{{\"engine\":{},\"line\":{},\"sheets\":[{}],\"warnings\":[{}],\"symbols\":{},\"resolutions\":[{}]}}\n",
            json(ENGINE),
            json(line),
            sheets.join(","),
            notes.join(","),
            head(catalog),
            symbols.join(",")
        );
        fs::write(report, text).map_err(|e| e.to_string())?;
    }
    Ok(())
}
/// What a person can choose from, for a program that lets them.
fn palette(catalog: &Catalog) -> Result<String, String> {
    let p = render::palette(catalog)?;
    Ok(format!(
        "{{\"engine\":{},\"set\":{},\"ends\":{},\"symbols\":{},\"known\":{}}}",
        json(ENGINE),
        head(catalog),
        list(&symbol::ENDS, |e| json(e)),
        list(&p.symbols, |s| {
            format!(
            "{{\"id\":{},\"version\":{},\"fits\":{},\"kinds\":{},\"icon\":{},\"drawings\":{},\"varies\":{}}}",
            json(&s.symbol),
            s.version,
            list(&s.fits, |t| json(t.name())),
            list(&s.kinds, |k| json(k)),
            json(&s.icon),
            list(&s.drawings, |d| d.to_string()),
            s.varies
        )
        }),
        list(&p.known, |k| format!(
            "{{\"kind\":{},\"key\":{},\"family\":{},\"fits\":{},\"symbolId\":{}}}",
            json(k.kind),
            k.key.map_or("null".into(), json),
            k.family.as_deref().map_or("null".into(), json),
            json(k.fits.name()),
            json(&k.symbol)
        ))
    ))
}
/// A JSON object with the name of this engine in front.
fn signed(v: serde_json::Value) -> String {
    format!("{{\"engine\":{},{}", json(ENGINE), &v.to_string()[1..])
}
fn run() -> Result<(), String> {
    let o = options()?;
    let alone = |own: &Option<OsString>| {
        let others = [&o.check, &o.import, &o.export, &o.symbols];
        let n = others.iter().filter(|f| f.is_some()).count();
        let free =
            o.files.is_empty() && !o.preview && !o.list && o.kind.is_none() && o.key.is_none();
        own.is_some() && n == 1 && free
    };
    if let Some(path) = &o.import {
        if !alone(&o.import) || o.lossy {
            return Err(USAGE.into());
        }
        let name = Path::new(path).display();
        let bytes = fs::read(path).map_err(|e| format!("{name}: {e}"))?;
        println!("{}", signed(symbol_io::import(&bytes, o.read)));
        return Ok(());
    }
    if o.read.format.is_some() || o.read.unit.is_some() {
        return Err(USAGE.into());
    }
    if let Some(path) = &o.export {
        if !alone(&o.export) {
            return Err(USAGE.into());
        }
        let name = Path::new(path).display();
        let text = fs::read_to_string(path).map_err(|e| format!("{name}: {e}"))?;
        let out = symbol_io::export(&text, o.lossy).map_err(|faults| {
            let all: Vec<_> = faults.iter().map(Fault::to_string).collect();
            format!("{name}: {}", all.join("\n"))
        })?;
        println!("{}", signed(out));
        return Ok(());
    }
    if o.lossy {
        return Err(USAGE.into());
    }
    if let Some(path) = &o.check {
        if !o.files.is_empty() || o.symbols.is_some() || o.preview || o.list {
            return Err(USAGE.into());
        }
        let set = load(path)?;
        let (ok, faults) = match &set {
            Ok(_) => (true, &[][..]),
            Err(f) => (false, &f[..]),
        };
        println!(
            "{{\"ok\":{ok},\"engine\":{},\"symbols\":{},\"faults\":{}}}",
            json(ENGINE),
            set.as_ref().map_or("null".into(), head),
            list(faults, |f| format!(
                "{{\"path\":{},\"code\":{},\"message\":{}}}",
                json(&f.path),
                json(f.code),
                json(&f.message)
            ))
        );
        return if ok {
            Ok(())
        } else {
            Err(format!("{} faults", faults.len()))
        };
    }
    // A set that cannot be used stops everything: a sheet with other symbols than asked for would look right.
    let catalog = match &o.symbols {
        None => Catalog::default(),
        Some(path) => load(path)?.map_err(|faults| {
            let all: Vec<_> = faults.iter().map(Fault::to_string).collect();
            format!("{}: {}", Path::new(path).display(), all.join("\n"))
        })?,
    };
    if o.list {
        if !o.files.is_empty() || o.preview || o.kind.is_some() || o.key.is_some() {
            return Err(USAGE.into());
        }
        println!("{}", palette(&catalog)?);
        return Ok(());
    }
    if o.preview {
        let (Some(kind), Some(key), 1..=2) = (&o.kind, &o.key, o.files.len()) else {
            return Err(USAGE.into());
        };
        let kind = kind.trim().to_ascii_uppercase();
        let drawing = render::preview(&kind, key.trim(), &catalog)?;
        return save(&[drawing], "", &catalog, &o.files[0], o.files.get(1));
    }
    if !(1..=3).contains(&o.files.len()) || o.kind.is_some() || o.key.is_some() {
        return Err(USAGE.into());
    }
    let input = fs::read_to_string(&o.files[0]).map_err(|e| e.to_string())?;
    let lines = parse(&input)?;
    if let Some(out) = o.files.get(1) {
        if lines.len() != 1 {
            return Err("SVG requires one pipeline".into());
        }
        let drawings = render::render_pages_with_catalog(&lines[0], &catalog)?;
        save(
            &drawings,
            &lines[0].reference,
            &catalog,
            out,
            o.files.get(2),
        )?;
    }
    for p in lines {
        let mut g = graph::build(&p);
        for c in &p.components {
            g.warnings
                .extend(catalog.resolve(c).into_iter().flat_map(|r| r.warnings))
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
