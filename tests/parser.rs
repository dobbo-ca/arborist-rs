//! gositter `parser_test.go`, plus the json twins and new tests of plan Task 11 Step 1.
//!
//! Not ported (N/A-Go: `testing.AllocsPerRun`, finalizers, weak pointers, the Go GC):
//! `TestParseAllocs`, `TestHugeSlabsFreed`, `TestKeptLinkSlabOutlivesGC`,
//! `TestHugeLinkSlabFreedByLinklessParses`. `BenchmarkParseJSON` is the `gsdump bench`
//! input `json_2000` (plan Task 14). The `AllocsPerRun` halves of `TestErrorRecoveryMemory`,
//! `TestChildrenSlabDropped` and `TestStackSlabsDropped` are dropped for the same reason.

mod common;

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use arborist::{
    DEFAULT_WORK_PER_BYTE, KEPT_HEAP_CHUNKS, Language, LanguageTables, Limits, LogType, Node,
    Parser, Point, SHRINK_CHILDREN, SHRINK_NODES, Tree,
};

fn grammar(dir: &str) -> &'static Language {
    common::language(dir).unwrap_or_else(|| panic!("{dir} grammar"))
}

fn parser(lang: &'static Language) -> Parser {
    let mut p = Parser::new();
    p.set_language(lang).unwrap();
    p
}

fn sexp_of(p: &mut Parser, src: &[u8]) -> String {
    p.parse(src).unwrap().root_node().to_sexp()
}

fn sexp(tree: &Tree, _src: &[u8]) -> Vec<u8> {
    tree.root_node().to_sexp().into_bytes()
}

fn dump(tree: &Tree, src: &[u8]) -> Vec<u8> {
    let root = tree.root_node();
    let fields = root
        .language()
        .tables
        .field_names
        .get(1..)
        .unwrap_or_default();
    let mut out = Vec::new();
    arborist_treedump::dump(&mut out, root, fields, src);
    out
}

/// The messages a test logger collects: (type, bytes) in order.
type Messages = Arc<Mutex<Vec<(LogType, Vec<u8>)>>>;

/// A logger that collects every message.
fn collect(p: &mut Parser) -> Messages {
    let log = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&log);
    p.set_logger(Some(Box::new(move |t: LogType, m: &[u8]| {
        sink.lock().unwrap().push((t, m.to_vec()))
    })));
    log
}

// The trees for these inputs were compared node for node with the C runtime
// (oracle cmp); the strings pin them.
#[test]
fn parse_json_string() {
    let cases: [(&[u8], &str); 7] = [
        (
            br#"{"a": [1, true, null]}"#,
            "(document (object (pair key: (string (string_content)) value: (array (number) (true) (null)))))",
        ),
        (b"\xef\xbb\xbf[]\n", "(document (array))"),
        (b"", "(document)"),
        (b"[1,", "(document (ERROR (number)))"),
        (
            br#"{"a": }"#,
            "(document (object (pair key: (string (string_content)) value: (MISSING number))))",
        ),
        (b"[1 2]", "(document (array (ERROR (number)) (number)))"),
        (b"[\x00]", r"(document (array (ERROR (UNEXPECTED '\0'))))"),
    ];
    for (src, want) in cases {
        let mut p = parser(grammar("json"));
        assert_eq!(sexp_of(&mut p, src), want, "{}", src.escape_ascii());
    }
}

#[test]
fn node_api() {
    let src = br#"{"k": [10, "s"]}"#;
    let mut p = parser(grammar("json"));
    let root = p.parse(src).unwrap().root_node();
    assert!(
        root.kind() == "document"
            && root.is_named()
            && !root.has_error()
            && root.start_byte() == 0
            && root.end_byte() == src.len() as u32,
        "root: {} {}-{}",
        root.kind(),
        root.start_byte(),
        root.end_byte()
    );
    assert!(root.parent().is_none(), "root has a parent");
    let obj = root.child(0).unwrap();
    let pair = obj.named_child(0).unwrap();
    assert!(
        obj.child_count() == 3 && obj.named_child_count() == 1 && pair.kind() == "pair",
        "object children: {} {} {}",
        obj.child_count(),
        obj.named_child_count(),
        pair.kind()
    );
    assert!(
        pair.parent().is_some_and(|n| n.equals(obj))
            && obj.parent().is_some_and(|n| n.equals(root)),
        "Parent"
    );

    let key = pair.child_by_field_name("key").unwrap();
    let value = pair.child_by_field_name("value").unwrap();
    assert!(
        key.utf8_text(src) == br#""k""# && value.kind() == "array",
        "fields: {} {}",
        key.utf8_text(src).escape_ascii(),
        value.kind()
    );
    let lang = root.language();
    let id = lang.field_id_for_name("value");
    assert!(
        id != 0
            && pair.child_by_field_id(id).is_some_and(|n| n.equals(value))
            && lang.field_name_for_id(id) == Some("value"),
        "ChildByFieldID"
    );
    assert!(
        pair.child_by_field_name("nope").is_none()
            && lang.field_id_for_name("") == 0
            && lang.field_id_for_name("valu") == 0,
        "unknown field"
    );
    assert!(
        pair.field_name_for_child(0) == Some("key")
            && pair.field_name_for_child(1).is_none()
            && pair.field_name_for_child(2) == Some("value"),
        "FieldNameForChild"
    );
    assert_eq!(value.start_position(), Point { row: 0, column: 6 });
    assert!(
        obj.child(99).is_none() && obj.named_child(1).is_none(),
        "out of range child must be null"
    );

    let mut c = pair.walk();
    let got = pair.children_by_field_name("value", &mut c);
    assert!(
        got.len() == 1 && got[0].equals(value),
        "ChildrenByFieldName = {} nodes",
        got.len()
    );
    assert!(
        pair.children_by_field_name("nope", &mut c).is_empty(),
        "ChildrenByFieldName on an unknown field"
    );

    // A cursor walk visits the same nodes as Child.
    c.reset(value);
    let mut kinds = Vec::new();
    let mut ok = c.goto_first_child();
    while ok {
        kinds.push(c.node().kind());
        ok = c.goto_next_sibling();
    }
    assert_eq!(kinds.join(" "), "[ number , string ]", "cursor walk");
    assert!(
        c.goto_parent() && c.node().equals(value) && !c.goto_parent(),
        "GotoParent"
    );
}

#[test]
fn parser_reuse_and_no_language() {
    assert!(
        Parser::new().parse(b"1").is_none(),
        "Parse without a language must return None"
    );
    let json = grammar("json");
    let mut p = Parser::new();
    let abi12: &'static Language = Box::leak(Box::new(Language::new(LanguageTables {
        abi_version: 12,
        ..json.tables
    })));
    let abi16: &'static Language = Box::leak(Box::new(Language::new(LanguageTables {
        abi_version: 16,
        ..json.tables
    })));
    assert!(p.set_language(abi12).is_err(), "ABI 12 accepted");
    assert!(p.set_language(abi16).is_err(), "ABI 16 accepted");
    p.set_language(json).unwrap();
    let inputs: [&[u8]; 5] = [b"[1, 2]", br#"{"a": "#, b"", b"[[[[]]]]", b"[1, 2]"];
    let mut first = String::new();
    for (i, src) in inputs.iter().enumerate() {
        let s = sexp_of(&mut p, src);
        if i == 0 {
            first = s.clone();
        }
        if i == inputs.len() - 1 {
            assert_eq!(s, first, "same input, different tree after reuse");
        }
    }
}

