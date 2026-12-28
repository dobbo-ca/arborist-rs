# Parity with gositter

The runtime follows tree-sitter v0.25.10, the C library in py-tree-sitter 0.25.2. The oracles are
gositter v0.2.0 (7a27b30), a pure-Go port of the tree-sitter v0.25.0 runtime, patched to v0.25.10
behaviour (below), and the C runtime:

1. **The C goldens.** `testdata/regress/<dir>/` holds 1,628 cases in 35 grammars: a source file and
   `<file>.dump.gz`, the dump the C runtime gave for it (gositter `oracle dump-c`; commonlisp, dm, elixir, erlang, fortran, solidity, vbnet, objc, ocaml, ocaml_interface, powershell, r, scala, sql and swift: the `py-oracle` stage below). The others are copied from
   gositter `testdata/regress` and committed gzipped; CI unzips them before the tests run, so arborist-rs
   needs no gzip code. 11 goldens (c-sharp, julia, lua, ruby, tsx) differ from gositter's: tree-sitter
   v0.25.10 recovers from their errors in another way, and these are C 0.25.10 dumps. The dump format is gositter's `internal/treedump`, ported in `treedump/`.
2. **The Go dump tool** (plan Task 12): a pure-Go `gsdump`, built with `CGO_ENABLED=0` inside a copy of the
   gositter v0.2.0 module, writes dumps, LOG lines, stall counts and quoted kind names for the regress
   inputs and their mutants; the Rust `gsdump` must write the same bytes. A difference is a bug in the
   port, never in the oracle.

`parity/go/tree-sitter-0.25.10.patch` is applied to the copied module before the build (the gositter
repository does not change). It ports the upstream commits that change a tree, a log line or a count:
`02625fc9` (ignore empty external tokens that are extra), `3ad1c7d4` (error recovery loops) and
`d7d0d9fe` (no alias on the `end` subtree). The other changes between v0.25.0 and v0.25.10 are in code
that arborist does not have (queries, changed ranges, `goto_previous_sibling`, `symbol_for_name`,
wasm) or change nothing that can be seen.

## The parity stages (plan Task 12)

`parity/go/gsdump/main.go` (Go) and `examples/gsdump.rs` (Rust) have the same commands: `list`, `dump`,
`log`, `stall`, `kinds`, and in Go only `gen`. `ci/Dockerfile` runs them in four stages:

| Stage | What it does |
|---|---|
| `go-oracle` | builds the Go `gsdump` as `cmd/gsdump` in a copy of the gositter v0.2.0 module (`CGO_ENABLED=0`; module checked against `parity/go/go.sum`), with `parity/go/tree-sitter-0.25.10.patch` applied |
| `go-run` | the Go dumps of the 1,289 regress inputs must equal the C goldens; then `gsdump gen` writes 16 mutants of each input (8 truncations, 4 line deletions, 2 line swaps, a stray `(` and `{`; seed 1) |
| `parity` | `ci/parity.sh`, both tools on amd64: trees of the regress inputs and all mutants, LOG lines (inputs up to 16 KiB), stall counts (up to 8 KiB), quoted kind names; `diff -r` per dir |
| `py-oracle` | `parity/py/tsdump.py`, the treedump format over py-tree-sitter (the C runtime, with the wheels in `parity/py/requirements.txt`, "C" locale): it must equal the C goldens of go, json and python; then its elixir (0.3.5), erlang and r (tree-sitter-language-pack 0.11.0), objc (3.0.2), ocaml and ocaml_interface (0.26.0), powershell (0.26.4), scala (v0.26.15), sql (0.3.11) swift (0.7.4), commonlisp (0.4.1), dm (0.25.4), fortran (0.6.0), solidity (1.2.13) and vbnet (vb-dotnet 0.3.0) dumps are the goldens of those dirs, which `ci` checks against the committed ones and the gen job uploads (`regress/`). gositter v0.2.0 has scala v0.26.0 and none of the others, so `go-run`, `parity`, the table oracle and the lex oracle skip all fifteen |
| `parity-arm64` | `ci/parity.sh` on an arm64 runner, the aarch64 Rust tool and the arm64 Go tool, both native: trees of the regress inputs and every 10th mutant |

