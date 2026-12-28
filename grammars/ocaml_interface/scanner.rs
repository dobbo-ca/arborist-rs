//! tree-sitter-ocaml 0.26.0 builds `ocaml` and `interface` from one `common/scanner.h`, so this is
//! the `ocaml` port (`LICENSE`).

#[path = "../ocaml/scanner.rs"]
mod ocaml;

pub(crate) use ocaml::new;
