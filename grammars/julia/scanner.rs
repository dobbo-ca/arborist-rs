//! Port of tree-sitter-julia v0.25.0 `src/scanner.c` (gositter `grammars/julia/scanner.go`). The scanner has no state: C create returns NULL, serialize writes nothing and
//! deserialize ignores its input. `scan` is ported below.
//! Unlike C, the scanner keeps what searches without a result have seen of the source (`Walk`),
//! until the next parse. The results are those of C.

use crate::lex::{Walk, Walks};

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Scanner {
    /// The inside of a block comment without an end.
    comment: Walk,
    /// Searches for the end of string or command content, by its symbol: in error recovery each
    /// scan makes all eight.
    content: Walks<arborist::Symbol>,
}

// enum TokenType
const TOK_BLOCK_COMMENT_REST: usize = 0;
const TOK_IMMEDIATE_PAREN: usize = 1;
const TOK_IMMEDIATE_BRACKET: usize = 2;
const TOK_IMMEDIATE_BRACE: usize = 3;
const TOK_IMMEDIATE_STRING_START: usize = 4;
const TOK_IMMEDIATE_COMMAND_START: usize = 5;
const TOK_CONTENT_CMD1: usize = 6;
const TOK_CONTENT_CMD1_RAW: usize = 7;
const TOK_CONTENT_CMD3: usize = 8;
const TOK_CONTENT_CMD3_RAW: usize = 9;
const TOK_CONTENT_STR1: usize = 10;
const TOK_CONTENT_STR1_RAW: usize = 11;
const TOK_CONTENT_STR3: usize = 12;
const TOK_CONTENT_STR3_RAW: usize = 13;
const TOK_END_CMD: usize = 14;
const TOK_END_STR: usize = 15;

// scan_content
fn scan_content(
    unclosed: &mut Walks<arborist::Symbol>,
    lexer: &mut arborist::Lexer<'_>,
    content_symbol: arborist::Symbol,
    end_char: i32,
    n_delim: u32,
    interp: bool,
) -> bool {
    let mut end_symbol = TOK_END_CMD as arborist::Symbol;
    if end_char == '"' as i32 {
        end_symbol = TOK_END_STR as arborist::Symbol;
    }
    let mut has_content = false;
    let mut walk = Walk::start(lexer);
    // At the start, and after characters that a walk from elsewhere can take another way.
    let mut check = true;
    loop {
        let mut next = lexer.lookahead;
        if next == 0 {
            break;
        }
        if std::mem::take(&mut check) && unclosed.jump(&content_symbol, lexer) {
            return false;
        }
        lexer.mark_end();
        let at = lexer.position().byte();
        if interp && (next == '$' as i32 || next == '\\' as i32) {
            lexer.result_symbol = content_symbol;
            return has_content;
        } else if next == '\\' as i32 {
            // Raw strings: only \<delimiter> and \\ end the content.
            lexer.advance(false);
            next = lexer.lookahead;
            if next == end_char || next == '\\' as i32 {
                lexer.result_symbol = content_symbol;
                return has_content;
            }
        } else {
            let mut is_end_delimiter = true;
            for _ in 1..=n_delim {
                if lexer.lookahead == end_char {
                    lexer.advance(false);
                } else {
                    is_end_delimiter = false;
                    break;
                }
            }
            if is_end_delimiter {
                if has_content {
                    lexer.result_symbol = content_symbol;
                    return true;
                }
                lexer.mark_end();
                lexer.result_symbol = end_symbol;
                return true;
            }
        }
        let last = lexer.position().byte();
        if last > at {
            walk.except(at + 1, last);
            check = true;
        }
        lexer.advance(false);
        has_content = true;
    }
    if has_content {
        unclosed.keep(content_symbol, walk, lexer);
    }
    false
}

