//! Port of tree-sitter-r `src/scanner.c` at 0e6ef774 (copyright tree-sitter-r authors, MIT:
//! `LICENSE`): the zero-width start of the program, newlines and `else` by the open bracket scope,
//! `;`, brackets and raw strings. The state is the stack of open scopes.
//! Unlike C, the scanner keeps what raw strings without an end have shown of the source (`Walk`),
//! until `reset`. The results are those of C.

use arborist::{ExternalScanner, Lexer, SERIALIZATION_BUFFER_SIZE};

use crate::cctype::iswspace;
use crate::lex::{Walk, Walks};

// enum TokenType; the index is the external token index.
const START: usize = 0;
const NEWLINE: usize = 1;
const SEMICOLON: usize = 2;
const RAW_STRING_LITERAL: usize = 3;
const ELSE: usize = 4;
const OPEN_PAREN: usize = 5;
const CLOSE_PAREN: usize = 6;
const OPEN_BRACE: usize = 7;
const CLOSE_BRACE: usize = 8;
const OPEN_BRACKET: usize = 9;
const CLOSE_BRACKET: usize = 10;
const OPEN_BRACKET2: usize = 11;
const CLOSE_BRACKET2: usize = 12;
const ERROR_SENTINEL: usize = 13;

// Scopes. The top level is never on the stack.
const TOP_LEVEL: u8 = 0;
const BRACE: u8 = 1;
const PAREN: u8 = 2;
const BRACKET: u8 = 3;
const BRACKET2: u8 = 4;

/// The next code point is the ASCII byte `b`.
fn at(lexer: &Lexer<'_>, b: u8) -> bool {
    lexer.lookahead == i32::from(b)
}

/// Ends the token here as `symbol`.
fn accept(lexer: &mut Lexer<'_>, symbol: usize) -> bool {
    lexer.mark_end();
    lexer.result_symbol = symbol as u16;
    true
}

/// Takes one character as `symbol`.
fn take(lexer: &mut Lexer<'_>, symbol: usize) -> bool {
    lexer.advance(false);
    accept(lexer, symbol)
}

fn scan_else(lexer: &mut Lexer<'_>) -> bool {
    for b in *b"else" {
        if !at(lexer, b) {
            return false;
        }
        lexer.advance(false);
    }
    accept(lexer, ELSE)
}

fn scan_else_with_leading_newlines(lexer: &mut Lexer<'_>) -> bool {
    while iswspace(lexer.lookahead) {
        let newline = at(lexer, b'\n');
        lexer.advance(true);
        if newline {
            accept(lexer, NEWLINE);
        }
    }
    // A comment before the `else` is for the internal lexer.
    if at(lexer, b'#') {
        return false;
    }
    // `else` if it is there, or else the newline.
    scan_else(lexer);
    true
}

/// `r"-(...)-"`. C keeps the quote and the bracket in a `char`, so a code point counts by its low
/// byte there.
fn scan_raw_string_literal(
    lexer: &mut Lexer<'_>,
    unclosed: &mut Walks<(u8, u32, u8)>,
) -> bool {
    lexer.mark_end();
    lexer.advance(false);

    let quote = lexer.lookahead as u8;
    if quote != b'"' && quote != b'\'' {
        return false;
    }
    lexer.advance(false);

    let mut hyphens = 0u32;
    while at(lexer, b'-') {
        lexer.advance(false);
        hyphens = hyphens.wrapping_add(1);
    }

    let close = match lexer.lookahead as u8 {
        b'(' => b')',
        b'[' => b']',
        b'{' => b'}',
        _ => return false,
    };
    lexer.advance(false);

    let end = (close, hyphens, quote);
    if unclosed.jump(&end, lexer) {
        return false;
    }
    let walk = Walk::start(lexer);
    while !lexer.eof() {
        if !at(lexer, close) {
            lexer.advance(false);
            continue;
        }
        lexer.advance(false);

        let mut matched = 0;
        while matched < hyphens && at(lexer, b'-') {
            lexer.advance(false);
            matched += 1;
        }
        if matched != hyphens || !at(lexer, quote) {
            continue;
        }
        lexer.advance(false);
        return accept(lexer, RAW_STRING_LITERAL);
    }
    unclosed.keep(end, walk, lexer);
    false
}

#[derive(Default)]
struct Scanner {
    /// At most `SERIALIZATION_BUFFER_SIZE` scopes.
    stack: Vec<u8>,
    /// Searches for the end of a raw string: the bracket, the hyphens and the quote.
    unclosed: Walks<(u8, u32, u8)>,
}

impl Scanner {
    fn peek(&self) -> u8 {
        self.stack.last().copied().unwrap_or(TOP_LEVEL)
    }