#[test]
fn logger_messages() {
    let mut p = parser(grammar("json"));
    let log = collect(&mut p);
    p.parse(b"[1]\t");
    let (mut parse, mut lex) = (Vec::new(), Vec::new());
    for (t, m) in log.lock().unwrap().iter() {
        let m = String::from_utf8_lossy(m).into_owned();
        if *t == LogType::Lex {
            lex.push(m);
        } else {
            parse.push(m);
        }
    }
    assert!(
        parse.first().map(String::as_str) == Some("new_parse")
            && parse.last().map(String::as_str) == Some("done"),
        "first/last: {:?} {:?}",
        parse.first(),
        parse.last()
    );
    let all = parse.join("\n");
    for want in [
        "process version:0, version_count:1, state:1, row:0, col:0",
        "lexed_lookahead sym:[, size:1",
        "shift state:",
        "reduce sym:array, child_count:3",
        "accept",
    ] {
        assert!(all.contains(want), "parse log lacks {want:?}");
    }
    let lex_all = lex.join("\n");
    for want in ["consume character:'['", "skip character:9"] {
        assert!(lex_all.contains(want), "lex log lacks {want:?}");
    }
    p.set_logger(None);
    p.parse(b"[1]");
}

// Inputs that never leave error recovery. Every array the recovery drops has
// to be reusable, also by an array of another size: these took 100 to 3000
// children slab entries per input byte when it was not, and at 100,000 bytes
// the 32-bit slab offset wrapped. limit is in slab entries per input byte.
fn error_recovery_case(name: &str, dir: &str, src: &[u8], limit: usize) {
    let mut p = parser(grammar(dir));
    let root = p.parse(src).unwrap().root_node();
    assert!(
        root.has_error() && root.end_byte() == src.len() as u32,
        "{name}: root: error={} end={}",
        root.has_error(),
        root.end_byte()
    );
    let (got, limit) = (p.children_slab_cap(), limit * src.len());
    assert!(
        got <= limit,
        "{name}: children slab: {got} entries, limit {limit}"
    );
}

