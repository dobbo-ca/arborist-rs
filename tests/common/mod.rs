//! Shared by the integration tests and `examples/gsdump.rs`: the grammar registry, the
//! regress corpus and a big-stack runner. Not every test uses every item.
#![allow(dead_code)]

use std::path::{Path, PathBuf};

use arborist::Language;

/// The directories under `testdata/regress`, as gositter `regress_test.go:39-61`.
pub const DIRS: [&str; 36] = [
    "bash",
    "blood",
    "c",
    "cpp",
    "c-sharp",
    "commonlisp",
    "dm",
    "elixir",
    "erlang",
    "fortran",
    "go",
    "hcl",
    "java",
    "javascript",
    "json",
    "julia",
    "kotlin",
    "lua",
    "objc",
    "ocaml",
    "ocaml_interface",
    "php",
    "powershell",
    "python",
    "r",
    "ruby",
    "rust",
    "scala",
    "solidity",
    "sql",
    "swift",
    "tsx",
    "typescript",
    "vbnet",
    "verilog",
    "zig",
];

/// The language of a regress directory: `None` until its grammar is in arborist-grammars
/// (plan Task 15 adds each one as it lands).
pub fn language(dir: &str) -> Option<&'static Language> {
    match dir {
        "bash" => Some(arborist_grammars::bash::language()),
        "blood" => Some(arborist_grammars::blood::language()),
        "c" => Some(arborist_grammars::c::language()),
        "c-sharp" => Some(arborist_grammars::csharp::language()),
        "commonlisp" => Some(arborist_grammars::commonlisp::language()),
        "cpp" => Some(arborist_grammars::cpp::language()),
        "dm" => Some(arborist_grammars::dm::language()),
        "elixir" => Some(arborist_grammars::elixir::language()),
        "erlang" => Some(arborist_grammars::erlang::language()),
        "fortran" => Some(arborist_grammars::fortran::language()),
        "go" => Some(arborist_grammars::golang::language()),
        "hcl" => Some(arborist_grammars::hcl::language()),
        "java" => Some(arborist_grammars::java::language()),
        "javascript" => Some(arborist_grammars::javascript::language()),
        "json" => Some(arborist_grammars::json::language()),
        "julia" => Some(arborist_grammars::julia::language()),
        "kotlin" => Some(arborist_grammars::kotlin::language()),
        "lua" => Some(arborist_grammars::lua::language()),
        "objc" => Some(arborist_grammars::objc::language()),
        "ocaml" => Some(arborist_grammars::ocaml::language()),
        "ocaml_interface" => Some(arborist_grammars::ocaml_interface::language()),
        "php" => Some(arborist_grammars::php::language()),
        "powershell" => Some(arborist_grammars::powershell::language()),
        "python" => Some(arborist_grammars::python::language()),
        "r" => Some(arborist_grammars::r::language()),
        "ruby" => Some(arborist_grammars::ruby::language()),
        "rust" => Some(arborist_grammars::rust::language()),
        "scala" => Some(arborist_grammars::scala::language()),
        "solidity" => Some(arborist_grammars::solidity::language()),
        "sql" => Some(arborist_grammars::sql::language()),
        "swift" => Some(arborist_grammars::swift::language()),
        "tsx" => Some(arborist_grammars::tsx::language()),
        "typescript" => Some(arborist_grammars::typescript::language()),
        "vbnet" => Some(arborist_grammars::vbnet::language()),
        "verilog" => Some(arborist_grammars::verilog::language()),
        "zig" => Some(arborist_grammars::zig::language()),
        _ => None,
    }
}

/// `testdata/regress/<dir>`.
pub fn regress_dir(dir: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("testdata/regress")
        .join(dir)
}

/// The unzipped goldens (`<case>.dump`) of a directory, sorted by path as Go's
/// `filepath.Glob` returns them. CI unzips the committed `.dump.gz` files first.
pub fn goldens(dir: &str) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(regress_dir(dir))
        .unwrap_or_else(|e| panic!("{dir}: {e}"))
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "dump"))
        .collect();
    out.sort();
    out
}

/// Runs `f` on a thread with a 1 GiB stack (reserved, not committed): Go grows its stacks,
/// and treedump recurses once per tree level. A panic in `f` is raised again here.
pub fn run_on_big_stack<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    let handle = std::thread::Builder::new()
        .stack_size(1 << 30)
        .spawn(f)
        .expect("spawn");
    match handle.join() {
        Ok(v) => v,
        Err(e) => std::panic::resume_unwind(e),
    }
}
