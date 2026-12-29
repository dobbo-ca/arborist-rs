//! Port of tree-sitter-erlang `src/scanner.c` at a260cb65 (copyright Meta Platforms, Inc. and
//! affiliates, Apache License 2.0: `LICENSE`): triple-quoted strings (EEP 64), bare or after a
//! `~`, `~s`, `~S`, `~b` or `~B` sigil. No state.
//!
//! Unlike C, the scanner keeps what it has seen of the source, until `reset`: C walks a run of
//! quotes, or the rest of the file after an opening without an end, again from every position
//! that it is called at, which takes quadratic time. The results are those of C.

use arborist::{ExternalScanner, Lexer, LexerPosition, SERIALIZATION_BUFFER_SIZE};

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

/// A run of '"' from `from` to `end`, and the whitespace after it up to `line_end`.
struct Run {
    from: u32,
    end: u32,
    line_end: LexerPosition,
}

/// A search for a closing line that reached the end of input, at `eof`. It began at `from`, and
/// no line after that starts with more than `quotes` '"'.
struct Unclosed {
    from: u32,
    quotes: u16,
    eof: LexerPosition,
}

#[derive(Default)]
struct Scanner {
    run: Option<Run>,
    unclosed: Option<Unclosed>,
}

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
        // The rest of the run and the whitespace after it.
        let from = lexer.position().byte();
        let end = match &self.run {
            Some(run) if (run.from..=run.end).contains(&from) && lexer.skip_to(run.line_end) => {
                run.end
            }
            _ => {
                while eat(lexer, b'"') {}
                let end = lexer.position().byte();
                skip_to_end_of_line(lexer);
                self.run = Some(Run {
                    from,
                    end,
                    line_end: lexer.position(),
                });
                end
            }
        };
        // uint16_t in C, so it wraps.
        let delimiter_count = (end - from + 3) as u16;
        // Only whitespace to the end of the line.
        if !eat(lexer, b'\n') {
            return false;
        }

        // The end: a newline, whitespace, then the same number of '"'.
        let from = lexer.position().byte();
        if let Some(unclosed) = &self.unclosed
            && from >= unclosed.from
            && delimiter_count > unclosed.quotes
            && lexer.skip_to(unclosed.eof)
        {
            return false;
        }
        let mut most_quotes = 0;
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
                most_quotes = most_quotes.max(delimiter_count - check);
            } else if lexer.eof() {
                self.unclosed = Some(Unclosed {
                    from,
                    quotes: most_quotes,
                    eof: lexer.position(),
                });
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
        // The next parse can have another source.
        *self = Scanner::default();
        true
    }
}

pub(crate) fn new() -> Box<dyn ExternalScanner> {
    Box::new(Scanner::default())
}
