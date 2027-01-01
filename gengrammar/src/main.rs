//! gengrammar --lock <file> --src <dir> --out <dir> [name ...]
//! gengrammar --lock <file> --src <dir> --oracle <dir> [name ...]
//!
//! The first form also writes `<g>/lex.rs` and the `language()` of `<g>/mod.rs` for every grammar.
//! The second form compares the tables with the dump of gositter's own Go tables (`oracle.rs`).
//!
//! `--src` holds the grammar modules in the Go module cache layout
//! (`<module>@<version>/<dir>/parser.c`), as the `gen-src` stage of ci/Dockerfile unpacks them.
//! Flow as gositter `cmd/gengrammar/main.go:36-115`.

use std::path::{Path, PathBuf};
use std::process::exit;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use gengrammar::blob::{check_language, write_blob};
use gengrammar::lexgen::emit_lex;
use gengrammar::lock::{LockEntry, check_sum, parse_lock};
use gengrammar::oracle::check_grammar;
use gengrammar::parse::parse_grammar;
use gengrammar::rust::{header, mod_rs};

const THREADS: usize = 4;

struct Args {
    lock: String,
    src: PathBuf,
    out: PathBuf,
    oracle: Option<PathBuf>,
    names: Vec<String>,
}

fn die(msg: &str) -> ! {
    eprintln!("gengrammar: {msg}");
    exit(1)
}

fn args() -> Args {
    let (mut lock, mut src, mut out) = (
        "grammars/grammars.lock".to_string(),
        None,
        PathBuf::from("grammars"),
    );
    let (mut names, mut oracle) = (Vec::new(), None);
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        let mut val = |name: &str| {
            it.next()
                .unwrap_or_else(|| die(&format!("{name} needs a value")))
        };
        match a.as_str() {
            "--lock" => lock = val("--lock"),
            "--src" => src = Some(PathBuf::from(val("--src"))),
            "--out" => out = PathBuf::from(val("--out")),
            "--oracle" => oracle = Some(PathBuf::from(val("--oracle"))),
            _ if a.starts_with('-') => die(&format!("unknown flag {a}")),
            _ => names.push(a),
        }
    }
    let src = src.unwrap_or_else(|| die("--src is required"));
    Args {
        lock,
        src,
        out,
        oracle,
        names,
    }
}

/// Generates one grammar and returns the sha256 of its parser.c.
fn generate(l: &LockEntry, src: &Path, out: &Path) -> Result<String, String> {
    let path = l.parser_c(src);
    let text = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let sum = check_sum(&text, &l.sum)?;
    let src = std::str::from_utf8(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut g = parse_grammar(src).map_err(|e| e.0)?;
    let info = check_language(&mut g).map_err(|e| e.0)?;
    let blob = write_blob(&g, &info);
    let rs = mod_rs(&header(l, &sum), &g, &info, &blob);
    let body = emit_lex(&g).map_err(|e| e.0)?;
    let files = [
        (
            "tables.deflate",
            deflate::encode(&blob.bytes, 9).map_err(|e| e.to_string())?,
        ),
        ("mod.rs", rs.into_bytes()),
        (
            "lex.rs",
            format!("{}\n{body}", header(l, &sum)).into_bytes(),
        ),
    ];
    // All outputs exist in memory before the first write, so a failure leaves the old files.
    let dir = out.join(&l.pkg);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for (name, bytes) in &files {
        let p = dir.join(name);
        std::fs::write(&p, bytes).map_err(|e| format!("{}: {e}", p.display()))?;
    }
    Ok(sum)
}

fn main() {
    let a = args();
    let text =
        std::fs::read_to_string(&a.lock).unwrap_or_else(|e| die(&format!("{}: {e}", a.lock)));
    let lock = parse_lock(&a.lock, &text).unwrap_or_else(|e| die(&e));
    for n in &a.names {
        if !lock.iter().any(|l| &l.pkg == n) {
            die(&format!("{n} is not in {}", a.lock));
        }
    }
    let todo: Vec<&LockEntry> = lock
        .iter()
        .filter(|l| a.names.is_empty() || a.names.contains(&l.pkg))
        .collect();
    if let Some(o) = &a.oracle {
        let mut failed = false;
        for l in &todo {
            match check_grammar(l, &a.src, o) {
                Ok(()) => println!("ok {}", l.pkg),
                Err(e) => {
                    eprintln!("gengrammar: {e}");
                    failed = true;
                }
            }
        }
        exit(i32::from(failed));
    }
    let next = AtomicUsize::new(0);
    let done = Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..THREADS.min(todo.len()) {
            s.spawn(|| {
                while let Some(l) = todo.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let r = generate(l, &a.src, &a.out);
                    done.lock().unwrap().push((l, r));
                }
            });
        }
    });
    let mut failed = false;
    for (l, r) in done.into_inner().unwrap() {
        if let Err(e) = r {
            eprintln!("gengrammar: {}: {e}", l.pkg);
            failed = true;
        }
    }
    if failed {
        exit(1);
    }
}