/// The inputs of `error_recovery_memory`: (name, grammar, source, slab limit per byte).
fn error_recovery_cases() -> [(&'static str, &'static str, String, usize); 22] {
    [
        ("kotlin_lt", "kotlin", "<".repeat(5000), 128),
        ("kotlin_rbracket", "kotlin", "]".repeat(5000), 128),
        // An ERROR node that grows by a few children per token.
        ("c_define", "c", "#define A( ".repeat(1000), 16),
        ("cpp_define", "cpp", "#define A( ".repeat(1000), 16),
        ("c_comment_end", "c", "*/\n".repeat(1000), 64),
        ("cpp_comment_end", "cpp", "*/\n".repeat(1000), 64),
        ("csharp_comment_end", "c-sharp", "*/\n".repeat(1000), 64),
        ("go_comment_end", "go", "*/\n".repeat(1000), 64),
        ("c_comment_start", "c", "/*\n".repeat(1000), 64),
        ("cpp_comment_start", "cpp", "/*\n".repeat(1000), 64),
        ("csharp_comment_start", "c-sharp", "/*\n".repeat(1000), 64),
        ("go_comment_start", "go", "/*\n".repeat(1000), 64),
        ("csharp_string", "c-sharp", r#""a "#.repeat(3000), 16),
        (
            "csharp_verbatim_string",
            "c-sharp",
            r#"@"a "#.repeat(3000),
            16,
        ),
        ("csharp_raw_string", "c-sharp", "\"\"\"\n".repeat(3000), 16),
        ("ruby_symbol", "ruby", r#":"a "#.repeat(3000), 16),
        ("verilog_module", "verilog", "module\n".repeat(3000), 16),
        ("rust_raw_string", "rust", r##"r#"a "##.repeat(3000), 16),
        // Reduces between the frees of error recovery.
        (
            "go_comment_end_string",
            "go",
            ("*/\n".repeat(3) + &r#""a "#.repeat(5)).repeat(1500),
            16,
        ),
        // 64 paths at the end of input: accept holds one array at a time.
        (
            "cpp_template",
            "cpp",
            "std::vector<std::map<int, x = 1;\n".repeat(1000),
            4,
        ),
        ("rust_match_arm", "rust", "x => {\n".repeat(3000), 128),
        ("json_open", "json", r#"{"a": "b"#.repeat(2500), 128),
    ]
}

#[test]
fn error_recovery_memory() {
    common::run_on_big_stack(|| {
        for (name, dir, src, limit) in error_recovery_cases() {
            error_recovery_case(name, dir, src.as_bytes(), limit);
        }
    });
}

// A reset hands the heap chunks of a large parse to the pool all parsers
// share. A parser that takes them over as they are must build the same tree.
#[test]
fn heap_chunks_reused() {
    common::run_on_big_stack(|| {
        let src = "func f() { g(1, 2, 3) }\n".repeat(5000);
        let other = "var x = []int{1, 2, 3}\n".repeat(5000);
        let go = grammar("go");
        let (mut a, mut b) = (parser(go), parser(go));
        let want = sexp_of(&mut a, src.as_bytes());
        let n = a.heap_chunks();
        assert!(n > 2 * KEPT_HEAP_CHUNKS, "input too small: {n} chunks");
        a.reset();
        assert_eq!(a.heap_chunks(), KEPT_HEAP_CHUNKS, "after reset");
        b.parse(other.as_bytes());
        b.reset();
        assert!(
            sexp_of(&mut b, src.as_bytes()) == want,
            "tree differs on chunks another parse has used"
        );
        assert!(
            sexp_of(&mut a, src.as_bytes()) == want,
            "tree differs after the chunks went through the pool"
        );
    });
}

// A reset keeps the children slab of a large parse for the next one, and
// drops it once a parse has used a small part of it.
#[test]
fn children_slab_dropped() {
    common::run_on_big_stack(|| {
        let large = "func f() { g(1, 2, 3) }\n".repeat(20000);
        let small = b"func f() { g(1, 2, 3) }\n";
        let go = grammar("go");
        let mut p = parser(go);
        p.parse(large.as_bytes());
        let n = p.children_slab_cap();
        assert!(n > SHRINK_CHILDREN, "input too small: slab of {n} entries");
        p.reset();
        p.reset();
        assert_eq!(p.children_slab_cap(), n, "after the large parse");
        let want = sexp_of(&mut p, small);
        p.reset();
        let got = p.children_slab_cap();
        assert!(
            got < SHRINK_CHILDREN,
            "after the small parse: slab of {got} entries, want it dropped"
        );
        assert_eq!(sexp_of(&mut p, small), want, "tree differs on the new slab");
        let want_large = sexp_of(&mut parser(go), large.as_bytes());
        assert!(
            sexp_of(&mut p, large.as_bytes()) == want_large,
            "large tree differs on the regrown slab"
        );
    });
}

/// Go `stallOf`: the smallest limit that lets src parse, by bisection.
fn stall_of(lang: &'static Language, src: &[u8]) -> u32 {
    let mut p = parser(lang);
    let (mut lo, mut hi) = (1u32, 1u32 << 20);
    assert!(p.parse_budget(src, hi).is_some(), "stops at {hi}");
    while lo < hi {
        let mid = (lo + hi) / 2;
        if p.parse_budget(src, mid).is_some() {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    assert!(lo >= 3, "input too simple: stall {lo}");
    lo
}

/// An unclosed julia macro block. Under tree-sitter 0.25.0 error recovery it retried the
/// same byte without end.
const JULIA_UNCLOSED: &[u8] = b"@testset \"t0\" begin\n    @testset \"t1\" begin\n        l2";

// A stall stop in the middle of a large parse must leave nothing behind, in this parser
// or in the heap chunks it hands to the others.
#[test]
fn parse_budget_stops() {
    common::run_on_big_stack(|| {
        // 8000 unclosed julia blocks: error recovery fills many heap chunks.
        let stuck = "@testset \"t\" begin\n".repeat(8000);
        let stuck = stuck.as_bytes();
        let limit = stall_of(grammar("julia"), stuck) - 1;
        let src = "func f() { g(1, 2, 3) }\n".repeat(5000);
        let src = src.as_bytes();
        let go = grammar("go");
        let (mut a, mut b) = (Parser::new(), parser(go));
        let want = sexp_of(&mut b, src);
        // progress resets the count
        assert!(
            b.parse_budget(src, 1).is_some(),
            "clean input stopped at limit 1"
        );
        b.reset();

        a.set_language(grammar("julia")).unwrap();
        assert!(
            a.parse_budget(stuck, limit).is_none(),
            "parsed, want a stop"
        );
        assert_eq!(a.heap_chunks(), KEPT_HEAP_CHUNKS, "after the stop");
        assert!(
            sexp_of(&mut b, src) == want,
            "tree differs on another parser after the stop"
        );
        a.set_language(go).unwrap();
        assert!(
            sexp_of(&mut a, src) == want,
            "tree differs on the stopped parser"
        );
    });
}

/// The json twin of `parse_budget_stops` (plan Task 11 Step 1).
#[test]
fn parse_budget_stops_json() {
    let json = grammar("json");
    let stuck = r#"[1, 2, {"a": [3, 4}"#.repeat(200);
    let other = "[".to_string()
        + &r#"{"a": [1, 2.5, true, null, "x\n"], "b": {"c": []}},"#.repeat(500)
        + "0]";
    let mut a = parser(json);
    assert!(
        a.parse_budget(stuck.as_bytes(), 1).is_none(),
        "parsed, want a stop"
    );
    let n = a.heap_chunks();
    assert!(
        n <= KEPT_HEAP_CHUNKS,
        "after the stop: {n} chunks, want at most {KEPT_HEAP_CHUNKS}"
    );
    let want = sexp_of(&mut parser(json), other.as_bytes());
    assert!(
        sexp_of(&mut a, other.as_bytes()) == want,
        "tree differs on the stopped parser"
    );
}

/// Go `TestParseBudgetBoundary`'s body: the limit is exact, and at the limit the tree is
/// the one `parse` builds, as `render` prints it.
fn budget_boundary(lang: &'static Language, src: &[u8], render: fn(&Tree, &[u8]) -> Vec<u8>) {
    let m = stall_of(lang, src);
    let mut p = parser(lang);
    let want = render(p.parse(src).unwrap(), src);
    assert!(
        p.parse_budget(src, m - 1).is_none(),
        "limit {}: parsed, want a stop",
        m - 1
    );
    let tree = p
        .parse_budget(src, m)
        .unwrap_or_else(|| panic!("limit {m}: stopped"));
    assert!(
        render(tree, src) == want,
        "limit {m}: tree differs from Parse"
    );
}

#[test]
fn parse_budget_boundary() {
    common::run_on_big_stack(|| {
        let src = "func f() { g(1, 2, 3 }\n".repeat(100);
        budget_boundary(grammar("go"), src.as_bytes(), sexp);
    });
}

#[test]
fn parse_budget_boundary_json() {
    // treedump recurses once per level (Review Focus 2).
    common::run_on_big_stack(|| {
        let src = r#"[1, 2, {"a": [3, 4}"#.repeat(200);
        budget_boundary(grammar("json"), src.as_bytes(), dump);
    });
}

/// Go `TestParseBudgetCountStable`'s body: the count depends on the language and the
/// input only, not on what the parser did before.
fn budget_count_stable(name: &str, lang: &'static Language, src: &[u8]) {
    let large = src.repeat(2);
    let m = stall_of(lang, src);
    for prep in ["fresh", "reused", "stopped"] {
        for limit in [m - 1, m] {
            let mut p = parser(lang);
            match prep {
                "reused" => {
                    p.parse(&large);
                }
                "stopped" => {
                    p.parse_budget(&large, 1);
                }
                _ => {}
            }
            let got = p.parse_budget(src, limit).is_some();
            assert_eq!(
                got,
                limit == m,
                "{name}, {prep} parser, limit {limit} of {m}: parsed={got}"
            );
        }
    }
}

#[test]
fn parse_budget_count_stable() {
    common::run_on_big_stack(|| {
        // 17924: the count grows with the input, 8.5 per byte from here.
        budget_count_stable("kotlin_lt", grammar("kotlin"), "<".repeat(2500).as_bytes());
        budget_count_stable(
            "rust_match_arm",
            grammar("rust"),
            "x => {\n".repeat(3000).as_bytes(),
        );
        let src = r#"[1, 2, {"a": [3, 4}"#.repeat(200);
        budget_count_stable("json", grammar("json"), src.as_bytes());
    });
}

/// No limit at all.
const NO_LIMITS: Limits<'static> = Limits {
    work_per_byte: 0,
    max_stall: 0,
    cancel: None,
};

/// `testdata/fuzz/<name>` from byte `skip` on: the fuzz targets read their options from the
/// first bytes.
fn fuzz_source(name: &str, skip: usize) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("testdata/fuzz")
        .join(name);
    let data = std::fs::read(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
    data[skip..].to_vec()
}

/// A tsx source that error recovery retries without end, in tree-sitter v0.25.10 too.
const TSX_LOOP: &[u8] = b"<>{1=<a:e:a]b 0}y`:{{w(n:nosx.tpe{{}}2:){x:u;`";

/// Inputs that need more than one advance call per byte: (name, grammar, source). Error
/// recovery retries the same bytes under many stack versions.
fn hostile_inputs() -> [(&'static str, &'static str, Vec<u8>); 3] {
    [
        ("kotlin_lt", "kotlin", "<".repeat(8000).into_bytes()),
        ("cpp_template", "cpp", "a<b<(".repeat(8000).into_bytes()),
        ("tsx_attribute", "tsx", "<a b={<".repeat(8000).into_bytes()),
    ]
}

// The work cap stops a parse after at most work_per_byte advance calls per byte, and the
// stop leaves nothing behind. These inputs finish under the default cap, so the cap here is 1.
#[test]
fn parse_stops_hostile() {
    common::run_on_big_stack(|| {
        let src = "func f() { g(1, 2, 3) }\n".repeat(5000);
        let src = src.as_bytes();
        let go = grammar("go");
        let want = sexp_of(&mut parser(go), src);
        let limits = Limits {
            work_per_byte: 1,
            ..NO_LIMITS
        };
        for (name, dir, input) in hostile_inputs() {
            let mut p = parser(grammar(dir));
            assert!(
                p.parse_with(&input, &limits).is_none(),
                "{name}: parsed, want a stop"
            );
            let (work, cap) = (p.last_work(), input.len() as u64 + 2);
            assert!(work <= cap, "{name}: work {work}, cap {cap}");
            let n = p.heap_chunks();
            assert!(
                n <= KEPT_HEAP_CHUNKS,
                "{name}: {n} heap chunks after the stop"
            );
            p.set_language(go).unwrap();
            assert!(
                sexp_of(&mut p, src) == want,
                "{name}: tree differs on the stopped parser"
            );
        }
    });
}

// Issue #92: on these the time grows with the square of the input while the advance calls stay
// at 1 or 2 per byte: `f(` in R copies the children of the ERROR node again at every recovery,
// `! )` in C walks the stack again and again. The work cap counts both, so `parse` and
// `parse_budget` stop; with no limit at all they finish.
#[test]
fn parse_stops_recovery_work() {
    common::run_on_big_stack(|| {
        for (dir, unit, n) in [("r", "f(", 10_000), ("c", "! )", 5_000)] {
            let src = unit.repeat(n).into_bytes();
            let mut p = parser(grammar(dir));
            assert!(p.parse(&src).is_none(), "{dir}: parsed, want a stop");
            assert!(
                p.parse_budget(&src, 1 << 20).is_none(),
                "{dir}: parse_budget parsed, want a stop"
            );
            assert!(p.parse_budget(&src, 0).is_some(), "{dir}: no limit stopped");
            // The same shape in a small input stays under the free work.
            assert!(
                p.parse(&src[..2000]).is_some(),
                "{dir}: small input stopped"
            );
        }
    });
}

// The default work cap stops an input that error recovery retries without end, and the parser
// can be used again.
#[test]
fn parse_stops_loop() {
    let (tsx, json) = (grammar("tsx"), grammar("json"));
    let mut p = parser(tsx);
    assert!(p.parse(TSX_LOOP).is_none(), "parsed, want a stop");
    let cap = u64::from(DEFAULT_WORK_PER_BYTE) * (TSX_LOOP.len() as u64 + 1);
    assert_eq!(p.last_work(), cap + 1, "advance calls before the stop");
    let src = br#"{"a": [1, 2.5, true, null, "x"]}"#;
    let want = sexp_of(&mut parser(json), src);
    p.set_language(json).unwrap();
    assert!(
        sexp_of(&mut p, src) == want,
        "tree differs on the stopped parser"
    );
}

// The inputs that looped under tree-sitter 0.25.0 error recovery (the zig ones were fuzz
// timeouts) finish under the default cap.
#[test]
fn parse_former_loops_finish() {
    common::run_on_big_stack(|| {
        for (dir, src) in [
            ("zig", fuzz_source("budget-timeout-334e3243", 5)),
            ("zig", fuzz_source("parse-timeout-172d6bb6", 1)),
            ("julia", JULIA_UNCLOSED.to_vec()),
        ] {
            assert!(parser(grammar(dir)).parse(&src).is_some(), "{dir}: stopped");
        }
    });
}

// A cancel flag set before the parse stops it after one advance call; once cleared, the
// same parser builds the tree.
#[test]
fn parse_with_cancel_set() {
    let json = grammar("json");
    let src = br#"{"a": [1, 2.5, true, null, "x"]}"#;
    let want = sexp_of(&mut parser(json), src);
    let cancel = AtomicBool::new(true);
    let limits = Limits {
        cancel: Some(&cancel),
        ..Limits::default()
    };
    let mut p = parser(json);
    assert!(p.parse_with(src, &limits).is_none(), "parsed, want a stop");
    assert_eq!(p.last_work(), 1, "advance calls before the stop");
    cancel.store(false, Ordering::Relaxed);
    let tree = p
        .parse_with(src, &limits)
        .expect("stopped after the flag was cleared");
    assert!(
        tree.root_node().to_sexp() == want,
        "tree differs after the cancel"
    );
}

// A cancel flag set from another thread stops a parse that has no other limit. The input is
// the one `parse_stops_loop` shows to loop through advance calls.
#[test]
fn parse_with_cancel_thread() {
    common::run_on_big_stack(|| {
        let mut p = parser(grammar("tsx"));
        let cancel = AtomicBool::new(false);
        let limits = Limits {
            cancel: Some(&cancel),
            ..NO_LIMITS
        };
        std::thread::scope(|s| {
            s.spawn(|| {
                std::thread::sleep(Duration::from_millis(50));
                cancel.store(true, Ordering::Relaxed);
            });
            assert!(p.parse_with(TSX_LOOP, &limits).is_none(), "parsed");
        });
    });
}

// A skip over an error can take a whole advance call to the end of the source, with a run of the
// scanner at every step. A cancel flag set in the middle of it, here by the logger, stops it there.
#[test]
fn parse_with_cancel_in_skip() {
    let cancel = Arc::new(AtomicBool::new(false));
    let steps = Arc::new(Mutex::new(0));
    let mut p = parser(grammar("dm"));
    let (flag, count) = (Arc::clone(&cancel), Arc::clone(&steps));
    p.set_logger(Some(Box::new(move |_, m: &[u8]| {
        if m == b"skip_unrecognized_character" {
            flag.store(true, Ordering::Relaxed);
        } else if m.starts_with(b"lex_internal") && flag.load(Ordering::Relaxed) {
            *count.lock().unwrap() += 1;
        }
    })));
    let limits = Limits {
        cancel: Some(&cancel),
        ..NO_LIMITS
    };
    let src = "a ".repeat(1000);
    assert!(p.parse_with(src.as_bytes(), &limits).is_none(), "parsed");
    assert!(cancel.load(Ordering::Relaxed), "no skip");
    assert_eq!(*steps.lock().unwrap(), 0, "steps after the cancel");

    // The stop leaves nothing of the skip behind.
    p.set_logger(None);
    let want = sexp_of(&mut parser(grammar("dm")), src.as_bytes());
    assert!(sexp_of(&mut p, src.as_bytes()) == want, "tree differs");
}

/// Work and time of one parse with no limit, which must finish: (work, length, ns).
fn census_parse(p: &mut Parser, src: &[u8], name: &str) -> (u64, u64, u128) {
    let start = Instant::now();
    assert!(p.parse_with(src, &NO_LIMITS).is_some(), "{name}: stopped");
    let ns = start.elapsed().as_nanos();
    (p.last_work(), src.len() as u64, ns)
}

/// Peak resident memory of the process in kB, from `VmHWM` in `/proc/self/status`; 0 where
/// there is no such file.
fn vm_hwm_kb() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    status
        .lines()
        .find_map(|l| l.strip_prefix("VmHWM:"))
        .and_then(|v| v.trim().trim_end_matches("kB").trim().parse().ok())
        .unwrap_or(0)
}

/// Parses `src` under work_per_byte 1, 2, 4 and on, until it finishes, a step takes over
/// 20 s or 2 GB, or work_per_byte reaches 2^20.
fn census_hostile(name: &str, lang: &'static Language, src: &[u8]) {
    let mut k = 1u32;
    loop {
        // Peak memory counts from here (Linux; elsewhere the write fails and is ignored).
        let _ = std::fs::write("/proc/self/clear_refs", "5");
        let mut p = parser(lang);
        let limits = Limits {
            work_per_byte: k,
            ..NO_LIMITS
        };
        let start = Instant::now();
        let done = p.parse_with(src, &limits).is_some();
        let ms = start.elapsed().as_millis();
        let kb = vm_hwm_kb();
        println!(
            "census hostile {name}: per_byte {k} work {} finished {done} ms {ms} vmhwm_kb {kb}",
            p.last_work()
        );
        if done || ms > 20_000 || kb > 2 << 20 || k >= 1 << 20 {
            break;
        }
        k *= 2;
    }
}

// The work of every input that must finish, and where a cap stops the hostile ones.
// The regress corpus and the inputs other tests unwrap `parse` on set DEFAULT_WORK_PER_BYTE;
// ns per work shows whether the unit follows CPU time. Run it in release with `--ignored
// --nocapture`.
#[test]
#[ignore]
fn work_census() {
    common::run_on_big_stack(|| {
        for dir in common::DIRS {
            let mut p = parser(grammar(dir));
            let mut max_work = (0u64, String::new(), 0u64);
            let mut max_per_byte = (0u64, String::new(), 0u64);
            let (mut total_work, mut total_ns) = (0u64, 0u128);
            for golden in common::goldens(dir) {
                let name = golden.file_stem().unwrap().to_string_lossy().into_owned();
                let src = std::fs::read(golden.with_extension("")).unwrap();
                let (work, len, ns) = census_parse(&mut p, &src, &name);
                total_work += work;
                total_ns += ns;
                if work > max_work.0 {
                    max_work = (work, name.clone(), len);
                }
                let per_byte = work.div_ceil(len + 1);
                if per_byte > max_per_byte.0 {
                    max_per_byte = (per_byte, name, len);
                }
            }
            println!(
                "census regress {dir}: max_work {} {} {}; max_per_byte {} {} {}; ns_per_work {}",
                max_work.0,
                max_work.1,
                max_work.2,
                max_per_byte.0,
                max_per_byte.1,
                max_per_byte.2,
                total_ns / u128::from(total_work.max(1))
            );
        }

        let go = "func f() { g(1, 2, 3) }\n";
        let mut suite: Vec<(&str, &str, String)> = vec![
            ("go_5000", "go", go.repeat(5000)),
            ("go_20000", "go", go.repeat(20000)),
            (
                "go_deep",
                "go",
                "func f() {".to_string() + &"g(".repeat(10000),
            ),
            (
                "go_deep_lines",
                "go",
                "func f() {".to_string() + &"g(".repeat(10000) + &go.repeat(20000),
            ),
            (
                "go_budget_boundary",
                "go",
                "func f() { g(1, 2, 3 }\n".repeat(100),
            ),
            (
                "json_budget_boundary",
                "json",
                r#"[1, 2, {"a": [3, 4}"#.repeat(200),
            ),
        ];
        for (name, dir, src, _) in error_recovery_cases() {
            suite.push((name, dir, src));
        }
        for (name, dir, src) in suite {
            let (work, len, ns) = census_parse(&mut parser(grammar(dir)), src.as_bytes(), name);
            println!(
                "census suite {name}: work {work} len {len} per_byte {}; ns_per_work {}",
                work.div_ceil(len + 1),
                ns / u128::from(work.max(1))
            );
        }

        for (name, dir, src) in hostile_inputs() {
            census_hostile(name, grammar(dir), &src);
        }
    });
}

// A deep stack's slabs go to the free lists at reset, as children slabs, and
// a warm parser takes them back.
#[test]
fn stack_slabs_dropped() {
    common::run_on_big_stack(|| {
        let deep = "func f() {".to_string() + &"g(".repeat(10000);
        let small = b"func f() { g(1, 2, 3) }\n";
        let go = grammar("go");
        let want = sexp_of(&mut parser(go), deep.as_bytes());
        let mut p = parser(go);
        p.parse(deep.as_bytes());
        let n = p.stack_slab_cap();
        assert!(
            n > SHRINK_NODES,
            "input too shallow: stack slab of {n} entries"
        );
        p.parse(small);
        p.reset();
        let n = p.stack_slab_cap();
        assert!(
            n <= SHRINK_NODES,
            "after the small parse: stack slab of {n} entries, want it dropped"
        );
        assert!(
            sexp_of(&mut p, deep.as_bytes()) == want,
            "deep tree differs on the pooled slabs"
        );
    });
}

// After a huge input gives up its slabs, a small parse takes slabs of
// at most 4 times its need.
#[test]
fn small_parse_takes_small_slabs() {
    common::run_on_big_stack(|| {
        let huge = "func f() {".to_string()
            + &"g(".repeat(10000)
            + &"func f() { g(1, 2, 3) }\n".repeat(20000);
        let small = b"func f() { g(1, 2, 3) }\n";
        let mut p = parser(grammar("go"));
        p.parse(huge.as_bytes());
        assert!(
            p.children_slab_cap() > SHRINK_CHILDREN && p.stack_slab_cap() > SHRINK_NODES,
            "input too small: slabs of {} and {} entries",
            p.children_slab_cap(),
            p.stack_slab_cap()
        );
        p.parse(small);
        p.reset(); // the huge slabs are given up here
        p.parse(small);
        let n = p.children_slab_cap();
        assert!(
            n <= 4 * 4096,
            "children slab of {n} entries for a small parse"
        );
        let n = p.stack_slab_cap();
        assert!(n <= 4 * 64, "stack slab of {n} entries for a small parse");
    });
}

// Parsers on 8 threads pass slabs through the shared free lists. Each tree
// must be the one a lone parser builds.
#[test]
fn slabs_across_parsers() {
    common::run_on_big_stack(|| {
        let line = "func f() { g(1, 2, 3) }\n";
        let inputs: [String; 5] = [
            "func f() {".to_string() + &"g(".repeat(3000),
            line.repeat(8000),
            line.to_string(),
            "package p\nvar x = [...]int{1, 2, 3}\n".to_string(),
            "func f() {".to_string() + &"g(".repeat(9000) + &line.repeat(3000),
        ];
        let go = grammar("go");
        let mut lone = parser(go);
        let want: Vec<String> = inputs
            .iter()
            .map(|src| sexp_of(&mut lone, src.as_bytes()))
            .collect();
        std::thread::scope(|s| {
            for g in 0..8 {
                let (inputs, want) = (&inputs, &want);
                std::thread::Builder::new()
                    .stack_size(256 << 20)
                    .spawn_scoped(s, move || {
                        let mut p = parser(go);
                        for i in 0..3 * inputs.len() {
                            let k = (i + g) % inputs.len();
                            assert!(
                                sexp_of(&mut p, inputs[k].as_bytes()) == want[k],
                                "thread {g}: input {k} differs"
                            );
                            std::thread::yield_now();
                        }
                    })
                    .expect("spawn");
            }
        });
    });
}

/// Plan Task 11 Step 1: C cuts log messages at 1,023 bytes, which can split a character.
#[test]
fn log_lines_cut_at_1023() {
    let json = grammar("json");
    let long = "\u{e9}".repeat(1000);
    let mut names = json.tables.symbol_names.to_vec();
    let i = names
        .iter()
        .position(|n| *n == "[")
        .expect("json has a [ token");
    names[i] = Box::leak(long.clone().into_boxed_str());
    let lang: &'static Language = Box::leak(Box::new(Language::new(LanguageTables {
        symbol_names: Box::leak(names.into_boxed_slice()),
        ..json.tables
    })));
    let mut p = parser(lang);
    let log = collect(&mut p);
    p.parse(b"[1]");
    let full = format!("lexed_lookahead sym:{long}, size:1").into_bytes();
    let log = log.lock().unwrap();
    for (_, m) in log.iter() {
        assert!(m.len() <= 1023, "message of {} bytes", m.len());
    }
    assert!(
        log.iter()
            .any(|(t, m)| *t == LogType::Parse && m[..] == full[..1023]),
        "no lexed_lookahead message cut at 1,023 bytes"
    );
}

/// Review Focus 1: a kind named after a parse is not in that tree's mask bits; the next
/// parse has it.
#[test]
fn kind_mask_after_parse() {
    // A fresh copy: its kind bits are this test's alone.
    let lang: &'static Language = Box::leak(Box::new(Language::new(grammar("json").tables)));
    let mut p = parser(lang);
    let src = br#"{"a":1}"#;
    let tree = p.parse(src).unwrap();
    let mask = lang.kind_mask(&["pair"]);
    let mut n = 0;
    tree.root_node().preorder_mask(mask, |_| {
        n += 1;
        true
    });
    assert_eq!(n, 0, "the tree built before kind_mask");
    let tree = p.parse(src).unwrap();
    tree.root_node().preorder_mask(mask, |_| {
        n += 1;
        true
    });
    assert_eq!(n, 1, "the tree built after kind_mask");
}

/// Asserts that `child(child_count)` and `field_name_for_child(child_count)` are `None` on
/// `n`; returns its named_child_count and the kinds of its named_children.
fn named_kids(n: Node<'_>) -> (u32, Vec<&'static str>) {
    let cc = n.child_count();
    assert!(n.child(cc).is_none(), "child(child_count)");
    assert!(n.field_name_for_child(cc).is_none(), "field(child_count)");
    let mut kids = Vec::new();
    n.named_children(&mut kids);
    (
        n.named_child_count(),
        kids.iter().map(|k| k.kind()).collect(),
    )
}

/// The dump of `src` (python) equals `testdata/fuzz/<golden>`, the Go gsdump (gositter v0.2.0)
/// dump of the same source.
fn python_dump_is_go(src: &[u8], golden: &str) {
    let want = fuzz_source(golden, 0);
    let got = dump(parser(grammar("python")).parse(src).unwrap(), src);
    assert!(got == want, "{golden}: the dump differs from Go");
}

/// #62, a fuzz input: tree-sitter's named_child descends into a visible anonymous child (an
/// ERROR extra in python's "not in" alias), whose named nodes named_child_count does not
/// count. As in C and Go: the root's named_child(27) is a node, and the dump has an OOB= line.
#[test]
fn named_child_past_count_fuzz() {
    common::run_on_big_stack(|| {
        let src = fuzz_source("parse-oob-3ae5239f", 1);
        let mut p = parser(grammar("python"));
        let root = p.parse(&src).unwrap().root_node();
        assert_eq!(root.kind(), "ERROR");
        let (ncc, kids) = named_kids(root);
        assert_eq!((ncc, kids.len()), (27, 29));
        let past = root
            .named_child(27)
            .map(|n| (n.kind(), n.start_byte(), n.end_byte()));
        assert_eq!(past, Some(("identifier", 645, 646)));
        python_dump_is_go(&src, "parse-oob-3ae5239f.go.dump");
    });
}

/// #62 on a valid source: the comment inside "not in" is one of comparison_operator's
/// named_children, one more than its named_child_count, as in C and Go.
#[test]
fn named_child_past_count_not_in_comment() {
    let src = fuzz_source("notin-comment.py", 0);
    let mut p = parser(grammar("python"));
    let tree = p.parse(&src).unwrap();
    let mut op = None;
    tree.root_node().preorder(|n| {
        if n.kind() == "comparison_operator" {
            op = Some(n);
        }
        true
    });
    let (ncc, kids) = named_kids(op.unwrap());
    assert_eq!(ncc, 2);
    assert_eq!(kids, ["identifier", "comment", "identifier"]);
    python_dump_is_go(&src, "notin-comment.py.go.dump");
}

// Issue #90: the Erlang scanner walked a run of quotes, or the rest of the file after an
// opening without an end, from every position, so these took minutes.
#[test]
fn erlang_quotes_time() {
    common::run_on_big_stack(|| {
        let n = 1 << 18;
        let run = vec![b'"'; n];
        let run_newline = [&run[..n / 2], b"\n", &b"a.\n".repeat(n / 6)].concat();
        let openers = b"x = \"\"\"\n".repeat(n / 8);
        for src in [run, run_newline, openers] {
            let start = Instant::now();
            assert!(parser(grammar("erlang")).parse(&src).is_some(), "stopped");
            let took = start.elapsed();
            assert!(took < Duration::from_secs(10), "took {took:?}");
        }
    });
}

// With a logger the Erlang scanner walks all the text, as C does; without one it jumps over
// what it has seen. The trees are the same, on one parser for every input.
#[test]
fn erlang_quotes_skip_as_walk() {
    common::run_on_big_stack(|| {
        const PARTS: [&[u8]; 9] = [
            b"\"",
            b"\"\"\"",
            b"\"\"\"\"",
            b"\n",
            b" ",
            b"~s",
            b"a",
            b".",
            b"x = ",
        ];
        let erlang = grammar("erlang");
        let (mut skipping, mut walking) = (parser(erlang), parser(erlang));
        walking.set_logger(Some(Box::new(|_, _| {})));
        let mut x = 1u32;
        let mut next = |n: usize| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x as usize % n
        };
        for i in 0..2000 {
            let mut src = Vec::new();
            for _ in 0..next(60) {
                src.extend_from_slice(PARTS[next(PARTS.len())]);
            }
            let got = skipping.parse(&src).map(|t| dump(t, &src));
            let want = walking.parse(&src).map(|t| dump(t, &src));
            assert!(
                got.is_some() && got == want,
                "input {i}: {}",
                src.escape_ascii()
            );
        }
    });
}