    fn push(&mut self, scope: u8) -> bool {
        let room = self.stack.len() < SERIALIZATION_BUFFER_SIZE;
        if room {
            self.stack.push(scope);
        }
        room
    }

    /// Pops even when the scope on top is another one.
    fn pop(&mut self, scope: u8) -> bool {
        self.stack.pop() == Some(scope)
    }

    fn open(&mut self, lexer: &mut Lexer<'_>, scope: u8, symbol: usize) -> bool {
        self.push(scope) && take(lexer, symbol)
    }

    fn close(&mut self, lexer: &mut Lexer<'_>, scope: u8, symbol: usize) -> bool {
        self.pop(scope) && take(lexer, symbol)
    }

    /// Skips white space, newlines too inside `(`, `[` and `[[`.
    fn skip_whitespace(&self, lexer: &mut Lexer<'_>) {
        while iswspace(lexer.lookahead) {
            if at(lexer, b'\n') && !matches!(self.peek(), PAREN | BRACKET | BRACKET2) {
                break;
            }
            lexer.advance(true);
        }
    }

    /// `[` or `[[`.
    fn open_bracket(&mut self, lexer: &mut Lexer<'_>, valid_symbols: &[bool]) -> bool {
        lexer.advance(false);
        if valid_symbols[OPEN_BRACKET2] && at(lexer, b'[') {
            return self.open(lexer, BRACKET2, OPEN_BRACKET2);
        }
        valid_symbols[OPEN_BRACKET] && self.push(BRACKET) && accept(lexer, OPEN_BRACKET)
    }

    /// `]]`.
    fn close_bracket2(&mut self, lexer: &mut Lexer<'_>) -> bool {
        lexer.advance(false);
        at(lexer, b']') && self.close(lexer, BRACKET2, CLOSE_BRACKET2)
    }
}

impl ExternalScanner for Scanner {
    fn scan(&mut self, lexer: &mut Lexer<'_>, valid_symbols: &[bool]) -> bool {
        // Error recovery.
        if valid_symbols[ERROR_SENTINEL] {
            return false;
        }
        // Zero width, so that `program` starts at (0, 0).
        if valid_symbols[START] {
            lexer.result_symbol = START as u16;
            return true;
        }

        self.skip_whitespace(lexer);

        if valid_symbols[SEMICOLON] && at(lexer, b';') {
            take(lexer, SEMICOLON)
        } else if valid_symbols[OPEN_PAREN] && at(lexer, b'(') {
            self.open(lexer, PAREN, OPEN_PAREN)
        } else if valid_symbols[CLOSE_PAREN] && at(lexer, b')') {
            self.close(lexer, PAREN, CLOSE_PAREN)
        } else if valid_symbols[OPEN_BRACE] && at(lexer, b'{') {
            self.open(lexer, BRACE, OPEN_BRACE)
        } else if valid_symbols[CLOSE_BRACE] && at(lexer, b'}') {
            self.close(lexer, BRACE, CLOSE_BRACE)
        } else if (valid_symbols[OPEN_BRACKET] || valid_symbols[OPEN_BRACKET2]) && at(lexer, b'[') {
            self.open_bracket(lexer, valid_symbols)
        } else if valid_symbols[CLOSE_BRACKET] && at(lexer, b']') && self.peek() == BRACKET {
            // The scope breaks the tie between `]` and `]]`, as in `x[[a[1]]]`.
            self.close(lexer, BRACKET, CLOSE_BRACKET)
        } else if valid_symbols[CLOSE_BRACKET2] && at(lexer, b']') && self.peek() == BRACKET2 {
            self.close_bracket2(lexer)
        } else if valid_symbols[RAW_STRING_LITERAL] && (at(lexer, b'r') || at(lexer, b'R')) {
            scan_raw_string_literal(lexer, &mut self.unclosed)
        } else if valid_symbols[ELSE] && at(lexer, b'e') {
            scan_else(lexer)
        } else if valid_symbols[ELSE] && self.peek() == BRACE && at(lexer, b'\n') {
            // In braces, `else` may follow any number of newlines.
            scan_else_with_leading_newlines(lexer)
        } else if valid_symbols[NEWLINE] && at(lexer, b'\n') {
            take(lexer, NEWLINE)
        } else {
            false
        }
    }

    fn serialize(&self, buf: &mut [u8; SERIALIZATION_BUFFER_SIZE]) -> usize {
        buf[..self.stack.len()].copy_from_slice(&self.stack);
        self.stack.len()
    }

    fn deserialize(&mut self, buf: &[u8]) {
        self.stack.clear();
        self.stack.extend_from_slice(buf);
    }

    fn reset(&mut self) -> bool {
        self.stack.clear();
        // The next parse can have another source.
        self.unclosed = Walks::default();
        true
    }
}

pub(crate) fn new() -> Box<dyn ExternalScanner> {
    Box::<Scanner>::default()
}
