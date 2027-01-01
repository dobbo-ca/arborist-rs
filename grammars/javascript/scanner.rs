//! Port of tree-sitter-javascript v0.25.0 `src/scanner.c` (gositter `grammars/javascript/scanner.go`). The scanner has no state: C create returns NULL, serialize writes nothing and
//! deserialize ignores its input. `scan` is ported below.
//! Unlike C, the scanner keeps what it has seen of the comments (`Comments`), until the next
//! parse. The results are those of C.

use crate::cctype::{iswalpha, iswdigit, iswspace};
use crate::lex::{Comments, Walk};

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Scanner {
    /// Of the walks that stop at a block comment.
    line_comments: Comments,
    /// Of the walks over all comments.
    comments: Comments,
}

// enum TokenType
const TOK_AUTOMATIC_SEMICOLON: usize = 0;
const TOK_TEMPLATE_CHARS: usize = 1;
const TOK_TERNARY_QMARK: usize = 2;
const TOK_HTML_COMMENT: usize = 3;
const TOK_LOGICAL_OR: usize = 4;
const TOK_ESCAPE_SEQUENCE: usize = 5;
const TOK_REGEX_PATTERN: usize = 6;
const TOK_JSX_TEXT: usize = 7;

// scan_template_chars
fn scan_template_chars(lexer: &mut arborist::Lexer<'_>) -> bool {
    lexer.result_symbol = TOK_TEMPLATE_CHARS as arborist::Symbol;
    let mut has_content = false;
    loop {
        lexer.mark_end();
        match char::from_u32(lexer.lookahead as u32) {
            Some('`') => return has_content,
            Some('\0') => return false,
            Some('$') => {
                lexer.advance(false);
                if lexer.lookahead == '{' as i32 {
                    return has_content;
                }
            }
            Some('\\') => return has_content,
            _ => lexer.advance(false),
        }
        has_content = true;
    }
}

// WhitespaceResult
const WS_REJECT: i32 = 0; // Semicolon is illegal, ie a syntax error occurred
const WS_NO_NEWLINE: i32 = 1; // Unclear if semicolon will be legal, continue
const WS_ACCEPT: i32 = 2; // Semicolon is legal, assuming a comment was encountered

// scan_whitespace_and_comments
fn scan_whitespace_and_comments(
    lexer: &mut arborist::Lexer<'_>,
    scanner: &mut Scanner,
    scanned_comment: &mut bool,
    consume: bool,
) -> i32 {
    let comments = if consume {
        &mut scanner.comments
    } else {
        &mut scanner.line_comments
    };
    let mut seen = false;
    let mut saw_block_newline = false;

    loop {
        while iswspace(lexer.lookahead) {
            if lexer.lookahead == '\n' as i32 && (consume || !saw_block_newline) {
                comments.newline(lexer, &mut seen, scanned_comment);
            }
            lexer.advance(true);
        }

        if lexer.lookahead == '/' as i32 {
            let start = lexer.position().byte();
            lexer.advance(true);

            if lexer.lookahead == '/' as i32 {
                lexer.advance(true);
                while lexer.lookahead != 0
                    && lexer.lookahead != '\n' as i32
                    && lexer.lookahead != 0x2028
                    && lexer.lookahead != 0x2029
                {
                    lexer.advance(true);
                }
                *scanned_comment = true;
                comments.comment(lexer);
            } else if lexer.lookahead == '*' as i32 {
                lexer.advance(true);
                if comments.unclosed.jump(lexer) {
                    continue;
                }
                let mut walk = Walk::start(lexer);
                let mut closed = false;
                while lexer.lookahead != 0 {
                    if lexer.lookahead == '*' as i32 {
                        lexer.advance(true);
                        if lexer.lookahead == '/' as i32 {
                            lexer.advance(true);
                            *scanned_comment = true;
                            comments.comment(lexer);
                            closed = true;

                            if lexer.lookahead != '/' as i32 && !consume {
                                if saw_block_newline {
                                    return WS_ACCEPT;
                                }
                                return WS_NO_NEWLINE;
                            }

                            break;
                        }
                    } else if lexer.lookahead == '\n' as i32
                        || lexer.lookahead == 0x2028
                        || lexer.lookahead == 0x2029
                    {
                        saw_block_newline = true;
                        lexer.advance(true);
                    } else {
                        lexer.advance(true);
                    }
                }
                if closed {
                    comments.block(start, seen, lexer);
                } else {
                    walk.reach(lexer);
                    comments.unclosed = walk;
                }
            } else {
                return WS_REJECT;
            }
        } else {
            return WS_ACCEPT;
        }
    }
}