// The Blood scanner read the rest of the file from every raw string without an end, so these
// took minutes. `1r#"` reaches the scanner as `r#"` does.
#[test]
fn blood_raw_strings_time() {
    common::run_on_big_stack(|| {
        let n = 1 << 18;
        for unit in ["f(r#\")\n", "1r#\"\n", "r#\"\"x\n"] {
            let src = format!("fn a() {{\n{}}}\n", unit.repeat(n / unit.len()));
            let start = Instant::now();
            assert!(
                parser(grammar("blood")).parse(src.as_bytes()).is_some(),
                "stopped"
            );
            let took = start.elapsed();
            assert!(took < Duration::from_secs(10), "{unit:?} took {took:?}");
        }
    });
}

// With a logger the Blood scanner walks all the text, as C does; without one it jumps over
// what it has seen. The trees are the same, on one parser for every input.
#[test]
fn blood_raw_strings_skip_as_walk() {
    common::run_on_big_stack(|| {
        const PARTS: [&[u8]; 11] = [
            b"r\"",
            b"r#\"",
            b"r##\"",
            b"\"",
            b"\"#",
            b"\"##",
            b"\n",
            b"1",
            b"f(",
            b")",
            b"fn a() {",
        ];
        let blood = grammar("blood");
        let (mut skipping, mut walking) = (parser(blood), parser(blood));
        walking.set_logger(Some(Box::new(|_, _| {})));
        let mut x = 1u32;
        let mut next = |n: usize| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x as usize % n
        };
        for i in 0..2000 {
            let mut src = Vec::new();
            for _ in 0..next(60) {
                src.extend_from_slice(PARTS[next(PARTS.len())]);
            }
            let got = skipping.parse(&src).map(|t| dump(t, &src));
            let want = walking.parse(&src).map(|t| dump(t, &src));
            assert!(
                got.is_some() && got == want,
                "input {i}: {}",
                src.escape_ascii()
            );
        }
    });
}

