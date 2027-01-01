# CI image: Rust runs here, in BuildKit on the GitHub-hosted runner, so the toolchain is pinned.
# Copied from dobbo-ca/deflate-rs ci/Dockerfile. Every tool is installed before `COPY . .`, so a
# new commit does not install it again.
# Docker Hub has no rust:1.101 image yet, so rustup installs the toolchain of rust-toolchain.toml.
FROM rust:1.100.1-bookworm AS toolchain
RUN rustup toolchain install 1.101.0 --profile minimal -c rustfmt,clippy && rustup default 1.101.0
# The released cargo-deny binary, pinned by sha256: compiling it took 3 to 5 minutes.
RUN set -e; v=0.18.9; a=$(uname -m); case $a in \
        x86_64) sum=491d04e4c05d7c92582e3d40ec94126c52472a546326a6d29473a5a4e73babd2;; \
        aarch64) sum=8bc65cc9f5573e1538f914a227e87f70586a50922b73d0def28ffd6f74514a53;; \
        *) echo "cargo-deny: no pinned hash for $a"; exit 1;; \
    esac; f=cargo-deny-$v-$a-unknown-linux-musl; \
    curl -fsSL --retry 3 -o /tmp/deny.tar.gz "https://github.com/EmbarkStudios/cargo-deny/releases/download/$v/$f.tar.gz"; \
    echo "$sum  /tmp/deny.tar.gz" | sha256sum -c -; \
    tar -xzf /tmp/deny.tar.gz -C /usr/local/cargo/bin --strip-components=1 "$f/cargo-deny"; rm /tmp/deny.tar.gz
WORKDIR /src

FROM toolchain AS src
COPY . .
# The regress goldens are committed gzipped; the tests read them unzipped (arborist-rs needs no gzip code).
RUN find testdata/regress -name '*.dump.gz' -exec gunzip -k {} +

# /src/target mounts are sharing=private: a build that finds the cache in use gets its own copy
# (new or older) instead of waiting for it (gositter-rs-768). ci/fresh.sh makes the sources newer
# than any artifact in such a copy, so it cannot give a stale green.
# --- Grammar tables ---