// scan_automatic_semicolon
fn scan_automatic_semicolon(
    lexer: &mut arborist::Lexer<'_>,
    scanner: &mut Scanner,
    comment_condition: bool,
    scanned_comment: &mut bool,
) -> bool {
    lexer.result_symbol = TOK_AUTOMATIC_SEMICOLON as arborist::Symbol;
    lexer.mark_end();

    loop {
        if lexer.lookahead == 0 {
            return true;
        }

        if lexer.lookahead == '/' as i32 {
            let result = scan_whitespace_and_comments(lexer, scanner, scanned_comment, false);
            if result == WS_REJECT {
                return false;
            }

            if result == WS_ACCEPT
                && comment_condition
                && lexer.lookahead != ',' as i32
                && lexer.lookahead != '=' as i32
            {
                return true;
            }
        }

        if lexer.lookahead == '}' as i32 {
            return true;
        }

        if lexer.is_at_included_range_start() {
            return true;
        }

        if lexer.lookahead == '\n' as i32 || lexer.lookahead == 0x2028 || lexer.lookahead == 0x2029
        {
            break;
        }

        if !iswspace(lexer.lookahead) {
            return false;
        }

        lexer.advance(true);
    }

    lexer.advance(true);

    if scan_whitespace_and_comments(lexer, scanner, scanned_comment, true) == WS_REJECT {
        return false;
    }

    match char::from_u32(lexer.lookahead as u32) {
        Some(
            '`' | ',' | ':' | ';' | '*' | '%' | '>' | '<' | '=' | '[' | '(' | '?' | '^' | '|' | '&'
            | '/',
        ) => return false,

        // Insert a semicolon before decimals literals but not otherwise.
        Some('.') => {
            lexer.advance(true);
            return iswdigit(lexer.lookahead);
        }

        // Insert a semicolon before `--` and `++`, but not before binary `+` or `-`.
        Some('+') => {
            lexer.advance(true);
            return lexer.lookahead == '+' as i32;
        }
        Some('-') => {
            lexer.advance(true);
            return lexer.lookahead == '-' as i32;
        }

        // Don't insert a semicolon before `!=`, but do insert one before a unary `!`.
        Some('!') => {
            lexer.advance(true);
            return lexer.lookahead != '=' as i32;
        }

        // Don't insert a semicolon before `in` or `instanceof`, but do insert one
        // before an identifier.
        Some('i') => {
            lexer.advance(true);

            if lexer.lookahead != 'n' as i32 {
                return true;
            }
            lexer.advance(true);

            if !iswalpha(lexer.lookahead) {
                return false;
            }

            for &b in b"stanceof" {
                if lexer.lookahead != i32::from(b) {
                    return true;
                }
                lexer.advance(true);
            }

            if !iswalpha(lexer.lookahead) {
                return false;
            }
        }
        _ => {}
    }

    true
}

// scan_ternary_qmark
fn scan_ternary_qmark(lexer: &mut arborist::Lexer<'_>) -> bool {
    while iswspace(lexer.lookahead) {
        lexer.advance(true);
    }

    if lexer.lookahead == '?' as i32 {
        lexer.advance(false);

        if lexer.lookahead == '?' as i32 {
            return false;
        }

        lexer.mark_end();
        lexer.result_symbol = TOK_TERNARY_QMARK as arborist::Symbol;

        if lexer.lookahead == '.' as i32 {
            lexer.advance(false);
            return iswdigit(lexer.lookahead);
        }
        return true;
    }
    false
}

// scan_html_comment
fn scan_html_comment(lexer: &mut arborist::Lexer<'_>) -> bool {
    while iswspace(lexer.lookahead) || lexer.lookahead == 0x2028 || lexer.lookahead == 0x2029 {
        lexer.advance(true);
    }

    const COMMENT_START: &[u8] = b"<!--";
    const COMMENT_END: &[u8] = b"-->";

    if lexer.lookahead == '<' as i32 {
        for &b in COMMENT_START {
            if lexer.lookahead != i32::from(b) {
                return false;
            }
            lexer.advance(false);
        }
    } else if lexer.lookahead == '-' as i32 {
        for &b in COMMENT_END {
            if lexer.lookahead != i32::from(b) {
                return false;
            }
            lexer.advance(false);
        }
    } else {
        return false;
    }

    while lexer.lookahead != 0
        && lexer.lookahead != '\n' as i32
        && lexer.lookahead != 0x2028
        && lexer.lookahead != 0x2029
    {
        lexer.advance(false);
    }

    lexer.result_symbol = TOK_HTML_COMMENT as arborist::Symbol;
    lexer.mark_end();

    true
}