/// Runs `f` on a thread with 2 MiB of stack, what `std::thread::spawn` gives a caller.
fn run_on_default_stack(f: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(2 << 20)
        .spawn(f)
        .unwrap()
        .join()
        .unwrap();
}

// Every merge of two stack versions puts a link on top of the last one, so releasing the stack
// walks a chain as long as the source. It must not recurse: a stack overflow aborts the process.
#[test]
fn stack_release_deep_small_stack() {
    run_on_default_stack(|| {
        let src = "#ifndef ".to_string() + &"{ -".repeat(40_000);
        assert!(parser(grammar("c")).parse(src.as_bytes()).is_some());
    });
}

// Two stack versions that ran side by side over the whole source and then merge: the merge of
// their nodes goes down the whole stack and must not recurse.
#[test]
fn stack_merge_deep_small_stack() {
    run_on_default_stack(|| {
        for (dir, src) in [
            (
                "fortran",
                "private use abstract ".to_string() + &"b\n!= ...".repeat(20_000),
            ),
            ("php", "<?php $a".to_string() + &"\n#".repeat(50_000)),
        ] {
            let parsed = parser(grammar(dir)).parse(src.as_bytes()).is_some();
            assert!(parsed, "{dir}: stopped");
        }
    });
}

// Hidden nodes that nest as deep as the source is long, with an inherited field.
#[test]
fn child_by_field_deep_small_stack() {
    run_on_default_stack(|| {
        let src = "#+".repeat(20_000) + &"A . ".repeat(20_000);
        let mut p = parser(grammar("commonlisp"));
        let root = p.parse(src.as_bytes()).unwrap().root_node();
        assert!(!root.has_error());
        for name in &root.language().tables.field_names[1..] {
            assert!(root.child_by_field_name(name).is_none(), "{name}");
        }
    });
}

