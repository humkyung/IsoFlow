//! Lines of a symbol file, before anything is made of them. A record 501 names a symbol and says how it is used, the
//! records 502 behind it hold four triplets each: what the pen does, x and y.
use super::{Place, Problem, Severity::Error};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Ascii,
    Idf,
}
impl Format {
    pub fn name(self) -> &'static str {
        match self {
            Format::Ascii => "ascii",
            Format::Idf => "idf",
        }
    }
    pub fn named(s: &str) -> Option<Self> {
        [Format::Ascii, Format::Idf]
            .into_iter()
            .find(|f| f.name() == s)
    }
}
/// One triplet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Step {
    pub action: i64,
    pub x: f64,
    pub y: f64,
    pub at: Place,
}
#[derive(Debug, Default)]
pub(crate) struct Symbol {
    pub line: usize,
    /// Key of its own. Empty when the symbol is for the key in `base`.
    pub new: String,
    /// The key that tells what kind of part it is.
    pub base: String,
    /// The symbol that stands on its spindle point.
    pub spindle: String,
    /// Percent.
    pub scale: f64,
    /// 0 alike from both ends, 1 follows the flow, 2 from the larger end, 3 one leg or one end.
    pub orientation: i64,
    /// Flow arrow and dimension flags. A set has no place for them.
    pub flags: [i64; 2],
    pub steps: Vec<Step>,
    pub problems: Vec<Problem>,
}
#[derive(Debug)]
pub(crate) struct File {
    pub format: Format,
    pub symbols: Vec<Symbol>,
    pub problems: Vec<Problem>,
    /// Records that are no symbols. An IDF holds a whole pipeline.
    pub skipped: usize,
    /// Units for a millimetre, if a comment of this program says so.
    pub unit: Option<f64>,
}
/// Comment with which this program tells its unit.
pub(crate) const UNIT_NOTE: &str = "! units per mm:";
/// Keys stand in columns 6, 12 and 17; the numbers of both records are written against the right of these columns. Two of
/// them are met one column further right in some files.
const KEYS: [(usize, usize); 3] = [(5, 10), (11, 15), (16, 20)];
const HEAD: [usize; 11] = [29, 37, 45, 53, 61, 69, 77, 85, 93, 101, 109];
const SLOTS: [usize; 13] = [14, 22, 30, 38, 46, 54, 63, 70, 78, 86, 94, 103, 111];
/// More problems than this in one place help nobody.
const MAX_PROBLEMS: usize = 100;

