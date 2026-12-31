# IsoFlow Core

Rust PCF inspection and multi-sheet ISO review renderer. No JVM, network service or third-party crate is required.

~~~sh
cargo test --offline
cargo run --offline -- tests/markupflow.pcf
cargo build --release --offline
cargo run --release --offline -- tests/poc654.pcf target/review.svg target/review.json
cargo run --release --offline --example audit -- ../examples > target/audit.tsv
~~~

The iso executable takes one UTF-8 PCF path. Parse failures return a nonzero exit code. Topology warnings go to stderr and must be reviewed before layout. Supply a second argument ending in .svg to create an A3 isometric review sheet. Check diagnostics before using a drawing. A third argument names a JSON report: the engine version, the sheet files, and one entry per diagnostic with a stable `code` (connection, bore, flow, state, mismatch, symbol, loop, accessory, placement, note), the PCF line and the part. `note` entries repeat pipeline attributes named `REVIEW-NOTE…`: a caller uses them to print what it could not write to the PCF. Callers should word diagnostics from `code` and `item`; `message` is for logs.

- parse retains independent pipelines, PCF attributes, ports, SKEY and centre points. Coordinates must be MM and nominal bore INCH.
- graph::build groups coincident ports within 0.001 mm and matching bore per pipeline. External terminals and olet hosts are separate links. Crossings are not implicit connections.
- symbol::resolve handles collision cases from MarkupFlow #1635. Catalogue means deferred lookup, not a validated symbol.
- tests/markupflow.pcf is synthetic output from MarkupFlow PcfWriter (9f1ec647), with VTFL for the gate valve and two external terminations. It contains no project records.

The parser targets MarkupFlow writer records, not arbitrary ISOGEN dialects. Open ends and ambiguous hosts require review. No Java runtime is used by the CLI.


The renderer puts a line on as few A3 sheets as stay readable: at most 20 cuts and 15 material rows each, fewer when labels would cover each other. Runs are partitioned at graph joints. Sheet references Mxx point to the adjacent sheet. The CLI writes the first SVG at the requested path and additional sheets with -02, -03 suffixes. Use an empty output directory to avoid stale pages. The MATERIALS appendix is skipped. Costing, complete SKEY coverage and collision-free annotation placement are outside this review build. Keep real project files and rendered reports local.


## Sheet layout and audit
Drawings are not to scale. Fittings, flanges, valves, text and line widths have one fixed size on paper, whatever the bore or the length of the line: an elbow is two legs of 5.2 mm with a small rounded corner. Only pipes stretch, so that a short one stays visible beside a long one. Closed loops are closed by adjusting the pipes; `loop` is reported when one becomes too short to read. Coordinates, dimension values and cut lengths are always those of the PCF. The view is turned by quarters until pipes hide each other least; a pipe that passes behind another is broken.

Every label has many candidate places; the cheapest combination without covering text, symbols or pipes is searched. Remaining conflicts and unresolved symbols require human review. Independently positioned components may appear on separate sheets without a match line.

Run cargo run --release --example compare from this directory with the PCFs in ../examples to produce output/p0/after/result.tsv and a tab-delimited SVG stream in pages.dat. The batch checks component counts and nonfinite geometry. Sheet warnings, especially unrendered items, are not fabrication approvals.

## Conventions taken from issued ISOGEN sheets
- Flanges, gaskets and couplings are dimensioned together with their pipe. Turns, branch outlets, valves and a weld between two pipes divide a dimension. Values are whole millimetres.
- Every cut carries its mark `<n>` on the pipe and in the cut list. Marks run on through all sheets.
- Line ends carry their coordinates, and the reference of the line or equipment they meet. Elevations are written once where the line changes level.
- A run that follows no plant axis is boxed with a hatch and its legs are dimensioned. A nearly horizontal run gets its slope instead.
- `MATERIAL-LIST EXCLUDE` parts are drawn but not listed. `STATUS DOTTED...` parts are broken lines, and `UNDIMENSIONED` ones carry no dimension.
- Item numbers are written in small boxes, with F, G and B before flanges, gaskets and bolts. A bolted joint has one arrow for all three.
- Dimensions stand off along a plant axis with extension lines. The bore is written once per size.
- The material list is grouped: pipe, fittings, flanges, gaskets and bolts, valves and in-line items.
- A name on more than three supports is a type: written once with `(TYP.)`.
- There is no weight column and no dimension to building columns, unlike the reference sheets: the PCF has neither.