// A reduction tried to merge with every stack version, and the halted ones pile up with the
// length of this source. The time is measured against an ordinary source, so that a busy machine
// slows both: it was about 85 times as long, and is about 10 times now.
#[test]
fn halted_versions_time() {
    common::run_on_big_stack(|| {
        let time = |src: &str| {
            let start = Instant::now();
            let parsed = parser(grammar("swift")).parse(src.as_bytes()).is_some();
            (start.elapsed().as_secs_f64(), parsed)
        };
        let plain = "let a = b\n".repeat(80_000);
        let src = "filePath \n inout ".to_string() + &"->-= ".repeat(1200);
        let mut ratios = vec![];
        let fast = (0..3).any(|_| {
            let (base, parsed) = time(&plain);
            assert!(parsed);
            ratios.push(time(&src).0 / base);
            ratios[ratios.len() - 1] < 30.0
        });
        assert!(fast, "times as long as the ordinary source: {ratios:?}");
    });
}

// A valid source with a scanner state of about 1 KB, which changes at every token of the empty
// strings. The tokens alternate between a few states, so the states must not take a multiple of
// the source (7 MB of the Ruby source filled the slab of 2^32 bytes, and parse panicked). In
// Python the states differ only in a quote in the middle, between the quotes of the f-strings and
// the indents.
#[test]
fn external_states_memory() {
    let ruby = "\"#{".repeat(200) + &"\"\" ".repeat(30_000) + &"}\"".repeat(200);
    let indent = |n| " ".repeat(n);
    let ifs: String = (0..300).map(|n| indent(n) + "if a:\n").collect();
    let strings = "f\"{".repeat(8) + &"\"\" '' ".repeat(20_000) + &"}\"".repeat(8);
    let python = ifs + &indent(300) + &strings + "\n";
    for (dir, src) in [("ruby", ruby), ("python", python)] {
        let mut p = parser(grammar(dir));
        let tree = p.parse(src.as_bytes()).unwrap();
        assert!(!tree.root_node().has_error(), "{dir}");
        let (n, max) = (p.ext_slab_cap(), 64 * src.len());
        assert!(
            n < max,
            "{dir}: {n} bytes of states for {} of source",
            src.len()
        );
    }
}