// scan_block_comment
fn scan_block_comment(lexer: &mut arborist::Lexer<'_>, unclosed: &mut Walk) -> bool {
    if unclosed.jump(lexer) {
        return false;
    }
    let mut walk = Walk::start(lexer);
    // Where the nested comments that are open begin.
    let mut open = Vec::new();
    // The first `#=` is scanned by the generated lexer.
    let mut after_eq = false;
    let mut nesting_depth = 1u32;
    loop {
        match char::from_u32(lexer.lookahead as u32) {
            Some('=') => {
                lexer.advance(false);
                after_eq = true;
            }
            Some('#') => {
                let at = lexer.position().byte();
                lexer.advance(false);
                if after_eq {
                    after_eq = false;
                    nesting_depth -= 1;
                    if nesting_depth == 0 {
                        lexer.result_symbol = TOK_BLOCK_COMMENT_REST as arborist::Symbol;
                        return true;
                    }
                    // From the inside of the comment that ends here, this ends the walk.
                    if let Some(start) = open.pop() {
                        walk.except(start + 1, at);
                    }
                } else {
                    after_eq = false;
                    if lexer.lookahead == '=' as i32 {
                        open.push(at);
                        // A walk from this `=` can end at a `#` after it.
                        walk.except(at + 1, at + 1);
                        lexer.advance(false);
                        nesting_depth += 1;
                        if unclosed.jump(lexer) {
                            return false;
                        }
                    }
                }
            }
            Some('\0') => {
                walk.reach(lexer);
                *unclosed = walk;
                return false;
            }
            _ => {
                lexer.advance(false);
                after_eq = false;
            }
        }
    }
}

impl Scanner {
    // tree_sitter_julia_external_scanner_create
    pub fn new() -> Self {
        Self::default()
    }
}

impl arborist::ExternalScanner for Scanner {
    // tree_sitter_julia_external_scanner_scan
    fn scan(&mut self, lexer: &mut arborist::Lexer<'_>, valid_symbols: &[bool]) -> bool {
        if valid_symbols[TOK_IMMEDIATE_PAREN] && lexer.lookahead == '(' as i32 {
            lexer.result_symbol = TOK_IMMEDIATE_PAREN as arborist::Symbol;
            return true;
        } else if valid_symbols[TOK_IMMEDIATE_BRACKET] && lexer.lookahead == '[' as i32 {
            lexer.result_symbol = TOK_IMMEDIATE_BRACKET as arborist::Symbol;
            return true;
        } else if valid_symbols[TOK_IMMEDIATE_BRACE] && lexer.lookahead == '{' as i32 {
            lexer.result_symbol = TOK_IMMEDIATE_BRACE as arborist::Symbol;
            return true;
        } else if valid_symbols[TOK_IMMEDIATE_STRING_START] && lexer.lookahead == '"' as i32 {
            lexer.result_symbol = TOK_IMMEDIATE_STRING_START as arborist::Symbol;
            return true;
        } else if valid_symbols[TOK_IMMEDIATE_COMMAND_START] && lexer.lookahead == '`' as i32 {
            lexer.result_symbol = TOK_IMMEDIATE_COMMAND_START as arborist::Symbol;
            return true;
        }

        if valid_symbols[TOK_BLOCK_COMMENT_REST] && scan_block_comment(lexer, &mut self.comment) {
            return true;
        }

        // Each failed attempt leaves the lexer advanced; the next one starts
        // from there, as in C.
        if valid_symbols[TOK_CONTENT_STR1]
            && scan_content(
                &mut self.content,
                lexer,
                TOK_CONTENT_STR1 as arborist::Symbol,
                '"' as i32,
                1,
                true,
            )
        {
            return true;
        }
        if valid_symbols[TOK_CONTENT_STR3]
            && scan_content(
                &mut self.content,
                lexer,
                TOK_CONTENT_STR3 as arborist::Symbol,
                '"' as i32,
                3,
                true,
            )
        {
            return true;
        }
        if valid_symbols[TOK_CONTENT_CMD1]
            && scan_content(
                &mut self.content,
                lexer,
                TOK_CONTENT_CMD1 as arborist::Symbol,
                '`' as i32,
                1,
                true,
            )
        {
            return true;
        }
        if valid_symbols[TOK_CONTENT_CMD3]
            && scan_content(
                &mut self.content,
                lexer,
                TOK_CONTENT_CMD3 as arborist::Symbol,
                '`' as i32,
                3,
                true,
            )
        {
            return true;
        }
        if valid_symbols[TOK_CONTENT_STR1_RAW]
            && scan_content(
                &mut self.content,
                lexer,
                TOK_CONTENT_STR1_RAW as arborist::Symbol,
                '"' as i32,
                1,
                false,
            )
        {
            return true;
        }
        if valid_symbols[TOK_CONTENT_STR3_RAW]
            && scan_content(
                &mut self.content,
                lexer,
                TOK_CONTENT_STR3_RAW as arborist::Symbol,
                '"' as i32,
                3,
                false,
            )
        {
            return true;
        }
        if valid_symbols[TOK_CONTENT_CMD1_RAW]
            && scan_content(
                &mut self.content,
                lexer,
                TOK_CONTENT_CMD1_RAW as arborist::Symbol,
                '`' as i32,
                1,
                false,
            )
        {
            return true;
        }
        if valid_symbols[TOK_CONTENT_CMD3_RAW]
            && scan_content(
                &mut self.content,
                lexer,
                TOK_CONTENT_CMD3_RAW as arborist::Symbol,
                '`' as i32,
                3,
                false,
            )
        {
            return true;
        }

        false
    }

