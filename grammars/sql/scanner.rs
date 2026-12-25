//! Port of tree-sitter-sql 0.3.11 `src/scanner.c` (PyPI sdist): dollar-quoted strings. The state
//! is the open tag, for example `$body$`.

use crate::cctype::iswspace;
use arborist::{ExternalScanner, Lexer, SERIALIZATION_BUFFER_SIZE};

// enum TokenType; the index is the external token index.
const START_TAG: u16 = 0;
const END_TAG: u16 = 1;
const DOLLAR_QUOTED_STRING: u16 = 2;

#[derive(Default)]
struct Scanner {
    start_tag: Option<Vec<u8>>,
}

fn skip_space(lexer: &mut Lexer<'_>) {
    while iswspace(lexer.lookahead) {
        lexer.advance(true);
    }
}

/// `scan_dollar_string_tag`. C keeps the tag as a `char` string: each code point is cut to its
/// low byte, and `strcmp` and `strlen` stop at the first zero byte.
fn scan_tag(lexer: &mut Lexer<'_>) -> Option<Vec<u8>> {
    if lexer.lookahead != i32::from(b'$') {
        return None;
    }
    let mut tag = vec![b'$'];
    lexer.advance(false);
    while lexer.lookahead != i32::from(b'$') && !iswspace(lexer.lookahead) && !lexer.eof() {
        tag.push(lexer.lookahead as u8);
        lexer.advance(false);
    }
    if lexer.lookahead != i32::from(b'$') {
        return None;
    }
    tag.push(b'$');
    lexer.advance(false);
    if let Some(nul) = tag.iter().position(|&b| b == 0) {
        tag.truncate(nul);
    }
    Some(tag)
}

impl ExternalScanner for Scanner {
    fn scan(&mut self, lexer: &mut Lexer<'_>, valid_symbols: &[bool]) -> bool {
        if valid_symbols[START_TAG as usize] && self.start_tag.is_none() {
            skip_space(lexer);
            let Some(tag) = scan_tag(lexer) else {
                return false;
            };
            self.start_tag = Some(tag);
            lexer.result_symbol = START_TAG;
            return true;
        }

        if valid_symbols[END_TAG as usize] && self.start_tag.is_some() {
            skip_space(lexer);
            if scan_tag(lexer) != self.start_tag {
                return false;
            }
            self.start_tag = None;
            lexer.result_symbol = END_TAG;
            return true;
        }

        if valid_symbols[DOLLAR_QUOTED_STRING as usize] {
            lexer.mark_end();
            skip_space(lexer);
            let Some(tag) = scan_tag(lexer) else {
                return false;
            };
            if self.start_tag.as_ref() == Some(&tag) {
                return false;
            }
            loop {
                if lexer.eof() {
                    return false;
                }
                match scan_tag(lexer) {
                    None => lexer.advance(false),
                    Some(end) if end == tag => {
                        lexer.mark_end();
                        lexer.result_symbol = DOLLAR_QUOTED_STRING;
                        return true;
                    }
                    Some(_) => {}
                }
            }
        }

        false
    }

    fn serialize(&self, buf: &mut [u8; SERIALIZATION_BUFFER_SIZE]) -> usize {
        let Some(tag) = &self.start_tag else {
            return 0;
        };
        // With the terminating zero byte, as C.
        let n = tag.len() + 1;
        if n >= SERIALIZATION_BUFFER_SIZE {
            return 0;
        }
        buf[..tag.len()].copy_from_slice(tag);
        buf[tag.len()] = 0;
        n
    }

    fn deserialize(&mut self, buf: &[u8]) {
        self.start_tag = (buf.len() > 1).then(|| {
            let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
            buf[..end].to_vec()
        });
    }

    fn reset(&mut self) -> bool {
        self.start_tag = None;
        true
    }
}

pub(crate) fn new() -> Box<dyn ExternalScanner> {
    Box::new(Scanner::default())
}