// No word is a token in the error state of dm, so the lexer skips to the end of the line, and
// it did that again at every word: this took 15 s.
#[test]
fn dm_words_time() {
    common::run_on_big_stack(|| {
        let src = "a ".repeat(32_000);
        let start = Instant::now();
        parser(grammar("dm")).parse(src.as_bytes());
        let took = start.elapsed();
        assert!(took < Duration::from_secs(5), "took {took:?}");
    });
}

// With a logger the lexer takes every step of every skip over an error, as C does; without one
// it jumps to where an earlier skip ended. The trees are the same, on one parser for every input.
#[test]
fn error_skips_as_walk() {
    common::run_on_big_stack(|| {
        const PARTS: [&[u8]; 16] = [
            b"a ",
            b"a ",
            b"a ",
            b"\xff",
            b"\xe2\x82",
            "\u{e9}".as_bytes(),
            b"\n",
            b"\n    ",
            b"\"",
            b"'",
            b"(",
            b"}",
            b"\\",
            b"$",
            b"#{",
            b"/*",
        ];
        for dir in common::DIRS {
            skip_and_walk(dir, &PARTS, 100, 60);
        }
    });
}

/// `start`, `unit` repeated up to `n` bytes, then `end` parses within 10 s, with any tree. The
/// parse has its own thread: one that never returns fails the test and does not hang it.
fn parses_in_time(dir: &'static str, start: &str, unit: &str, n: usize, end: &str) {
    let src = format!("{start}{}{end}", unit.repeat(n / unit.len()));
    let (done, parsed) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(move || {
            let parsed = parser(grammar(dir)).parse(src.as_bytes()).is_some();
            done.send(parsed)
        })
        .unwrap();
    let parsed = parsed.recv_timeout(Duration::from_secs(10));
    let cut = |s: &str| s.chars().take(40).collect::<String>();
    let (start, end) = (cut(start), cut(end));
    assert_eq!(parsed, Ok(true), "{dir}: {start:?} {unit:?} {end:?}");
}

// The Kotlin scanner skips an annotation on a new line up to a space, in one loop where a
// constructor can follow and in another where a getter can. C does not test for the end of input
// in them, so these never returned, and no limit or cancel flag stopped them.
#[test]
fn kotlin_annotation_at_end_of_input() {
    for src in [
        "class A\n@B",
        "val x: Int\n@B",
        "val x = 1\n@B(",
        "val x = 1\n@B(1)",
    ] {
        parses_in_time("kotlin", "", src, src.len(), "");
    }
}

// The scanners below read the same text again from every later place that they were called at:
// the rest of the file after an opener without an end, or a run of comments or blank lines. Each
// of these took from 10 s to minutes.

#[test]
fn bash_rescan_time() {
    // In error recovery, for an expansion word.
    parses_in_time("bash", "", "|{", 1 << 18, "");
    parses_in_time("bash", "", "|(", 1 << 18, "");
    parses_in_time("bash", "", "[[ a =~ ( [] ()\n", 1 << 18, "");
    parses_in_time("bash", "", "${a#(", 1 << 17, "");
}

#[test]
fn scala_rescan_time() {
    let case = "object A {\n  def f(x: Int) = x match\n    case 1 =>\n      a\n";
    parses_in_time("scala", case, "// c\n", 1 << 18, "      b\n}\n");
    parses_in_time("scala", "", "]<", 1 << 18, "");
}

#[test]
fn swift_rescan_time() {
    for unit in ["a /* b\n", "a /* /*b*/\n", "#", "a ##\"b\n"] {
        parses_in_time("swift", "", unit, 1 << 18, "");
    }

    // In error recovery, from each `#`.
    let hashes = "#".repeat(1 << 16);
    parses_in_time("swift", &hashes, "\"", 1, &"x".repeat(1 << 16));
}

#[test]
fn kotlin_rescan_time() {
    parses_in_time("kotlin", "", "/* a\n", 1 << 18, "");
    let class = "class A {\n var x = 1\n";
    parses_in_time("kotlin", class, " set(a\n", 1 << 17, "");
}

#[test]
fn ruby_rescan_time() {
    parses_in_time("ruby", "", "x = %q(\n", 1 << 18, "");
    parses_in_time("ruby", "", "x = %q( () \n", 1 << 18, "");
}

#[test]
fn julia_rescan_time() {
    parses_in_time("julia", "", "'&\n", 8_000, "");
    parses_in_time("julia", "", "#= a\n", 1 << 16, "");
}

#[test]
fn python_rescan_time() {
    parses_in_time("python", "def f():\n  pass\n", "#\n", 1 << 17, "");
    parses_in_time("python", "x = 1 ", "\\\n", 1 << 17, "");
}

#[test]
fn dm_rescan_time() {
    parses_in_time("dm", "/obj\n", "//a\n", 1 << 18, "");
    parses_in_time("dm", "/obj\n", "/*a*/\n", 1 << 18, "");
}

#[test]
fn lua_rescan_time() {
    parses_in_time("lua", "", ")", 1 << 17, "");
}

#[test]
fn elixir_rescan_time() {
    parses_in_time("elixir", "", "\n ", 1 << 18, "");
}

#[test]
fn php_rescan_time() {
    parses_in_time("php", "<?php $a\n", "//a\n", 1 << 19, "");
}

#[test]
fn sql_rescan_time() {
    let params: Vec<String> = (1..40_000).map(|i| format!("${i}")).collect();
    let src = format!("select {}", params.join(","));
    parses_in_time("sql", "", &src, src.len(), "");
}

#[test]
fn rust_rescan_time() {
    parses_in_time("rust", "fn a() {\n", "f(r#\")\n", 1 << 19, "");
}

#[test]
fn r_rescan_time() {
    parses_in_time("r", "", "r\"-(a)\n", 1 << 18, "");
}

#[test]
fn hcl_rescan_time() {
    parses_in_time("hcl", "a = \"", "\n", 1 << 17, "");
}

