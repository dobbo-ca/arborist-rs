//! Port of tree-sitter-typescript v0.23.2 `common/scanner.h` (gositter `grammars/typescript/scanner.go`). The scanner has no state: C create returns NULL, serialize writes nothing and
//! deserialize ignores its input. `scan` is ported below.
//! Unlike C, the scanner keeps what it has seen of the comments (`Comments`), until the next
//! parse. The results are those of C.

use crate::cctype::{iswalpha, iswdigit, iswspace};
use crate::lex::{Comments, Walk};

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Scanner {
    comments: Comments,
    /// The inside of a block comment without an end.
    unclosed: Walk,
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
const TOK_FUNCTION_SIGNATURE_AUTOMATIC_SEMICOLON: usize = 8;
#[allow(dead_code)] // C enum member; scan never reads it
const TOK_ERROR_RECOVERY: usize = 9;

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

// scan_whitespace_and_comments
fn scan_whitespace_and_comments(
    lexer: &mut arborist::Lexer<'_>,
    scanner: &mut Scanner,
    scanned_comment: &mut bool,
) -> bool {
    if scanner.comments.jump(lexer, scanned_comment) {
        return scanner.comments.result == Some(true);
    }
    let mut comments = Comments::start(lexer);
    let result = loop {
        while iswspace(lexer.lookahead) {
            lexer.advance(true);
        }

        if lexer.lookahead == '/' as i32 {
            let start = lexer.position().byte();
            lexer.advance(true);

            let line = lexer.lookahead == '/' as i32;
            if line {
                lexer.advance(true);
                while lexer.lookahead != 0 && lexer.lookahead != '\n' as i32 {
                    lexer.advance(true);
                }
                *scanned_comment = true;
            } else if lexer.lookahead == '*' as i32 {
                lexer.advance(true);
                if !scanner.unclosed.jump(lexer) {
                    let mut walk = Walk::start(lexer);
                    let mut closed = false;
                    while lexer.lookahead != 0 {
                        if lexer.lookahead == '*' as i32 {
                            lexer.advance(true);
                            if lexer.lookahead == '/' as i32 {
                                lexer.advance(true);
                                closed = true;
                                break;
                            }
                        } else {
                            lexer.advance(true);
                        }
                    }
                    if !closed {
                        walk.reach(lexer);
                        scanner.unclosed = walk;
                    }
                }
            } else {
                break false;
            }
            comments.comment(start, line, lexer);
        } else {
            break true;
        }
    };
    scanner.comments = comments.end(lexer, Some(result));
    result
}

// scan_automatic_semicolon
fn scan_automatic_semicolon(
    lexer: &mut arborist::Lexer<'_>,
    scanner: &mut Scanner,
    valid_symbols: &[bool],
    scanned_comment: &mut bool,
) -> bool {
    lexer.result_symbol = TOK_AUTOMATIC_SEMICOLON as arborist::Symbol;
    lexer.mark_end();

    loop {
        if lexer.lookahead == 0 {
            return true;
        }
        if lexer.lookahead == '}' as i32 {
            // No automatic semicolon before a type annotation:
            //   type F = ({a}: {a: number}) => number;
            loop {
                lexer.advance(true);
                if !iswspace(lexer.lookahead) {
                    break;
                }
            }
            if lexer.lookahead == ':' as i32 {
                return valid_symbols[TOK_LOGICAL_OR]; // true inside a ternary
            }
            return true;
        }
        if !iswspace(lexer.lookahead) {
            return false;
        }
        if lexer.lookahead == '\n' as i32 {
            break;
        }
        lexer.advance(true);
    }

    lexer.advance(true);

    if !scan_whitespace_and_comments(lexer, scanner, scanned_comment) {
        return false;
    }

    match char::from_u32(lexer.lookahead as u32) {
        Some(
            '`' | ',' | '.' | ';' | '*' | '%' | '>' | '<' | '=' | '?' | '^' | '|' | '&' | '/' | ':',
        ) => return false,

        Some('{') => {
            if valid_symbols[TOK_FUNCTION_SIGNATURE_AUTOMATIC_SEMICOLON] {
                return false;
            }
        }

        // No semicolon before '[' or '(' unless a type is being parsed; a
        // valid binary operator means an expression.
        Some('(' | '[') => {
            if valid_symbols[TOK_LOGICAL_OR] {
                return false;
            }
        }

        // Semicolon before `--` and `++`, not before binary `+` or `-`.
        Some('+') => {
            lexer.advance(true);
            return lexer.lookahead == '+' as i32;
        }
        Some('-') => {
            lexer.advance(true);
            return lexer.lookahead == '-' as i32;
        }

        // Not before `!=`, but before a unary `!`.
        Some('!') => {
            lexer.advance(true);
            return lexer.lookahead != '=' as i32;
        }

        // Not before `in` or `instanceof`, but before an identifier.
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

        // Optional chaining.
        if lexer.lookahead == '?' as i32 || lexer.lookahead == '.' as i32 {
            return false;
        }

        lexer.mark_end();
        lexer.result_symbol = TOK_TERNARY_QMARK as arborist::Symbol;

        // Optional parameters have ?: with whitespace allowed between.
        while iswspace(lexer.lookahead) {
            lexer.advance(false);
        }

        if lexer.lookahead == ':' as i32
            || lexer.lookahead == ')' as i32
            || lexer.lookahead == ',' as i32
        {
            return false;
        }

        if lexer.lookahead == '.' as i32 {
            lexer.advance(false);
            return iswdigit(lexer.lookahead);
        }
        return true;
    }
    false
}

// scan_closing_comment
fn scan_closing_comment(lexer: &mut arborist::Lexer<'_>) -> bool {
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
    // tree_sitter_typescript_external_scanner_create
    pub fn new() -> Self {
        Self::default()
    }
}

impl arborist::ExternalScanner for Scanner {
    // external_scanner_scan (tree_sitter_typescript_external_scanner_scan)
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

        if valid_symbols[TOK_AUTOMATIC_SEMICOLON]
            || valid_symbols[TOK_FUNCTION_SIGNATURE_AUTOMATIC_SEMICOLON]
        {
            let mut scanned_comment = false;
            let ret = scan_automatic_semicolon(lexer, self, valid_symbols, &mut scanned_comment);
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
            return scan_closing_comment(lexer);
        }

        false
    }

    // tree_sitter_typescript_external_scanner_serialize
    fn serialize(&self, _buf: &mut [u8; arborist::SERIALIZATION_BUFFER_SIZE]) -> usize {
        0
    }

    // tree_sitter_typescript_external_scanner_deserialize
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
    // Parses through the scanner: template chars, ASI, ternary, html comment.
    // scanner_test.go TestParse
    #[test]
    fn parse() {
        let mut p = arborist::Parser::new();
        p.set_language(super::super::language()).unwrap();
        assert!(
            super::super::language()
                .tables
                .external_scanner
                .create
                .is_some(),
            "ExternalScanner.New is nil: rerun grammars/gen.sh"
        );
        let src = "let a = `x${b}y`\nlet c = a ? 1 : 2\n<!-- c\nfunction f(x?: number) {}\n";
        let tree = p.parse(src.as_bytes()).unwrap();
        let root = tree.root_node();
        assert!(!root.has_error(), "tree has errors: {}", root.to_sexp());
    }
}