# The parser.c of each grammar module in grammars.lock, from the Go module proxy (a pypi.org/<name>
# module: from the PyPI sdist), in the Go module
# cache layout (<module>@<version>/<dir>/parser.c). Only the lock is copied, so BuildKit keeps this
# layer until the lock changes and a normal build does not download again. gengrammar checks each
# file's sha256 against the lock; a mismatch fails the build.
FROM toolchain AS gen-src
RUN apt-get update && apt-get install -y --no-install-recommends unzip && rm -rf /var/lib/apt/lists/*
COPY grammars/grammars.lock /gen/grammars.lock
RUN set -e; grep -v '^#' /gen/grammars.lock | while read -r pkg module version dir sum; do \
        [ -n "$pkg" ] || continue; \
        case "$module" in \
        pypi.org/*) n=${module#pypi.org/}; \
            curl -fsSL --retry 3 "https://pypi.org/packages/source/${n%"${n#?}"}/$n/$n-$version.tar.gz" | tar -xz -C /gen; \
            mkdir -p "/parsers/$module@$version/$dir"; cp "/gen/$n-$version/$dir/parser.c" "/parsers/$module@$version/$dir/";; \
        *)  curl -fsSL --retry 3 "https://proxy.golang.org/$module/@v/$version.zip" -o /gen/m.zip; \
            unzip -q -o /gen/m.zip "$module@$version/$dir/parser.c" -d /parsers;; \
        esac; \
    done; rm -f /gen/m.zip; test "$(find /parsers -name parser.c | wc -l)" -eq 36

# gengrammar over all 36 grammars. Its own target dir and no cache mount: the build is small, and a
# fresh build cannot reuse a stale binary from the shared target cache.
FROM src AS gen
COPY --from=gen-src /parsers /parsers
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,target=/usr/local/cargo/git \
    CARGO_TARGET_DIR=/gen-target cargo build --locked --release -p gengrammar \
    && /gen-target/release/gengrammar --lock grammars/grammars.lock --src /parsers --out /out

# The C runtime through py-tree-sitter (parity/py/tsdump.py), for blood, commonlisp, dm, elixir, erlang,
# fortran, objc, ocaml, ocaml_interface, powershell, r, scala, solidity, sql, swift and vbnet: gositter v0.2.0 has scala v0.26.0 and not the others, so the Go oracles cannot check them. First the tool must equal the
# C goldens of go, json and python (the same grammar versions), which proves the dump format; then
# it dumps the inputs of the sixteen. Those dumps are their goldens: `ci` checks the
# committed ones against them, and the gen job uploads them (gen-out regress/).
FROM python:3.12-slim-bookworm AS py-oracle
# The "C" locale, as the C goldens (go-tree-sitter never calls setlocale): Python sets LC_CTYPE from
# the environment at startup, and the scanners' isw* functions follow it.
ENV LC_ALL=C PYTHONCOERCECLOCALE=0
COPY parity/py/requirements.txt /py/requirements.txt
RUN pip install --no-cache-dir --only-binary :all: --require-hashes -r /py/requirements.txt
COPY parity/py/tsdump.py /py/tsdump.py
COPY testdata/regress /regress
RUN set -e; bad=0; n=0; for d in go json python; do \
        python -I /py/tsdump.py $d /regress/$d /py-check/$d; \
        for f in /regress/$d/*.dump.gz; do n=$((n+1)); b=$(basename "$f" .gz); \
            gunzip -c "$f" | cmp -s - "/py-check/$d/$b" || { echo "py-oracle: differs from the C golden: $d/$b"; bad=$((bad+1)); }; \
        done; done; echo "py-oracle: $((n-bad)) of $n C goldens equal"; test "$bad" = 0
RUN set -e; for d in blood commonlisp dm elixir erlang fortran objc ocaml ocaml_interface powershell r scala solidity sql swift vbnet; do python -I /py/tsdump.py $d /regress/$d /py-out/$d; done

# The generated files only, for `outputs: type=local` (.github/workflows/gen.yml).
FROM scratch AS gen-out
COPY --from=gen /out /
COPY --from=py-oracle /py-out /regress

# The committed grammar tables must be exactly what gen makes from grammars.lock (plan Task 5): a
# stale, missing or extra generated file fails `test` and is named. Regenerate with the gen job of
# .github/workflows/gen.yml and commit its artifact.
FROM src AS gen-check
COPY --from=gen /out /gen
RUN set -e; cd /gen; find . -type f | sort > /tmp/gen.list; bad=0; \
    while read -r f; do cmp -s "$f" "/src/grammars/$f" || { echo "gen-check: stale or missing: grammars/${f#./}"; bad=1; }; done < /tmp/gen.list; \
    cd /src/grammars; \
    { find . -name '*.deflate' -path './*/*'; grep -l '^// @generated by gengrammar' ./*/*.rs || true; } | sort > /tmp/committed.list; \
    for f in $(comm -13 /tmp/gen.list /tmp/committed.list); do echo "gen-check: not generated any more: grammars/${f#./}"; bad=1; done; \
    test "$bad" = 0 && touch /ok

# The table oracle (plan Task 6): gositter v0.2.0's own generated Go tables, which gositter's check
# tool verified against C, written one file per Language field by gengrammar/oracle/tables. Pure
# Go (CGO_ENABLED=0); `go mod download` is checked against go.sum, and the build is -mod=readonly.
FROM golang:1.27-bookworm AS grammar-oracle
ENV GOTOOLCHAIN=local CGO_ENABLED=0 GOFLAGS=-mod=readonly
WORKDIR /oracle
COPY gengrammar/oracle/ ./
RUN test -z "$(gofmt -l .)" || { gofmt -l .; exit 1; }
RUN --mount=type=cache,target=/go/pkg/mod --mount=type=cache,target=/root/.cache/go-build \
    go mod download && go vet ./... && go build -o /usr/local/bin/tables ./tables \
    && tables /oracle-out