fn kind_of(line: &[u8]) -> Option<u16> {
    let word = |b: &[u8]| std::str::from_utf8(b).ok()?.trim().parse().ok();
    let n = word(line.get(..4.min(line.len()))?)?;
    // 5010 would be another record.
    (matches!(n, 501 | 502)
        && !line
            .get(4)
            .is_some_and(|c| !(c.is_ascii_whitespace() || *c == b',')))
    .then_some(n)
}
/// Words of the line put into the fields that end at these columns. A word across two fields would be read as two wrong
/// numbers by a program that only cuts.
fn fields<'a>(
    line: &'a str,
    from: usize,
    ends: &[usize],
    place: impl Fn(usize) -> Place,
) -> Result<Vec<Option<(usize, &'a str)>>, Problem> {
    let mut out = vec![None; ends.len()];
    let bytes = line.as_bytes();
    let mut i = from;
    while i < bytes.len() {
        if bytes[i].is_ascii_whitespace() {
            i += 1;
            continue;
        }
        let start = i;
        while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
            i += 1
        }
        let word = &line[start..i];
        let wrong = || Problem::new("column", Error, place(start), word);
        let n = ends.iter().position(|e| i <= *e).ok_or_else(wrong)?;
        let left = if n == 0 { from } else { ends[n - 1] };
        if start < left || out[n].is_some() {
            return Err(wrong());
        }
        out[n] = Some((start, word));
    }
    Ok(out)
}
fn number(word: &str) -> Option<f64> {
    // `nan` and `inf` would be numbers to the library.
    let plain = word
        .bytes()
        .all(|c| c.is_ascii_digit() || b"+-.eE".contains(&c));
    word.parse::<f64>()
        .ok()
        .filter(|v| plain && v.is_finite() && v.abs() < 1e9)
}
fn head(line: &str, no: usize, format: Format) -> Symbol {
    let place = |column| Place {
        line: no,
        column: column + 1,
        slot: 0,
    };
    let mut s = Symbol {
        line: no,
        scale: 100.,
        ..Default::default()
    };
    let cut = |(a, b): (usize, usize)| line.get(a..b.min(line.len())).unwrap_or("").trim();
    let names: Vec<String> = match format {
        Format::Ascii => KEYS.iter().map(|k| cut(*k).to_ascii_uppercase()).collect(),
        // The IDF puts the same three words between commas.
        Format::Idf => cut((5, 21))
            .split(',')
            .map(|k| k.trim().to_ascii_uppercase())
            .map(|k| if k == "NONE" { String::new() } else { k })
            .collect(),
    };
    let name = |i: usize| names.get(i).cloned().unwrap_or_default();
    (s.new, s.base, s.spindle) = (name(0), name(1), name(2));
    for (name, k) in [&s.new, &s.base, &s.spindle].into_iter().zip(KEYS) {
        if !name.bytes().all(|c| c.is_ascii_alphanumeric()) {
            s.problems
                .push(Problem::new("key", Error, place(k.0), name.clone()))
        }
    }
    if s.new.is_empty() && s.base.is_empty() {
        s.problems.push(Problem::new("key", Error, place(5), ""))
    }
    match fields(line, 21, &HEAD, place) {
        Err(p) => s.problems.push(p),
        Ok(words) => {
            let mut read = |i: usize| {
                let (column, word) = words[i]?;
                let n = number(word);
                if n.is_none() {
                    s.problems
                        .push(Problem::new("number", Error, place(column), word))
                }
                n.map(|n| (n, column, word))
            };
            let [scale, orientation, flow, dimension] = [0, 1, 2, 3].map(&mut read);
            if let Some((n, column, word)) = scale {
                if n > 0. {
                    s.scale = n
                } else {
                    s.problems
                        .push(Problem::new("number", Error, place(column), word))
                }
            }
            s.orientation = orientation.map_or(0, |v| v.0 as i64);
            s.flags = [flow, dimension].map(|v| v.map_or(0, |v| v.0 as i64));
        }
    }
    s
}
/// Triplets of one 502. An empty slot is skipped, half a one is an error.
fn body(line: &str, no: usize, s: &mut Symbol) {
    let place = |column: usize| Place {
        line: no,
        column: column + 1,
        slot: SLOTS[..12]
            .iter()
            .position(|e| column < *e)
            .map_or(0, |i| i / 3 + 1),
    };
    let words = match fields(line, 5, &SLOTS, place) {
        Ok(w) => w,
        Err(p) => return s.problems.push(p),
    };
    for slot in words[..12].chunks(3) {
        let mut values = [None; 3];
        let mut bad = false;
        for (v, word) in values.iter_mut().zip(slot) {
            if let Some((column, word)) = word {
                *v = number(word);
                if v.is_none() {
                    bad = true;
                    s.problems
                        .push(Problem::new("number", Error, place(*column), *word))
                }
            }
        }
        if bad {
            continue;
        }
        let Some((column, word)) = slot.iter().flatten().next() else {
            continue;
        };
        match values {
            [None | Some(0.), x, y] if x.unwrap_or(0.) == 0. && y.unwrap_or(0.) == 0. => {}
            [Some(a), Some(x), Some(y)] if a.fract() == 0. && a != 0. => s.steps.push(Step {
                action: a as i64,
                x,
                y,
                at: place(*column),
            }),
            _ => s
                .problems
                .push(Problem::new("slot", Error, place(*column), *word)),
        }
    }
}
/// Read the lines. Only records of symbols have to be plain ASCII: notes in an IDF come in every code page.
pub(crate) fn read(bytes: &[u8], format: Option<Format>) -> File {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let lines: Vec<&[u8]> = bytes
        .split(|c| *c == b'\n')
        .map(|l| l.trim_ascii_end())
        .collect();
    let plain = |l: &[u8]| l.is_empty() || l.starts_with(b"!");
    let other = lines
        .iter()
        .filter(|l| !plain(l) && kind_of(l).is_none())
        .count();
    let format = format.unwrap_or_else(|| {
        let commas = lines.iter().any(|l| {
            kind_of(l) == Some(501) && l.get(5..21.min(l.len())).is_some_and(|k| k.contains(&b','))
        });
        let symbols = lines.iter().filter(|l| kind_of(l).is_some()).count();
        if commas || other > symbols {
            Format::Idf
        } else {
            Format::Ascii
        }
    });
    let mut out = File {
        format,
        symbols: vec![],
        problems: vec![],
        skipped: 0,
        unit: None,
    };
    // Whether the records 502 that follow belong to a symbol that was switched off by a comment.
    let mut off = false;
    for (i, line) in lines.iter().enumerate() {
        let no = i + 1;
        if line.is_empty() {
            continue;
        }
        if line.starts_with(b"!") {
            let text = String::from_utf8_lossy(line);
            if let Some(n) = text.strip_prefix(UNIT_NOTE) {
                out.unit = number(n.trim()).filter(|n| *n > 0.)
            }
            off |= kind_of(text.trim_start_matches(['!', ' ']).as_bytes()) == Some(501);
            continue;
        }
        let at = |column: usize| Place {
            line: no,
            column: column + 1,
            slot: 0,
        };
        let Some(kind) = kind_of(line) else {
            if format == Format::Idf {
                out.skipped += 1
            } else {
                let text: String = String::from_utf8_lossy(line).chars().take(20).collect();
                out.problems
                    .push(Problem::new("record", Error, at(0), text))
            }
            continue;
        };
        // A tab is one column here and up to eight in an editor.
        let odd = line.iter().position(|c| !(b' '..=b'~').contains(c));
        let text = std::str::from_utf8(line).ok().filter(|_| odd.is_none());
        if kind == 501 {
            off = false;
            out.symbols.push(match text {
                Some(t) => head(t, no, format),
                None => Symbol {
                    line: no,
                    scale: 100.,
                    problems: vec![Problem::new("encoding", Error, at(odd.unwrap_or(0)), "")],
                    ..Default::default()
                },
            });
            continue;
        }
        if off {
            continue;
        }
        let Some(s) = out.symbols.last_mut() else {
            out.problems.push(Problem::new("orphan", Error, at(0), ""));
            continue;
        };
        match text {
            Some(t) => body(t, no, s),
            None => s
                .problems
                .push(Problem::new("encoding", Error, at(odd.unwrap_or(0)), "")),
        }
    }
    out.problems.truncate(MAX_PROBLEMS);
    for s in &mut out.symbols {
        s.problems.truncate(MAX_PROBLEMS)
    }
    out
}