`gsdump bench` and `parity/bench.sh` time both tools in the `bench` stage (`.github/workflows/bench.yml`, on
dispatch): best of 5 runs of 20 parses per file, one row per grammar and one for `json_2000`. The table is
in the run summary; the spec gate (Rust at most 1.10x of Go) is printed, not enforced.

A dir that the Rust `gsdump list` does not have yet is printed as skipped. The `parity` and `parity-arm64`
jobs run on `/ci` and on `workflow_dispatch`. A LOG difference with equal trees points at the runtime; a
first difference in an `L` line inside an external scan points at the scanner.

## Count table

| Source | Tests | Ported | N/A-Go | Passing |
|---|---|---|---|---|
| gositter root package `Test` funcs | 53 | 48 | 5 | 47 |
| gositter `Example` / `Benchmark` / `Fuzz` | 3 | 2 | 0 | 2 |
| C goldens (`testdata/regress`) | 1,628 | 1,628 | 0 | 1,628 (all 35 grammars) |
| gositter `cmd/gengrammar` and `grammars/internal/cchar` tests | 3 | 3 | 0 | 3 |
| gositter `grammars/<g>/scanner_test.go` and `reset_test.go` (63 compiled, 0 compiled out) | 63 | 63 | 0 | 63 |

"Ported" counts a test once it is in the tree (passing or `#[ignore = "<bead>"]`); "Passing" counts it once
it runs green in the `test` job.

## Cases per grammar

| Dir | Cases | Dir | Cases | Dir | Cases |
|---|---|---|---|---|---|
| bash | 65 | julia | 68 | rust | 85 |
| c | 50 | kotlin | 73 | scala | 78 |
| c-sharp | 73 | lua | 80 | tsx | 78 |
| cpp | 85 | php | 66 | typescript | 65 |
| go | 51 | python | 63 | verilog | 61 |
| hcl | 21 | ruby | 70 | zig | 47 |
| java | 53 | javascript | 85 | json | 50 |
| swift | 88 | powershell | 13 | sql | 17 |
| elixir | 13 | erlang | 15 | objc | 12 |
| ocaml | 15 | ocaml_interface | 12 | r | 13 |
| commonlisp | 11 | dm | 14 | fortran | 16 |
| solidity | 11 | vbnet | 11 | | |

`tests/regress.rs` `corpus_is_complete_and_unzipped` checks these counts.

## gositter root package tests