# The lex oracle (plan Task 8): gositter v0.2.0's generated Go lex functions of all 21 grammars on the
# mock lexer, written to /oracle-out/<g>.lex and <g>.lextext by gengrammar/oracle/lex
# (format in its main.go). They run against a fake gositter package: api.go as it is plus the mock
# lexer (mock.go) as its Lexer, and each grammar's tables.go, lex.go and language.go with the
# scanner stubbed, as gositter's cmd/gengrammar/check/run.sh does. Both Go files carry the build tag
# lexoracle, so the checks above do not see them; gofmt above covers them, go vet runs here.
RUN --mount=type=cache,target=/go/pkg/mod --mount=type=cache,target=/root/.cache/go-build \
    set -e; go mod download; \
    mod=$(go list -m -f '{{.Dir}}' github.com/dobbo-ca/gositter); \
    fake=/fake; mkdir -p $fake/gositter/grammars $fake/lexoracle; \
    printf 'module github.com/dobbo-ca/gositter\n\ngo 1.25\n' > $fake/gositter/go.mod; \
    cp --no-preserve=mode $mod/api.go $fake/gositter/api.go; \
    cp --no-preserve=mode lex/mock.go $fake/gositter/mock.go; \
    for g in bash c cpp csharp golang hcl java javascript json julia kotlin lua php python ruby rust scala tsx typescript verilog zig; do \
        mkdir $fake/gositter/grammars/$g; \
        for f in tables lex language; do cp --no-preserve=mode $mod/grammars/$g/$f.go $fake/gositter/grammars/$g/$f.go; done; \
        if grep -q 'New: *newScanner' $mod/grammars/$g/language.go; then \
            printf 'package %s\n\nimport "github.com/dobbo-ca/gositter"\n\nfunc newScanner() gositter.ExternalScanner { return nil }\n' $g > $fake/gositter/grammars/$g/zz_scanner.go; \
        fi; \
    done; \
    printf 'module lexoracle\n\ngo 1.25\n\nrequire github.com/dobbo-ca/gositter v0.0.0\n\nreplace github.com/dobbo-ca/gositter => ../gositter\n' > $fake/lexoracle/go.mod; \
    cp --no-preserve=mode lex/main.go $fake/lexoracle/main.go; \
    cd $fake/lexoracle; \
    go vet -tags lexoracle ./... && go build -tags lexoracle -o /usr/local/bin/lexoracle . \
    && lexoracle -tree $fake/gositter/grammars -regress $mod/testdata/regress -out /oracle-out \
    && ls -l /oracle-out/*.lex /oracle-out/*.lextext

# Our tables against the oracle, field by field, for all 21 grammars. gengrammar is the binary the
# gen stage built (its own target dir, no shared cache).
FROM gen AS grammar-parity
COPY --from=grammar-oracle /oracle-out /oracle-out
# gositter v0.2.0 has scala v0.26.0 and no blood, commonlisp, dm, elixir, erlang, fortran, objc, ocaml, ocaml_interface, powershell, r, solidity, sql,
# swift or vbnet, so those sixteen are not in the oracle (the py-oracle
# stage checks their trees against the C runtime instead).
RUN /gen-target/release/gengrammar --lock grammars/grammars.lock --src /parsers --oracle /oracle-out \
    bash c cpp csharp golang hcl java javascript json julia kotlin lua php python ruby rust tsx typescript verilog zig
# The lex oracle (plan Task 8) against the committed lex.rs of all 21 grammars (code form). Its own
# target dir and no cache mount, so nothing stale is reused.
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,target=/usr/local/cargo/git \
    CARGO_TARGET_DIR=/lex-target GRAMMAR_ORACLE=/oracle-out CARGO_PROFILE_RELEASE_LTO=off \
    CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 cargo test --locked --release -p arborist-grammars --test oracle_lex

# The checks run in the build, so a red check fails the build; a rerun of the same source is a
# BuildKit cache hit.
FROM src AS ci
# The regeneration diff (gen-check) is part of `test`.
COPY --from=gen-check /ok /tmp/gen-ok
# The committed blood, commonlisp, dm, elixir, erlang, fortran, objc, ocaml, ocaml_interface, powershell, r, scala,
# solidity, sql, swift and vbnet goldens are the C runtime's dumps (py-oracle).
COPY --from=py-oracle /py-out /py-out
RUN set -e; bad=0; for d in blood commonlisp dm elixir erlang fortran objc ocaml ocaml_interface powershell r scala solidity sql swift vbnet; do \
        for f in /py-out/$d/*.dump; do cmp -s "$f" "testdata/regress/$d/$(basename "$f")" || { echo "py-oracle: stale or missing golden: $d/$(basename "$f")"; bad=1; }; done; \
        for f in testdata/regress/$d/*.dump; do test -f "/py-out/$d/$(basename "$f")" || { echo "py-oracle: no input for golden: $f"; bad=1; }; done; \
    done; test "$bad" = 0
# fmt reads only the sources: no cache mount, so it never waits for one.
RUN cargo fmt --all --check
# The hand-written scanners sit in generated grammar modules that cargo fmt skips (#[rustfmt::skip]),
# so check them directly.
RUN rustfmt --check --edition 2024 grammars/*/scanner.rs
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/src/target,sharing=private \
    sh ci/fresh.sh && cargo clippy --locked --workspace --all-targets -- -D warnings
