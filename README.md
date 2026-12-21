# arborist-rs

Formerly gositter-rs.

A pure-Rust port of [gositter](https://github.com/dobbo-ca/gositter) v0.2.0 (7a27b30), which is a pure-Go port of the [tree-sitter](https://github.com/tree-sitter/tree-sitter) v0.25.0 runtime, with the 21 grammars gositter ships (scala at v0.26.15, newer than gositters v0.26.0) and swift 0.7.4. The crate is `arborist`. It is the parser under [graphify-rs](https://github.com/dobbo-ca/graphify-rs).

Status: P0 (CI skeleton). Design: [graphify-rs design](https://github.com/dobbo-ca/graphify-rs/blob/main/docs/superpowers/specs/2026-11-12-graphify-rs-design.md).

## Layout

A Cargo workspace. Plan: `docs/superpowers/plans/2026-11-13-runtime.md` (runtime) and `docs/superpowers/plans/2026-11-13-grammars.md` (gengrammar, grammars, scanners).

| Path | Package | Contents |
|---|---|---|
| `src/` | `arborist` | the runtime; `src/api.rs` is the frozen interface with the grammars (changes: `docs/CONTRACT_CHANGES.md`) |
| `treedump/` | `arborist-treedump` | port of gositter's `internal/treedump`, the dump format of the goldens |

## Parity

Trees must be C-exact, as in gositter's CONTRACT.md: the 1,511 C-made goldens in `testdata/regress` and the gositter (Go) dump tool are the oracles. The scala and swift goldens come from the C runtime through py-tree-sitter (`parity/py/tsdump.py`, the `py-oracle` stage), since gositter has neither at these versions.

## No C

No `cc`, `bindgen`, `-sys` crate or FFI to C. `deny.toml` bans `cc`, `cmake`, `bindgen`, `ring`, `aws-lc-*`, `openssl-sys`, `security-framework-sys` and `core-foundation-sys`; the `test` CI job runs `cargo deny check`. `unsafe` is allowed only in SIMD and hot kernels, each with a scalar oracle and a `<CRATE>_SIMD=scalar` override.

## Third-party crates

None.

## Differences from the dobbo-ca/rust-ports conventions

| Rule | Here | Reason |
|---|---|---|
| Repos private | Public | Owner decision, 2026-11-12. |
| Tracked in the rust-ports checklist | Tracked in this repo's GitHub issues | Owner decision: rust-ports is for image libraries only. |
| CI on ARC only | GitHub-hosted runners (Linux; macOS for darwin test and release jobs from P2) | Owner decision, 2026-11-24; darwin binaries ship. |
| No C in the build graph | fuzz/ uses libfuzzer-sys (builds libFuzzer with cc) | test tool only, own workspace, never linked into arborist; same as dobbo-ca/deflate-rs |

## Building

CI builds everything: see `ci/Dockerfile` and `.github/workflows/ci.yml` (BuildKit on GitHub-hosted runners). A PR needs the `test` job; `arm64` runs on main.

## Issue tracking

Work is tracked in GitHub issues: `gh issue list`, `gh issue view <n>`, `gh issue create`. Put `Fixes #<n>` in the PR body so the merge closes the issue. Every issue gets exactly one priority:: label (high/medium/low/none).

## Licence

MIT. See `LICENSE` and `LICENSE-tree-sitter`.