#[test]
fn javascript_rescan_time() {
    for dir in ["javascript", "typescript", "tsx"] {
        parses_in_time(dir, "a", "\n//c", 1 << 18, "\n.b");
        parses_in_time(dir, "a", "\n/*c*/", 1 << 18, "\n.b");
        parses_in_time(dir, "a\n", "/*c*/", 1 << 18, "\n.b");
        // Each scan gets to the end of the text after the last line break too.
        let blank = format!("{}.b", " ".repeat(1 << 17));
        parses_in_time(dir, "a", "\n/*c*/", 1 << 17, &blank);
    }

    parses_in_time("javascript", "a", "/*c*/", 1 << 18, "\n.b");
    parses_in_time("javascript", "a", "/*c*/ ", 1 << 18, "\n.b");
    parses_in_time("javascript", "a", "\r//c\r", 1 << 18, ".b");
}

/// With a logger the lexer and the scanners walk all the text, as C does; without one they jump over
/// what they have seen. The trees are the same, on one parser for every input, which is
/// fewer than `most` of `parts`.
fn skip_and_walk(dir: &str, parts: &[impl AsRef<[u8]>], inputs: usize, most: usize) {
    let (mut skipping, mut walking) = (parser(grammar(dir)), parser(grammar(dir)));
    walking.set_logger(Some(Box::new(|_, _| {})));
    let mut x = 1u32;
    let mut next = |n: usize| {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        x as usize % n
    };
    for i in 0..inputs {
        let mut src = Vec::new();
        for _ in 0..next(most) {
            src.extend_from_slice(parts[next(parts.len())].as_ref());
        }
        let got = skipping.parse(&src).map(|t| dump(t, &src));
        let want = walking.parse(&src).map(|t| dump(t, &src));
        assert!(got == want, "{dir} input {i}: {}", src.escape_ascii());
    }
}

fn skips_as_walks(dir: &'static str, parts: &'static [&'static str]) {
    common::run_on_big_stack(move || skip_and_walk(dir, parts, 5000, 40));
}

#[test]
fn bash_skips_as_walks() {
    skips_as_walks(
        "bash",
        &[
            "|", "{", "}", "(", ")", "$", "$a", "${a", "${a#", "${a:-", "'", "\"", "\\", " ", "\n",
            "a", "é", "\0", ";",
        ],
    );
    skips_as_walks(
        "bash",
        &[
            "[[ a =~ ", "[[ a == ", "(", ")", "[", "]", "{", "}", "'", "\\", "\\'{", " ", "\n",
            "a", "$", "/", "${a#", " ]]", "\0",
        ],
    );
}

#[test]
fn scala_skips_as_walks() {
    skips_as_walks(
        "scala",
        &[
            "x match\n",
            "  case 1 =>\n",
            "    a\n",
            "      b\n",
            "// c\n",
            "  // c /* \n",
            "/*",
            "*/",
            "/* c */",
            "\n",
            " ",
            "}",
            "object A {\n",
            "  def f =\n",
            "]",
            "\"",
            "\\",
            "$",
            "é",
            "\0",
        ],
    );
}

#[test]
fn swift_skips_as_walks() {
    skips_as_walks(
        "swift",
        &[
            "a", "/*", "*/", "*", "/", "//", "\n", " ", "#", "##", "\"", "\\", "(", ")", "\\#(",
            "\"#", "\"##", "\\##(", "###", "é", "\0", ";",
        ],
    );
}

#[test]
fn kotlin_skips_as_walks() {
    skips_as_walks(
        "kotlin",
        &[
            "a",
            "/*",
            "*/",
            "*",
            "/",
            "//",
            "\n",
            " ",
            "class A {\n",
            "var x = 1\n",
            " set(",
            ")",
            " get(",
            "@B",
            "(",
            "}",
            "é",
            "\0",
        ],
    );
}

#[test]
fn ruby_skips_as_walks() {
    skips_as_walks(
        "ruby",
        &[
            "x = ", "%q(", "%Q(", "%w(", "%(", "%q[", "%q|", "(", ")", "]", "|", "\\", "#", "#{",
            "#@", "#$", "@", "}", "'", "\"", " ", "\n", "a", "é", "\0",
        ],
    );
}

#[test]
fn julia_skips_as_walks() {
    skips_as_walks(
        "julia",
        &[
            "#=", "=#", "#", "=", "'", "&", "\n", " ", "a", "\"", "\"\"\"", "`", "```", "raw\"",
            "$", "$(", ")", "\\", "é", "\0",
        ],
    );
}

#[test]
fn python_skips_as_walks() {
    skips_as_walks(
        "python",
        &[
            "#", "# a\n", "  # b\n", "\n", "\n  ", "\n    ", "\t", "\\\n", "\\", "\r\n", "if a:",
            "x = 1", "pass", "(", ")", "'", "f\"", "\"\"\"", "{", "}", "é", "\0",
        ],
    );
}

#[test]
fn dm_skips_as_walks() {
    skips_as_walks(
        "dm",
        &[
            "//", "// a\n", "  // b\n", "/*", "*/", "/* a */", "\n", "\n\t", "\n\t\t", "\\\n",
            "\\", "/obj", "a", " = 1", "#if", "#endif", "\"", "[", "]", "{", "}", "é", "\0",
        ],
    );
}

#[test]
fn lua_skips_as_walks() {
    skips_as_walks(
        "lua",
        &[
            "[[", "]]", "[=[", "]=]", "[==[", "]==]", "]", "=", "--", "--[[", "x = ", ")", "\n",
            "a", "\0",
        ],
    );
}

#[test]
fn elixir_skips_as_walks() {
    skips_as_walks(
        "elixir",
        &[
            "\n", " ", "\r\n", "\t", "x", "do", "end", "#", "+", "|>", "not in", "\"", "\"\"\"",
            "é",
        ],
    );
}

#[test]
fn php_skips_as_walks() {
    skips_as_walks(
        "php",
        &[
            "<?php ", "?>", "$a", "//", "//a\n", "\n", " ", "/", "/*", "*/", "#", ";", "+", "<<<A",
            "A", "\"", "é", "\0",
        ],
    );
}

#[test]
fn sql_skips_as_walks() {
    skips_as_walks(
        "sql",
        &[
            "select ", "$", "$1", "$2", "$$", "$a$", "$b$", ",", " ", "\n", ";", "é", "\u{124}",
            "\0",
        ],
    );
}

#[test]
fn rust_skips_as_walks() {
    skips_as_walks(
        "rust",
        &[
            "fn a() {\n",
            "f(",
            "r\"",
            "r#\"",
            "r##\"",
            "\"",
            "\"#",
            "\"##",
            "#",
            ")",
            "}",
            "\n",
            "1",
            "\0",
        ],
    );
}

#[test]
fn r_skips_as_walks() {
    skips_as_walks(
        "r",
        &[
            "f(", "r\"(", "r\"-(", "r'[", ")\"", ")-\"", "]'", ")", "-", "\"", "{", "}", "\n", " ",
            "a", "\0",
        ],
    );
}

#[test]
fn hcl_skips_as_walks() {
    skips_as_walks(
        "hcl",
        &[
            "a = ", "\"", "\n", " ", "\t", "${", "}", "%{", "<<A\n", "A\n", "\\", "b", "{", "\0",
        ],
    );
}

#[test]
fn javascript_skips_as_walks() {
    for dir in ["javascript", "typescript", "tsx"] {
        skips_as_walks(
            dir,
            &[
                "a", "b ? c", "?", ":", "\n", " ", "//", "//c\n", "/*", "*/", "/*c*/", "/*\n*/",
                "*", "/", ".", ";", "}", "{", ",", "\r", "//c\r", "\u{2028}", "\0",
            ],
        );
    }
}
