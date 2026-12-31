# IsoFlow Core

Rust PCF inspection and multi-sheet ISO review renderer. No JVM, network service or third-party crate is required.

~~~sh
cargo test --offline
cargo run --offline -- tests/markupflow.pcf
cargo build --release --offline
cargo run --release --offline -- tests/poc654.pcf target/review.svg
cargo run --release --offline --example audit -- ../examples > target/audit.tsv
~~~

The iso executable takes one UTF-8 PCF path. Parse failures return a nonzero exit code. Topology warnings go to stderr and must be reviewed before layout. Supply a second argument ending in .svg to create an A3 isometric review sheet. Check diagnostics before using a drawing.

- parse retains independent pipelines, PCF attributes, ports, SKEY and centre points. Coordinates must be MM and nominal bore INCH.
- graph::build groups coincident ports within 0.001 mm and matching bore per pipeline. External terminals and olet hosts are separate links. Crossings are not implicit connections.
- symbol::resolve handles collision cases from MarkupFlow #1635. Catalogue means deferred lookup, not a validated symbol.
- tests/markupflow.pcf is synthetic output from MarkupFlow PcfWriter (9f1ec647), with VTFL for the gate valve and two external terminations. It contains no project records.

The parser targets MarkupFlow writer records, not arbitrary ISOGEN dialects. Open ends and ambiguous hosts require review. No Java runtime is used by the CLI.


The renderer fits a graph to one sheet, retaining port positions, centre-based lengths and projected bend arcs. Tables are limited to 7 material groups, 6 cuts and 3 terminals. Runs are partitioned at graph joints. Sheet references Mxx point to the adjacent sheet. The CLI writes the first SVG at the requested path and additional sheets with -02, -03 suffixes. Use an empty output directory to avoid stale pages. The MATERIALS appendix is skipped. Costing, complete SKEY coverage and collision-free annotation placement are outside this review build. Keep real project files and rendered reports local.


## Sheet layout and audit
Display spans are logarithmic for pipes, with separate minimum lengths for fittings. Coordinates, dimension values and cut lengths are computed in source space. Closed loops fall back to proportional coordinates. Annotations use clearance and crossing penalties. Remaining conflicts and unresolved symbols require human review. Independently positioned components may appear on separate sheets without a match line.

Run cargo run --release --example compare from this directory with the PCFs in ../examples to produce output/p0/after/result.tsv and a tab-delimited SVG stream in pages.dat. The batch checks component counts and nonfinite geometry. Sheet warnings, especially unrendered items, are not fabrication approvals.