// scan_jsx_text
fn scan_jsx_text(lexer: &mut arborist::Lexer<'_>) -> bool {
    // saw_text: any non-whitespace, or whitespace that is not a newline and
    // does not directly follow one.
    let mut saw_text = false;
    // at_newline: at a newline, or at whitespace that directly follows one.
    let mut at_newline = false;

    while lexer.lookahead != 0
        && lexer.lookahead != '<' as i32
        && lexer.lookahead != '>' as i32
        && lexer.lookahead != '{' as i32
        && lexer.lookahead != '}' as i32
        && lexer.lookahead != '&' as i32
    {
        let is_wspace = iswspace(lexer.lookahead);
        if lexer.lookahead == '\n' as i32 {
            at_newline = true;
        } else {
            at_newline = at_newline && is_wspace;
            if !at_newline {
                saw_text = true;
            }
        }

        lexer.advance(false);
    }

    lexer.result_symbol = TOK_JSX_TEXT as arborist::Symbol;
    saw_text
}

impl Scanner {
    // tree_sitter_javascript_external_scanner_create
    pub fn new() -> Self {
        Self::default()
    }
}

impl arborist::ExternalScanner for Scanner {
    // tree_sitter_javascript_external_scanner_scan
    fn scan(&mut self, lexer: &mut arborist::Lexer<'_>, valid_symbols: &[bool]) -> bool {
        if valid_symbols[TOK_TEMPLATE_CHARS] {
            if valid_symbols[TOK_AUTOMATIC_SEMICOLON] {
                return false;
            }
            return scan_template_chars(lexer);
        }

        if valid_symbols[TOK_JSX_TEXT] && scan_jsx_text(lexer) {
            return true;
        }

        if valid_symbols[TOK_AUTOMATIC_SEMICOLON] {
            let mut scanned_comment = false;
            let ret = scan_automatic_semicolon(
                lexer,
                self,
                !valid_symbols[TOK_LOGICAL_OR],
                &mut scanned_comment,
            );
            if !ret
                && !scanned_comment
                && valid_symbols[TOK_TERNARY_QMARK]
                && lexer.lookahead == '?' as i32
            {
                return scan_ternary_qmark(lexer);
            }
            return ret;
        }

        if valid_symbols[TOK_TERNARY_QMARK] {
            return scan_ternary_qmark(lexer);
        }

        if valid_symbols[TOK_HTML_COMMENT]
            && !valid_symbols[TOK_LOGICAL_OR]
            && !valid_symbols[TOK_ESCAPE_SEQUENCE]
            && !valid_symbols[TOK_REGEX_PATTERN]
        {
            return scan_html_comment(lexer);
        }

        false
    }

    // tree_sitter_javascript_external_scanner_serialize
    fn serialize(&self, _buf: &mut [u8; arborist::SERIALIZATION_BUFFER_SIZE]) -> usize {
        0
    }

    // tree_sitter_javascript_external_scanner_deserialize
    fn deserialize(&mut self, _buf: &[u8]) {}
}

pub(crate) fn new() -> Box<dyn arborist::ExternalScanner> {
    Box::new(Scanner::new())
}

#[cfg(test)]
mod tests {
    use super::*;
    use arborist::ExternalScanner;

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
        s.deserialize(&buf);
        assert_eq!(s.serialize(&mut buf), 0, "Serialize after Deserialize != 0");
    }
}

#[cfg(test)]
mod parser_tests {
    // scanner_test.go TestScanSmoke
    #[test]
    fn scan_smoke() {
        let mut p = arborist::Parser::new();
        p.set_language(super::super::language()).unwrap();
        let src = "let a = 1\nlet b = `x${a}y`\nconst c = a ? b : /re/g\n";
        let tree = p.parse(src.as_bytes()).unwrap();
        assert!(
            !tree.root_node().has_error(),
            "unexpected error: {}",
            tree.root_node().to_sexp()
        );
    }
}

#[cfg(test)]
mod const_tests {
    use super::*;

    // The token order must be the grammar's externals order.
    // scanner_test.go TestTokenOrder
    #[test]
    fn token_order() {
        let mut want = [0u16; 8];
        want[TOK_AUTOMATIC_SEMICOLON] = super::super::sym__automatic_semicolon;
        want[TOK_TEMPLATE_CHARS] = super::super::sym__template_chars;
        want[TOK_TERNARY_QMARK] = super::super::sym__ternary_qmark;
        want[TOK_HTML_COMMENT] = super::super::sym_html_comment;
        want[TOK_LOGICAL_OR] = super::super::anon_sym_PIPE_PIPE;
        want[TOK_ESCAPE_SEQUENCE] = super::super::sym_escape_sequence;
        want[TOK_REGEX_PATTERN] = super::super::sym_regex_pattern;
        want[TOK_JSX_TEXT] = super::super::sym_jsx_text;
        for (i, w) in want.into_iter().enumerate() {
            assert_eq!(
                super::super::language()
                    .tables
                    .external_scanner
                    .symbol_map
                    .get(i),
                w,
                "symbol_map[{i}]"
            );
        }
    }
}