# No C in the build graph: the ban list in deny.toml.
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,target=/usr/local/cargo/git \
    cargo deny --locked check
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/src/target,sharing=private \
    sh ci/fresh.sh && cargo test --locked --workspace

# --- Parity ---

# The parity, parity-arm64 and grammar-parity builds compare output, not speed: they build without
# the LTO of [profile.release], which takes over half of their build time. `bench` keeps it.

# The Go gsdump (parity/go/gsdump/main.go), built as cmd/gsdump inside a copy of the gositter v0.2.0
# module so it can import internal/treedump. Pure Go (CGO_ENABLED=0); the module download is checked
# against parity/go/go.sum. v0.2.0 behaves as tree-sitter 0.25.0, so the copy gets the upstream
# runtime changes up to 0.25.10 that arborist has (parity/go/tree-sitter-0.25.10.patch).
FROM golang:1.27-bookworm AS go-oracle
ENV GOTOOLCHAIN=local CGO_ENABLED=0 GOFLAGS=-mod=readonly
COPY parity/go /parity
RUN test -z "$(gofmt -l /parity)" || { gofmt -l /parity; exit 1; }
RUN --mount=type=cache,target=/go/pkg/mod --mount=type=cache,target=/root/.cache/go-build \
    set -e; cd /parity; go mod download github.com/dobbo-ca/gositter; \
    cp -r "$(go list -m -f '{{.Dir}}' github.com/dobbo-ca/gositter)" /gst; chmod -R u+w /gst; \
    mkdir -p /gst/cmd/gsdump; cp /parity/gsdump/main.go /gst/cmd/gsdump/; cd /gst; \
    git apply /parity/tree-sitter-0.25.10.patch; \
    go vet ./cmd/gsdump && go build -o /out/gsdump ./cmd/gsdump

