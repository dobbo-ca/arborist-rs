//! Port of tree-sitter-erlang `src/scanner.c` at a260cb65 (copyright Meta Platforms, Inc. and
//! affiliates, Apache License 2.0: `LICENSE`): triple-quoted strings (EEP 64), bare or after a
//! `~`, `~s`, `~S`, `~b` or `~B` sigil. No state.

use arborist::{ExternalScanner, Lexer, SERIALIZATION_BUFFER_SIZE};

// enum TokenType; the index is the external token index.
const TQ_STRING: u16 = 0;
const TQ_SIGIL_STRING: u16 = 1;

/// The next code point is the ASCII byte `b`.
fn at(lexer: &Lexer<'_>, b: u8) -> bool {
    lexer.lookahead == i32::from(b)
}

/// Takes `b` if it is next.
fn eat(lexer: &mut Lexer<'_>, b: u8) -> bool {
    let found = at(lexer, b);
    if found {
        lexer.advance(false);
    }
    found
}

/// The `?WHITE_SPACE/1` macro of `elp_scan.erl`.
fn is_whitespace(c: i32) -> bool {
    (0x01..=0x20).contains(&c) || (0x80..=0xA0).contains(&c)
}

fn skip_to_end_of_line(lexer: &mut Lexer<'_>) {
    while !at(lexer, b'\n') && is_whitespace(lexer.lookahead) {
        lexer.advance(false);
    }
}

struct Scanner;

impl ExternalScanner for Scanner {
    fn scan(&mut self, lexer: &mut Lexer<'_>, valid_symbols: &[bool]) -> bool {
        if !valid_symbols[TQ_STRING as usize] && !valid_symbols[TQ_SIGIL_STRING as usize] {
            return false;
        }

        while is_whitespace(lexer.lookahead) {
            lexer.advance(true);
        }

        let mut is_sigil_string = false;
        if valid_symbols[TQ_SIGIL_STRING as usize] && eat(lexer, b'~') {
            is_sigil_string = true;
            if !(eat(lexer, b's') || eat(lexer, b'S') || eat(lexer, b'b') || eat(lexer, b'B'))
                && !at(lexer, b'"')
            {
                return false;
            }
        }

        if !(eat(lexer, b'"') && eat(lexer, b'"') && eat(lexer, b'"')) {
            return false;
        }
        // uint16_t in C.
        let mut delimiter_count: u16 = 3;
        while eat(lexer, b'"') {
            delimiter_count = delimiter_count.wrapping_add(1);
        }
        // Only whitespace to the end of the line.
        skip_to_end_of_line(lexer);
        if !eat(lexer, b'\n') {
            return false;
        }

        // The end: a newline, whitespace, then the same number of '"'.
        loop {
            if eat(lexer, b'\n') {
                skip_to_end_of_line(lexer);
                let mut check = delimiter_count;
                while check > 0 && eat(lexer, b'"') {
                    check -= 1;
                }
                if check == 0 {
                    lexer.mark_end();
                    lexer.result_symbol = if is_sigil_string {
                        TQ_SIGIL_STRING
                    } else {
                        TQ_STRING
                    };
                    return true;
                }
            } else if lexer.eof() {
                return false;
            } else {
                lexer.advance(false);
            }
        }
    }

    fn serialize(&self, _buf: &mut [u8; SERIALIZATION_BUFFER_SIZE]) -> usize {
        0
    }

    fn deserialize(&mut self, _buf: &[u8]) {}

    fn reset(&mut self) -> bool {
        true
    }
}

pub(crate) fn new() -> Box<dyn ExternalScanner> {
    Box::new(Scanner)
}