    // tree_sitter_julia_external_scanner_serialize
    fn serialize(&self, _buf: &mut [u8; arborist::SERIALIZATION_BUFFER_SIZE]) -> usize {
        0
    }

    // tree_sitter_julia_external_scanner_deserialize
    fn deserialize(&mut self, _buf: &[u8]) {}
}

pub(crate) fn new() -> Box<dyn arborist::ExternalScanner> {
    Box::new(Scanner::new())
}

#[cfg(test)]
mod tests {
    use super::*;
    use arborist::ExternalScanner;

    // C serialize returns 0 and deserialize ignores its input: every scanner state must serialize
    // to the same empty byte string.
    // scanner_test.go TestSerializeRoundTrip
    #[test]
    fn serialize_round_trip() {
        let mut s = Scanner::new();
        let mut buf = [0xAAu8; arborist::SERIALIZATION_BUFFER_SIZE];
        assert_eq!(s.serialize(&mut buf), 0, "Serialize != 0");
        for (i, &b) in buf.iter().enumerate() {
            assert_eq!(b, 0xAA, "Serialize wrote buf[{i}]");
        }
        s.deserialize(&[]);
        s.deserialize(&[1, 2, 3]);
        assert_eq!(s.serialize(&mut buf), 0, "Serialize after Deserialize != 0");
    }
}

#[cfg(test)]
mod parser_tests {
    // scanner_test.go TestLanguageWiresScanner
    #[test]
    fn language_wires_scanner() {
        assert!(
            super::super::language()
                .tables
                .external_scanner
                .create
                .is_some(),
            "ExternalScanner.New is nil: rerun grammars/gen.sh julia"
        );
    }

    // scanner_test.go TestParseScannerTokens
    #[test]
    fn parse_scanner_tokens() {
        let mut p = arborist::Parser::new();
        p.set_language(super::super::language()).unwrap();
        let src = "#= a #= b =# c =#\nf(x) = \"a$(x)b\" * raw\"\\\"q\" * `ls $x` * \"\"\"t \"u\" \"\"\"\n";
        let tree = p.parse(src.as_bytes()).unwrap();
        let got = tree.root_node().to_sexp();
        assert!(
            !got.is_empty() && !tree.root_node().has_error(),
            "tree = {got}"
        );
    }
}