# The Go oracle must equal the C goldens first: a red here is an oracle problem, not a port bug.
# blood, commonlisp, dm, elixir, erlang, fortran, objc, ocaml, ocaml_interface, powershell, r, scala, solidity,
# sql, swift and vbnet goldens are the py-oracle's.
# Then the mutants of every regress input (gsdump gen, seed 1), and every 10th of them for
# parity-arm64.
FROM go-oracle AS go-run
COPY testdata/regress /regress
RUN set -e; for d in $(/out/gsdump list); do /out/gsdump dump $d /regress/$d /go-c/$d; done; \
    n=0; bad=0; for f in $(find /regress -name '*.dump.gz' ! -path '/regress/blood/*' ! -path '/regress/elixir/*' ! -path '/regress/erlang/*' ! -path '/regress/objc/*' ! -path '/regress/ocaml/*' ! -path '/regress/ocaml_interface/*' ! -path '/regress/r/*' ! -path '/regress/powershell/*' ! -path '/regress/scala/*' ! -path '/regress/sql/*' ! -path '/regress/swift/*' ! -path '/regress/commonlisp/*' ! -path '/regress/dm/*' ! -path '/regress/fortran/*' ! -path '/regress/solidity/*' ! -path '/regress/vbnet/*' | sort); do r=${f#/regress/}; n=$((n+1)); \
        gunzip -c "$f" | cmp -s - "/go-c/${r%.gz}" || { echo "go-run: Go differs from C: $r"; bad=$((bad+1)); }; done; \
    echo "go-run: $((n-bad)) of $n goldens equal"; test "$bad" = 0 && test "$n" = 1289
RUN set -e; /out/gsdump gen /regress /extra; for d in $(ls /extra); do mkdir -p /extra10/$d; \
        ls /extra/$d | awk 'NR % 10 == 1' | while read -r f; do cp "/extra/$d/$f" /extra10/$d/; done; done; \
    echo "go-run: $(find /extra -type f | wc -l) mutants, $(find /extra10 -type f | wc -l) for arm64"

# The Rust gsdump against the Go one (ci/parity.sh): trees of the regress inputs and all mutants,
# LOG lines, stall counts and kind names. Dirs without a Rust grammar yet are listed as skipped.
# The build comes before the COPYs from go-run, so BuildKit runs the two at once.
FROM src AS parity
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/src/target,sharing=private \
    sh ci/fresh.sh && CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 \
    cargo build --locked --release --example gsdump \
    && cp target/release/examples/gsdump /usr/local/bin/gsdump-rs
COPY --from=go-run /out /out
COPY --from=go-run /extra /extra
RUN sh ci/parity.sh /out/gsdump gsdump-rs /extra full

# Fuzzing (.github/workflows/fuzz.yml, plan Task 13), as dobbo-ca/deflate-rs: nightly and
# cargo-fuzz, with the targets built into the image. fuzz/ is its own workspace (README,
# Differences). The workflow takes only the binaries (fuzz-out) and runs them outside the build, so
# a BuildKit cache hit cannot skip the fuzzing. The seeds are the regress sources, without the
# goldens. Not from `toolchain`: fuzzing needs none of its tools.
FROM rust:1.100.1-bookworm AS fuzz-tools
WORKDIR /src
RUN rustup toolchain install nightly --profile minimal \
    && cargo install cargo-fuzz --locked --version 0.13.1

FROM fuzz-tools AS fuzz
# cargo-fuzz sets -Ccodegen-units=1 in RUSTFLAGS (more would stop inlining between crates), so the
# grammar tables crate compiled on one core and was most of the build. This rustc wrapper gives that
# one crate more units (the last flag wins); the runtime keeps 1. Replaying the corpus took the same
# time either way. `--codegen-units` or RUSTFLAGS would split the runtime too.
RUN printf '#!/bin/sh\ncase " $* " in *" --crate-name arborist_grammars "*) exec "$@" -Ccodegen-units=256;; esac\nexec "$@"\n' > /usr/local/bin/rustc-fuzz \
    && chmod +x /usr/local/bin/rustc-fuzz
COPY . .
RUN find testdata/regress -name '*.dump.gz' -delete
RUN RUSTC_WRAPPER=rustc-fuzz cargo +nightly fuzz build

# The three target binaries, for `outputs: type=local` (.github/workflows/fuzz.yml).
FROM scratch AS fuzz-out
COPY --from=fuzz /src/fuzz/target/x86_64-unknown-linux-gnu/release/parse \
    /src/fuzz/target/x86_64-unknown-linux-gnu/release/budget \
    /src/fuzz/target/x86_64-unknown-linux-gnu/release/advance_run /

# The aarch64 lint and the full test suite on an arm64 runner. aarch64-only code (NEON
# kernels, unsigned C char) is not compiled for x86_64, so it is linted here; this runs on /ci and
# on dispatch.
FROM src AS arm64
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/src/target,sharing=private \
    sh ci/fresh.sh && cargo clippy --locked --workspace --all-targets -- -D warnings
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/src/target,sharing=private \
    sh ci/fresh.sh && cargo test --locked --workspace

# The trees on aarch64 (plan Review Focus 5: C char is unsigned on linux/arm64): the aarch64 Rust
# gsdump against the arm64 Go gsdump, both native on an arm64 runner, on the regress inputs and
# every 10th mutant. Runs on /ci and on dispatch.
FROM src AS parity-arm64
COPY --from=go-run /out /out
COPY --from=go-run /extra10 /extra10
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/src/target,sharing=private \
    sh ci/fresh.sh && CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 \
    cargo build --locked --release --example gsdump \
    && cp target/release/examples/gsdump /usr/local/bin/gsdump-rs
RUN sh ci/parity.sh /out/gsdump gsdump-rs /extra10

# The bench (.github/workflows/bench.yml, plan Task 14): the Go and the Rust gsdump in one image,
# so the ratio compares the same machine. bench.yml runs parity/bench.sh with `docker run`, so a
# BuildKit cache hit cannot skip the timing.
FROM src AS bench
COPY --from=go-oracle /out/gsdump /usr/local/bin/gsdump-go
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/src/target,sharing=private \
    sh ci/fresh.sh && cargo build --locked --release --example gsdump \
    && cp target/release/examples/gsdump /usr/local/bin/gsdump-rs

# Cache warm-up (.github/workflows/warm.yml, on main): the stages that do not depend on the Rust
# sources. warm-arm64 is the arm64 runner's share.
FROM scratch AS warm-arm64
COPY --from=toolchain /usr/local/cargo/bin /cargo-bin
COPY --from=go-run /extra10 /extra10

FROM warm-arm64 AS warm
COPY --from=gen-src /parsers /parsers
COPY --from=py-oracle /py-out /py-out
COPY --from=grammar-oracle /oracle-out /oracle-out