| Go file | Go test | Rust test | Rust file | Status |
|---|---|---|---|---|
| lexer_test.go | `TestLexerDecode` | `lexer_decode` | `src/lexer.rs` | passing |
| lexer_test.go | `TestLexerAdvanceAfterEOF` | `lexer_advance_after_eof` | `src/lexer.rs` | passing |
| lexer_test.go | `TestLexerEmptyInput` | `lexer_empty_input` | `src/lexer.rs` | passing |
| lexer_test.go | `TestLexerBOMAndPositions` | `lexer_bom_and_positions` | `src/lexer.rs` | passing |
| lexer_test.go | `TestLexerIsAtIncludedRangeStart` | `lexer_is_at_included_range_start` | `src/lexer.rs` | passing |
| lexer_test.go | `TestLexerFinish` | `lexer_finish` | `src/lexer.rs` | passing |
| lexer_test.go | `TestLexerResetBackwards` | `lexer_reset_backwards` | `src/lexer.rs` | passing |
| lexer_test.go | `TestAdvanceRun` | `advance_run` | `src/lexer.rs` | passing |
| subtree_test.go | `TestSubtreeInlineLayout` | `subtree_inline_layout` | `src/subtree.rs` | passing |
| subtree_test.go | `TestSubtreeCanInline` | `subtree_can_inline` | `src/subtree.rs` | passing |
| subtree_test.go | `TestSubtreeMissingAndErrorCost` | `subtree_missing_and_error_cost` | `src/subtree.rs` | passing |
| subtree_test.go | `TestSubtreeNewNodeSummary` | `subtree_new_node_summary` | `src/subtree.rs` | passing |
| subtree_test.go | `TestSubtreeMakeMutAndRelease` | `subtree_make_mut_and_release` | `src/subtree.rs` | passing |
| subtree_test.go | `TestSubtreeCompare` | `subtree_compare` | `src/subtree.rs` | passing |
| subtree_test.go | `TestSubtreeArraySplice` | `subtree_array_splice` | `src/subtree.rs` | passing |
| subtree_test.go | `TestSubtreeRepeatDepthOfLeaves` | `subtree_repeat_depth_of_leaves` | `src/subtree.rs` | passing |
| subtree_test.go | `TestChildClass` | `child_class` | `src/subtree.rs` | passing |
| subtree_test.go | `TestChildrenBlockReuse` | `children_block_reuse` | `src/subtree.rs` | passing |
| subtree_test.go | `TestChildrenAllocator` | `children_allocator` | `src/subtree.rs` | passing |
| subtree_test.go | `TestSummarizeRandom` | `summarize_random` | `src/subtree.rs` | passing |
| subtree_test.go | `TestSummarizeResume` | `summarize_resume` | `src/subtree.rs` | passing |
| subtree_test.go | `TestCompressRandom` | `compress_random` | `src/subtree.rs` | passing |
| subtree_test.go | `TestColdGrowthAsMain` | — | — | N/A-Go: Go GC and append growth |
| stack_test.go | `TestStackPushPopCount` | `stack_push_pop_count` | `src/stack.rs` | passing |
| stack_test.go | `TestStackPopCountSkipsExtras` | `stack_pop_count_skips_extras` | `src/stack.rs` | passing |
| stack_test.go | `TestStackMergeAndAmbiguousPop` | `stack_merge_and_ambiguous_pop` | `src/stack.rs` | passing |
| stack_test.go | `TestStackEquivalentLinksCollapse` | `stack_equivalent_links_collapse` | `src/stack.rs` | passing |
| stack_test.go | `TestStackPauseResumeHalt` | `stack_pause_resume_halt` | `src/stack.rs` | passing |
| stack_test.go | `TestStackErrorDiscontinuityAndSummary` | `stack_error_discontinuity_and_summary` | `src/stack.rs` | passing |
| stack_test.go | `TestStackClearReleases` | `stack_clear_releases` | `src/stack.rs` | passing |
| dense_test.go | `TestDenseLookup` | `dense_lookup` | `tests/dense.rs` | ported, passing |
| parser_test.go | `TestParseJSONString` | `parse_json_string` | `tests/parser.rs` | passing |
| parser_test.go | `TestNodeAPI` | `node_api` | `tests/parser.rs` | passing |
| parser_test.go | `TestParserReuseAndNoLanguage` | `parser_reuse_and_no_language` | `tests/parser.rs` | passing |
| parser_test.go | `TestLoggerMessages` | `logger_messages` | `tests/parser.rs` | passing |
| parser_test.go | `TestParseAllocs` | — | — | N/A-Go: AllocsPerRun |
| parser_test.go | `TestErrorRecoveryMemory` | `error_recovery_memory` | `tests/parser.rs` | ported, passing; alloc half N/A-Go |
| parser_test.go | `TestHeapChunksShared` | `heap_chunks_reused` | `tests/parser.rs` | ported, passing; shared-pool half N/A-Go |
| parser_test.go | `TestChildrenSlabDropped` | `children_slab_dropped` | `tests/parser.rs` | ported, passing; alloc half N/A-Go |
| parser_test.go | `TestParseBudgetStops` | `parse_budget_stops` | `tests/parser.rs` | ported, passing |
| parser_test.go | `TestParseBudgetBoundary` | `parse_budget_boundary` | `tests/parser.rs` | ported, passing |
| parser_test.go | `TestParseBudgetCountStable` | `parse_budget_count_stable` | `tests/parser.rs` | ported, passing |
| parser_test.go | `TestStackSlabsDropped` | `stack_slabs_dropped` | `tests/parser.rs` | ported, passing; alloc half N/A-Go |
| parser_test.go | `TestHugeSlabsFreed` | — | — | N/A-Go: finalizers, weak pointers |
| parser_test.go | `TestKeptLinkSlabOutlivesGC` | — | — | N/A-Go: weak pointers |
| parser_test.go | `TestHugeLinkSlabFreedByLinklessParses` | — | — | N/A-Go: weak pointers |
| parser_test.go | `TestSmallParseTakesSmallSlabs` | `small_parse_takes_small_slabs` | `tests/parser.rs` | ported, passing |
| parser_test.go | `TestSlabsAcrossParsers` | `slabs_across_parsers` | `tests/parser.rs` | ported (threads), passing |
| scanner_reuse_test.go | `TestScannerReuseAcrossLanguages` | `scanner_reuse_across_languages` | `tests/scanner_reuse.rs` | ported, passing |
| scanner_reuse_test.go | `TestSetLanguageDropsKeptScanner` | `set_language_drops_kept_scanner` | `tests/scanner_reuse.rs` | ported, passing |
| regress_test.go | `TestRegress` | `regress_<dir> x21` | `tests/regress.rs` | ported, passing (all 21 grammars) |
| regress_test.go | `TestSummaries` | `summaries` | `tests/regress.rs` | ported, passing |
| regress_test.go | `TestChildrenWide` | `children_wide` | `tests/regress.rs` | ported, passing |

