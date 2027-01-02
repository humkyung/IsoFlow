# IsoFlow Core

Rust PCF inspection and multi-sheet ISO review renderer. No JVM or network service is required. The only third-party crate is serde_json, which reads symbol sets; run `cargo fetch` once before building with `--offline`.

~~~sh
cargo test --offline
cargo run --offline -- tests/markupflow.pcf
cargo build --release --offline
cargo run --release --offline -- tests/poc654.pcf target/review.svg target/review.json
cargo run --release --offline --example audit -- ../examples > target/audit.tsv
~~~

The iso executable takes one UTF-8 PCF path. Parse failures return a nonzero exit code. Topology warnings go to stderr and must be reviewed before layout. Supply a second argument ending in .svg to create an A3 isometric review sheet. Check diagnostics before using a drawing. A third argument names a JSON report: the engine version, the sheet files, and one entry per diagnostic with a stable `code` (connection, bore, reducer, flow, state, mismatch, symbol, rule, loop, accessory, placement, note), the PCF line and the part. `note` entries repeat pipeline attributes named `REVIEW-NOTE…`: a caller uses them to print what it could not write to the PCF. Callers should word diagnostics from `code` and `item`; `message` is for logs.

The title strip repeats pipeline attributes: `PIPING-SPEC`, `PID-NO` (number of the P&ID the line is taken from), `PROJECT-IDENTIFIER` and `REVISION`. A missing one prints `-`. `NOMINAL BORE` is not read from an attribute: it lists the sizes of the pipe in the whole line, largest first, and `+2` stands for two more that did not fit.

- parse retains independent pipelines, PCF attributes, ports, SKEY and centre points. Coordinates must be MM and nominal bore INCH.
- graph::build groups coincident ports within 0.001 mm and matching bore per pipeline. External terminals and olet hosts are separate links. Crossings are not implicit connections.
- symbol_catalog::Catalog decides which symbol a part gets, for the printed check, previews and sheets alike. symbol::builtin holds the answer without a symbol set, including the collision cases of MarkupFlow #1635.
- tests/markupflow.pcf is synthetic output from MarkupFlow PcfWriter (9f1ec647), with VTFL for the gate valve and two external terminations. It contains no project records.

The parser targets MarkupFlow writer records, not arbitrary ISOGEN dialects. Open ends and ambiguous hosts require review. No Java runtime is used by the CLI.


The renderer puts a line on as few A3 sheets as stay readable: at most 20 cuts and 15 material rows each, fewer when labels would cover each other. A branch of up to eight parts stays on one sheet. Runs are partitioned at graph joints. Sheet references Mxx point to the adjacent sheet. The CLI writes the first SVG at the requested path and additional sheets with -02, -03 suffixes. Use an empty output directory to avoid stale pages. The MATERIALS appendix is skipped. Costing, complete SKEY coverage and collision-free annotation placement are outside this review build. Keep real project files and rendered reports local.


