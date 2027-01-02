# arborist-rs

Formerly gositter-rs.

A pure-Rust port of [gositter](https://github.com/dobbo-ca/gositter) v0.2.0 (7a27b30), which is a pure-Go port of the [tree-sitter](https://github.com/tree-sitter/tree-sitter) v0.25.0 runtime, with the runtime changes up to tree-sitter v0.25.10 (the C library in py-tree-sitter 0.25.2 and graphifyy) and the 21 grammars gositter ships (scala at v0.26.15, newer than gositters v0.26.0) swift 0.7.4, powershell 0.26.4, sql 0.3.11, elixir 0.3.5, erlang and r (tree-sitter-language-pack 0.11.0), objc 3.0.2, ocaml 0.26.0 (`ocaml` and `ocaml_interface`), commonlisp 0.4.1, dm 0.25.4, fortran 0.6.0, solidity 1.2.13, vbnet (tree-sitter-vb-dotnet 0.3.0) and blood 0.1.4. The crate is `arborist`. It is the parser under [graphify-rs](https://github.com/dobbo-ca/graphify-rs).

Status: P0 (CI skeleton).

## Layout

A Cargo workspace.

| Path | Package | Contents |
|---|---|---|
| `src/` | `arborist` | the runtime; `src/api.rs` is the frozen interface with the grammars (changes: `docs/CONTRACT_CHANGES.md`) |
| `treedump/` | `arborist-treedump` | port of gositter's `internal/treedump`, the dump format of the goldens |

## Parity

Trees must be C-exact, as in gositter's CONTRACT.md: the 1,641 C-made goldens in `testdata/regress` and the gositter (Go) dump tool, patched to the same runtime changes (`parity/go/tree-sitter-0.25.10.patch`), are the oracles. The blood, commonlisp, dm, elixir, erlang, fortran, solidity, vbnet, objc, ocaml, ocaml_interface, powershell, r, scala, sql and swift goldens come from the C runtime through py-tree-sitter (`parity/py/tsdump.py`, the `py-oracle` stage), since gositter does not have these grammars at these versions.

One difference, on purpose: the Kotlin scanner gives the zero-width class member separator before a
`}` or a declaration keyword on the same line, so `class A { fun f() {} }` parses (the C scanner
gives an error tree). `grammars/kotlin/scanner.rs`.

At the end of input inside an annotation (`class A\n@B`) the C Kotlin scanner never returns; this one
does.

## No C

No `cc`, `bindgen`, `-sys` crate or FFI to C. `deny.toml` bans `cc`, `cmake`, `bindgen`, `ring`, `aws-lc-*`, `openssl-sys`, `security-framework-sys` and `core-foundation-sys`; the `test` CI job runs `cargo deny check`. `unsafe` is allowed only in SIMD and hot kernels, each with a scalar oracle and a `<CRATE>_SIMD=scalar` override.

## Third-party crates

None. The grammars inflate their tables with [deflate-rs](https://github.com/dobbo-ca/deflate-rs) (own crate, pinned by rev).

## Grammar tables

Each grammar embeds `tables.deflate`: its parse tables, raw DEFLATE at level 9 (about 6 MB for all, against 80 MB raw). `language()` inflates them once, on the first call for that grammar, and keeps them until the process exits.

## Design choices

| Choice | Reason |
|---|---|
| `fuzz/` uses `libfuzzer-sys` (builds libFuzzer with `cc`) | A test tool only, in its own workspace, never linked into arborist; same as dobbo-ca/deflate-rs. |

## Building

CI builds everything: see `ci/Dockerfile` and `.github/workflows/ci.yml` (BuildKit on GitHub-hosted runners). On a PR, comment `/ci` to run it (`.github/workflows/pr.yml`); merging needs the `ci` status.

## Issue tracking

Work is tracked in GitHub issues: `gh issue list`, `gh issue view <n>`, `gh issue create`. Put `Fixes #<n>` in the PR body so the merge closes the issue. Every issue gets exactly one priority:: label (high/medium/low/none).

## Licence

MIT. See `LICENSE` and `LICENSE-tree-sitter`.