## Example, Benchmark, Fuzz

| Go file | Go test | Rust test | Rust file | Status |
|---|---|---|---|---|
| example_test.go | `Example` | `example_python` | `tests/example.rs` | ported, passing |
| parser_test.go | `BenchmarkParseJSON` | `gsdump bench`, row `json_2000` | `examples/gsdump.rs`, `parity/bench.sh` | ported; the table is in each `bench.yml` run summary |
| lexer_test.go | `FuzzAdvanceRun` | `advance_run_random + fuzz target advance_run` | `src/lexer.rs, fuzz/` | `advance_run_random` and `advance_run_fuzz_hook` passing; fuzz target `advance_run` in `.github/workflows/fuzz.yml` |

## Grammar tests

Scanner tests are unit tests in
`grammars/<g>/scanner.rs`. A test that is not passing yet is either compiled and
`#[ignore = "<bead>"]` (it compiles against the runtime's stubbed API; the grammar's `language()` is a
test-only stand-in until Task 10 generates it), or compiled out with `#[cfg(any())]` because it names
something that does not exist yet (a comment gives the bead). "Ported" is the sum of the three counts.

| Source file | Tests | Passing | Compiled + ignored | Compiled out |
|---|---|---|---|---|
| `cmd/gengrammar/gengrammar_test.go` | 2 | 2 | 0 | 0 |
| `grammars/internal/cchar/cchar_test.go` | 1 | 1 | 0 | 0 |
| `bash/scanner_test.go` | 4 | 4 | 0 | 0 |
| `bash/reset_test.go` | 3 | 3 | 0 | 0 |
| `cpp/scanner_test.go` | 4 | 4 | 0 | 0 |
| `cpp/reset_test.go` | 2 | 2 | 0 | 0 |
| `csharp/scanner_test.go` | 4 | 4 | 0 | 0 |
| `hcl/scanner_test.go` | 3 | 3 | 0 | 0 |
| `hcl/reset_test.go` | 3 | 3 | 0 | 0 |
| `javascript/scanner_test.go` | 3 | 3 | 0 | 0 |
| `julia/scanner_test.go` | 3 | 3 | 0 | 0 |
| `kotlin/scanner_test.go` | 3 | 3 | 0 | 0 |
| `lua/scanner_test.go` | 3 | 3 | 0 | 0 |
| `php/scanner_test.go` | 4 | 4 | 0 | 0 |
| `python/scanner_test.go` | 3 | 3 | 0 | 0 |
| `python/reset_test.go` | 2 | 2 | 0 | 0 |
| `ruby/scanner_test.go` | 5 | 5 | 0 | 0 |
| `rust/scanner_test.go` | 2 | 2 | 0 | 0 |
| `scala/scanner_test.go` | 4 | 4 | 0 | 0 |
| `tsx/scanner_test.go` | 2 | 2 | 0 | 0 |
| `typescript/scanner_test.go` | 2 | 2 | 0 | 0 |
| **Total** | **62** | **62** | **0** | **0** |

The C-locale `isw*` tests of javascript, typescript, tsx and csharp are one shared test,
`c_locale_classes` in `grammars/cctype.rs`, so they are not in the rows above.

Beads: `.10` is `gositter-rs-vjz.10` (Task 10, generated `language()`), `.12` is `gositter-rs-vjz.12`
(Task 12, `scan` and the `ExternalScanner` impl), `gositter-rs-2f0.11` is the runtime parser (the
reset tests read `Parser::kept_scanner`, which is `todo!` until it lands). The hand-made half of bash `TestResetIsNew` already runs
as `reset_hand_made`. Tests with no Go source are not counted: gengrammar's SHA-256 vectors, lock file,
tokenizer and parser rejects, and the oracle diffs of Tasks 6 and 8, which run in addition to the ported
tests.

