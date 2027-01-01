//! Port of tree-sitter-sql 0.3.11 `src/scanner.c` (PyPI sdist): dollar-quoted strings. The state
//! is the open tag, for example `$body$`.
//!
//! Unlike C, the scanner keeps the tags that a string without an end has shown, until `reset`.
//! The results are those of C.

use std::collections::HashMap;

use crate::cctype::iswspace;
use arborist::{ExternalScanner, Lexer, LexerPosition, SERIALIZATION_BUFFER_SIZE};

// enum TokenType; the index is the external token index.
const START_TAG: u16 = 0;
const END_TAG: u16 = 1;
const DOLLAR_QUOTED_STRING: u16 = 2;

#[derive(Default)]
struct Scanner {
    start_tag: Option<Vec<u8>>,
    /// The last two: a tag takes both its `$`, so in `$1,$2,$3` the tags of one search lie
    /// between those of the next one.
    unclosed: [Option<Unclosed>; 2],
}

/// A search for the end of a string that got to the end of input, at `eof`. It began at `from`.
struct Unclosed {
    from: u32,
    eof: LexerPosition,
    /// The first byte of each tag, and the one after it.
    tags: Vec<(u32, u32)>,
    /// Where each tag is the last time.
    last: HashMap<Vec<u8>, u32>,
}

impl Unclosed {
    /// Goes to the end if a search for `tag` from here sees the same tags, and no `tag`.
    fn jump(&self, lexer: &mut Lexer<'_>, tag: &[u8]) -> bool {
        let at = lexer.position().byte();
        let before = self.tags.partition_point(|&(start, _)| start < at);
        let in_tag = before > 0 && at < self.tags[before - 1].1;
        at >= self.from
            && !in_tag
            && self.last.get(tag).is_none_or(|&last| last < at)
            && lexer.skip_to(self.eof)
    }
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
            if self.unclosed.iter().flatten().any(|u| u.jump(lexer, &tag)) {
                return false;
            }
            let from = lexer.position().byte();
            let mut tags = Vec::new();
            let mut last = HashMap::new();
            loop {
                if lexer.eof() {
                    let eof = lexer.position();
                    self.unclosed.swap(0, 1);
                    self.unclosed[0] = Some(Unclosed {
                        from,
                        eof,
                        tags,
                        last,
                    });
                    return false;
                }
                let start = lexer.position().byte();
                match scan_tag(lexer) {
                    None => lexer.advance(false),
                    Some(end) if end == tag => {
                        lexer.mark_end();
                        lexer.result_symbol = DOLLAR_QUOTED_STRING;
                        return true;
                    }
                    Some(other) => {
                        tags.push((start, lexer.position().byte()));
                        last.insert(other, start);
                    }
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
        // The next parse can have another source.
        self.unclosed = [None, None];
        true
    }
}

pub(crate) fn new() -> Box<dyn ExternalScanner> {
    Box::new(Scanner::default())
}