## Symbol sets
A project can give its own symbols to SKEYs without touching the PCF (MarkupFlow #1693). The set is one JSON file:

~~~sh
iso line.pcf drawing.svg report.json --symbols set.json
iso --check-symbols set.json
iso --preview symbol.svg --kind VALVE --key VTFL --symbols set.json
iso --list-symbols --symbols set.json
~~~

`schema/iso-symbol-set-v1.json` describes the file and `schema/example.json` is a complete one. The reader checks more than a schema can say, such as rules that contradict each other. `schema/iso-symbol-set-cases.json` holds valid and invalid sets with the faults they give, for other programs that check a set before the engine does.

**Rules.** A rule names a PCF component kind and a key, and the symbol for it: `builtin:<name>` for one of the engine, or the id of a definition in the set. Names and the parts they fit are listed in `src/symbol.rs`. Within one kind the first match decides:

1. exact key of the project, 2. exact key of the standard, 3. key family of the project (`VT**`), 4. key family of the standard, 5. the built-in symbols.

- Kind and key belong together: a rule for `VALVE` says nothing about an `INSTRUMENT` with the same key.
- `EXBW`, `EXFL`, `TROF` and `TOSO` mean different parts on different kinds. A rule may use them only on a kind that owns them, and a family never covers them.
- Pipe, bends, crosses, olets, flanges, gaskets, lap joints and everything that only carries notes keep their symbols, because their geometry decides cuts, welds and bolts.
- A symbol made for another arrangement of ends is not used: a straight valve symbol does not stand for an angle valve. The part keeps its built-in symbol and the sheet reports `rule`.
- A key nobody knows is reported with its record number and drawn as `?`, never as some valve.

**Definitions.** A symbol is a list of polylines, circles, arcs and short texts in millimetres on paper, at the size it has on the sheet. x runs from `arrive` to `leave`, y to the side named by `direction.side`. Free SVG is not accepted. Letters may be white (`fill` `paper`) for a dark shape under them.

| `topology` | Ends | Anchors |
|---|---|---|
| `inline` | two in line | `arrive`, `leave` on the x axis; `spindle` for an operator |
| `angle` | two with a corner | `arrive` on the x axis, `leave` on the y axis, corner at the origin |
| `tee` | two in line and a branch | `arrive`, `leave`, `tee` on the y axis, centre at the origin |
| `end` | one | `arrive` |

`direction.axis` is `ports` (as the PCF lists them), `flow` (turned by `FLOW 2`; without `FLOW` the symbol is red and the sheet reports it) or `bore` (from the larger end). `direction.side` is `up`, `spindle`, `flat`, or `none` for a symbol that must never be mirrored. Shapes of `part` `operator` follow `SPINDLE-DIRECTION`. A symbol with more than one end keeps its size and is joined to the pipe by lines; it shrinks only when its ends are closer than it is long. Angles and tees are drawn along the projected legs.

Only the symbol is replaced. Dimensions, cut lengths, welds and material rows stay as they are, and labels keep clear of the area the symbol covers.

**Results.** `--check-symbols` prints `{"ok":…,"engine":…,"symbols":{…},"faults":[{"path":"/rules/3/key","code":"duplicate_rule","message":…}]}` and returns a nonzero exit code when there are faults. A set with faults draws nothing at all; the engine does not fall back to the built-in symbols. The report names the set in `symbols` (null without one): `setId`, `revision`, `baseVersion` and `sha256`, the digest of the file as the engine read it. A caller compares the digest with its own to be sure that the sheet was drawn with the set it meant. The report also gives one entry per part in `resolutions`: sheet, line, kind, key, `ruleId`, `symbolId`, `symbolVersion` and `reason` (`project-exact`, `standard-exact`, `project-family`, `standard-family`, `builtin-…` or `unresolved`). `line` is the record number of the PCF, as in the `record-<line>` groups of the SVG.

**Preview.** `--preview` draws one kind and key on a made-up pipe in the six directions of the plant, with the code of the sheet. Every row after the first turns one thing, which the label under each cell names: `FLOW 2`, the ends of a reducer (`2 x 4`), the branch or corner, and the spindle or flat side for a symbol that looks to it.

**Choosing.** `--list-symbols` prints what a person can choose from, so that a program with a list on the screen does not keep one of its own: `symbols` holds every symbol with its `version`, the ends it `fits` (`inline`, `angle`, `tee`, `end`; empty for a symbol that no rule may name), the `kinds` a drawing of the set is made for and an `icon`, a small SVG drawn with the code of the sheet; for a built-in symbol also `drawings`, the symbol as definitions of a set, one for every arrangement of ends it is used with, so that a person can go on from it instead of starting with nothing, and `varies`, true where the built-in symbol looks at more of a part than a definition can (the state of a blind, the letters of a gauge, the sizes of a reducer, the top of the sheet), so that a drawing keeps one of its looks; `known` holds the kinds whose symbol can be changed with the keys the engine knows and the symbol it draws for them without a set (tees and reducers are there for programs that let people draw: no other built-in symbol makes sense for them; `key` null: for a key it does not know; `family`: the family whose rule would change this key too); `ends` holds the letters that spell an end connection. A family answers only for a key that ends with one of them. With `--symbols` the drawings of that set are in the list as well.

**Symbol files.** `--import-symbols` reads the records 501 and 502 of an ISOGEN symbol file in ASCII, or those among the records of an IDF, and prints them as drawings of a set; `--export-symbols` writes the symbols that the rules of a set choose as ASCII. Nothing else changes: a PCF is read as before.

~~~sh
iso --import-symbols standard.asc --unit 100
iso --export-symbols set.json --lossy
~~~

The layout was taken from open samples, since no public description was at hand. What they do not explain is refused with its place and never drawn as a line.

| Record | Columns | Content |
|---|---|---|
| 501 | 6, 12, 17 | key of its own, base key, operator symbol. In an IDF the three stand between commas, `NONE` for none |
| 501 | numbers that end in 29, 37, 45, 53 | scale in percent, orientation, flow arrow, dimension |
| 502 | four triplets that end in 30, 54, 78, 103 | action, x, y; 0 for an unused one |

- Actions: 1 move, 2 line, 3 branch, 6 spindle. The first point is `arrive`, the last one `leave`. y points up. A line that begins with `!` is a comment.
- Orientation: 0 alike from both ends, 1 follows the flow, 2 from the larger end, 3 one leg that every end of an angle or a three-way part repeats.
- The operator (`01SP` …) is drawn to the right and stands on the spindle point. Caps are drawn from the closed end to the weld. An eccentric reducer has its small end towards the flat side.
- `VT` is the family `VT**`; `PL`, which is a key by itself, stays `PL`. A key of its own takes the kind of its base key.
- The unit differs from file to file. `usualUnit` is the one that makes the symbols about as large as those of the engine; a file written here says its own in a comment.

An item of the answer has its `key`, the `kinds` the engine knows for it (empty: a person has to say what it is), `drawings` for every arrangement of ends it can stand for, each with its `notes`, and `problems` with `code`, `severity` (`note`, `loss`, `error`), `line`, `column` and `slot` (1 to 4, the triplet). With an `error` there are no drawings. Closed lines get paper under them unless that would hide what was drawn before.

The export tells for every rule what the file cannot hold: letters, filled shapes, shapes that hide others, the top of the sheet. Such symbols are `written` only with `--lossy`; keys of more than four letters, two kinds with the same key and angles with different legs never are. The text is read again before it is printed, and a symbol that does not come back the same is left out as `mismatch`.

The `drawings` are not kept anywhere: `src/trace.rs` lets the code of the sheet draw the symbol on a made-up part and writes down what it puts on paper. A test compares both in every direction of a preview.

## Sheet layout and audit
Drawings are not to scale. Fittings, flanges, valves, text and line widths have one fixed size on paper, whatever the bore or the length of the line: an elbow is two legs of 5.2 mm with a small rounded corner. Only pipes stretch, so that a short one stays visible beside a long one. Closed loops are closed by adjusting the pipes; `loop` is reported when one becomes too short to read. Coordinates, dimension values and cut lengths are always those of the PCF. The view is turned by quarters until pipes hide each other least; a pipe that passes behind another is broken.

Every label has many candidate places; the cheapest combination without covering text, symbols or pipes is searched. Remaining conflicts and unresolved symbols require human review. Independently positioned components may appear on separate sheets without a match line.

Run cargo run --release --example compare from this directory with the PCFs in ../examples to produce output/p0/after/result.tsv and a tab-delimited SVG stream in pages.dat. The batch checks component counts and nonfinite geometry. Sheet warnings, especially unrendered items, are not fabrication approvals.

## Comparing with issued drawings
~~~sh
cargo build --release --offline --bin iso
python tools/compare_issued.py ../examples/IDF > target/issued.txt
python tools/measure.py ../examples/PCF
~~~

`compare_issued.py` takes pairs of `<name>.idf` and `<name>.i01` (MicroStation V7) from one folder, draws each line from its IDF and compares cut lengths, dimensions, material rows, elevations and slopes with the issued sheet. `measure.py` reports time and peak memory, first runs and warm runs apart. Both print counts for the release criteria; the folder and the results stay out of the repository. Rules found this way are kept by `tests/strings.rs` and `tests/instruments.rs`, with made-up values.

## Conventions taken from issued ISOGEN sheets
- A straight run is dimensioned between turns, branches, the centres of welded valves, free ends and the point where an adjoining line begins. Values are whole millimetres.
- What lies inside that length gets a second string nearer the pipe: faces of bolted joints, supports, the larger end of an eccentric reducer, and the cut between two pipes. What is left behind the last support is not written, since the overall length gives it. A flanged valve divides the outer string at its centre and shows its length in the inner one.
- Concentric reducers, couplings, check valves and thin plates between flanges are passed. An angle valve is measured by itself. Control, motor and solenoid valves come as instruments and are measured like valves. An eccentric reducer counts with its length along the pipe. A branch that follows no plant axis gets the two legs of its box even without a pipe, since nothing else says how the tee is turned. A gasket without dimension counts for nothing, so the parts add up to the overall length.
- An angle valve is two triangles that meet in its corner, whatever type it was exported as. A gauge goes on from the end of its pipe and carries the function letters of its tag. An orifice is a box with two lines across the flow. An operator follows `SPINDLE-DIRECTION`.
- Two cuts in line have no example in the issued sheets: writing both cuts and the overall length is our choice.
- Every cut carries its mark `<n>` on the pipe and in the cut list. Marks run on through all sheets.
- Line ends carry their coordinates, and the reference of the line or equipment they meet. When the adjoining part is shown, the reference stands where our line ends, once. Elevations are written once where the line changes level.
- A run that follows no plant axis is boxed with a hatch and its legs are dimensioned. A nearly horizontal run gets its slope instead, taken over the whole run because rounded coordinates make that of one short pipe useless.
- `MATERIAL-LIST EXCLUDE` parts are drawn but not listed. `STATUS DOTTED...` parts are broken lines, and `UNDIMENSIONED` ones carry no dimension.
- Item numbers are written in small boxes, with F, G and B before flanges, gaskets and bolts. A bolted joint has one arrow for all three.
- Dimensions stand off along a plant axis with extension lines. The bore is written once per size.
- The material list is grouped: pipe, fittings, flanges, gaskets and bolts, valves and in-line items. The size of an outlet names its header first (`12 x 2`). An instrument carries its `TAG`.
- A name on more than three supports is a type: written once with `(TYP.)`.
- There is no weight column and no dimension to building columns, unlike the reference sheets: the PCF has neither.