## Tests added by the port (not in gositter)

| Rust test | File | Status |
|---|---|---|
| `regress_json`, `summaries_json` | `tests/` | json halves of the Go tests above, passing |
| `parse_budget_boundary_json`, `parse_budget_stops_json` | `tests/parser.rs` | json twins of the budget tests (plan Task 11), passing |
| `log_lines_cut_at_1023`, `kind_mask_after_parse` | `tests/parser.rs` | plan Task 11 and Review Focus 1, passing |
| `parse_with_cancel_set`, `parse_with_cancel_thread` | `tests/parser.rs` | the cancel flag of `Limits` |
| `parse_former_loops_finish` | `tests/parser.rs` | inputs that looped before tree-sitter v0.25.10 now parse |
| `parse_stops_loop`, `parse_stops_hostile`, `work_census` | `tests/parser.rs` | the work cap of `parse`; `work_census` (ignored, release build) measures what `DEFAULT_WORK_PER_BYTE` is set from |
| `graphify_api` | `tests/graphify_api.rs` | graphify's 20 adapter methods, passing |
| `kind_mask_threads` and the other `language::tests` | `src/language.rs` | passing |
| `node_api_built_tree`, `cursor_built_tree`, `preorder_deep_small_stack` | `src/node/tests.rs` | Task 10b, passing |
| `go_quote_cases`, `dump_fake_tree`, `sexp_only_up_to_depth_100`, `sampled_rule` | `treedump/tests/dump.rs` | passing |
| `c_locale_classes` | `grammars/cctype.rs` | every `isw*` helper over -2..0x110000, passing |

## Lexer form (grammars plan Task 9)

Decision: **code form** (`lex` and `lex_keywords` as `loop { match state { ... } }`), shipping profile
`lto = "fat"`, `codegen-units = 1` (the root `Cargo.toml` `[profile.release]`; no per-package override).

Measured by the `lexbench` dispatch runs on branch `port-lexform-5f3b`
([43435425589](https://github.com/dobbo-ca/arborist-rs/actions/runs/43435425589) and
[43449978559](https://github.com/dobbo-ca/arborist-rs/actions/runs/43449978559)): the mock byte lexer from
lex state 0 over gositter v0.2.0 `testdata/regress`, 20 rounds of at least 50 ms each, median MB/s, release
profile with `lto = "fat"` and `codegen-units = 1` unless noted. Token counts are equal in both forms.

| Run | Form | bash | cpp | verilog | Geomean |
|---|---|---|---|---|---|
| 43449978559 | code, cgu=1 | 444.1 | 375.3 | 599.1 | 464.0 |
| 43449978559 | code, cgu=16 | 426.7 | 411.4 | 652.6 | 485.7 |
| 43449978559 | table | 27.9 | 30.0 | 42.1 | 32.8 |
| 43435425589 | code, cgu=1 | 438.7 | 525.2 | 630.0 | 525.5 |
| 43435425589 | table | 28.3 | 30.7 | 43.0 | 33.4 |

| Build (run 43449978559) | Wall time | Peak RSS | Binary |
|---|---|---|---|
| 3 grammars, code | 271.8 s | 508,288 KB | 808,864 B |
| 3 grammars, table | 2.0 s | 209,632 KB | 1,824,936 B |
| all 21, code, release (lto fat, cgu=1) | 415.4 s | 869,128 KB | |
| all 21, code, release cgu=16 | 397.2 s | 873,052 KB | |
| all 21, code, debug (dev/test profile) | 3.2 s | 923,112 KB | |

Reason: by the agreed rule the faster form wins unless its clean release build exceeds 10 minutes or 8 GB
peak RSS. The code form is about 14x faster (geomean 464.0 against 32.8 MB/s in the same run), and the
shipping build of all 21 code-form lexers (415.4 s, 869,128 KB) is inside the guard.

Noise: the runner's noise is large. The same code-form settings gave cpp 525.2 MB/s in one run and 375.3 in
the other. The gap to the table form is far outside that noise.

Exit: generation is mechanical. If the runtime's parse benchmarks later reverse the result, the grammars are
regenerated in the other form; the table emitter is in git history (`gengrammar/src/lexgen.rs` before the
commit that made the code form the only one).
