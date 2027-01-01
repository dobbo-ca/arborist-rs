//! Port of tree-sitter-dm 0.25.4 `src/scanner.c` (copyright tree-sitter-dm authors, MIT: `LICENSE`;
//! from the tree-sitter-python scanner: `NOTICE`): newlines, indents and dedents, and strings with
//! `[...]` interpolation.
//!
//! Unlike C, the scanner keeps what some walks have seen of the source (`Walk`), until `reset`.
//! The results are those of C.

use crate::lex::Walk;
use arborist::{ExternalScanner, Lexer, SERIALIZATION_BUFFER_SIZE};

// enum TokenType; the index is the external token index.
const NEWLINE: usize = 0;
const INDENT: usize = 1;
const DEDENT: usize = 2;
const STRING_START: usize = 3;
const STRING_CONTENT: usize = 4;
const ESCAPE_INTERPOLATION: usize = 5;
const STRING_END: usize = 6;

// enum Flags. A delimiter is one byte of these.
const SINGLE_QUOTE: u8 = 1 << 0;
const DOUBLE_QUOTE: u8 = 1 << 1;
const BACK_QUOTE: u8 = 1 << 2;
const RAW: u8 = 1 << 3;
const FORMAT: u8 = 1 << 4;
const TRIPLE: u8 = 1 << 5;
const BYTES: u8 = 1 << 6;
const BRACED: u8 = 1 << 7;

fn end_character(delimiter: u8) -> i32 {
    if delimiter & SINGLE_QUOTE != 0 {
        i32::from(b'\'')
    } else if delimiter & DOUBLE_QUOTE != 0 {
        i32::from(b'"')
    } else if delimiter & BACK_QUOTE != 0 {
        i32::from(b'`')
    } else {
        0
    }
}

/// The next code point is the ASCII byte `b`.
fn at(lexer: &Lexer<'_>, b: u8) -> bool {
    lexer.lookahead == i32::from(b)
}

fn advance(lexer: &mut Lexer<'_>) {
    lexer.advance(false);
}

fn skip(lexer: &mut Lexer<'_>) {
    lexer.advance(true);
}

fn symbol(lexer: &mut Lexer<'_>, symbol: usize) -> bool {
    lexer.result_symbol = symbol as u16;
    true
}

fn is_identifier_char(c: i32) -> bool {
    u8::try_from(c).is_ok_and(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// The lexer is at `#`: is it `#else`, `#elif` or `#endif`? Marks the end before the `#`.
fn is_preproc_closing_directive(lexer: &mut Lexer<'_>) -> bool {
    lexer.mark_end();
    advance(lexer);
    while at(lexer, b' ') || at(lexer, b'\t') {
        advance(lexer);
    }
    if !at(lexer, b'e') {
        return false;
    }
    advance(lexer);
    let rest: &[u8] = if at(lexer, b'l') {
        advance(lexer);
        if at(lexer, b's') {
            b"se"
        } else if at(lexer, b'i') {
            b"if"
        } else {
            return false;
        }
    } else {
        b"ndif"
    };
    for &b in rest {
        if !at(lexer, b) {
            return false;
        }
        advance(lexer);
    }
    !is_identifier_char(lexer.lookahead)
}

struct Scanner {
    indents: Vec<u16>,
    delimiters: Vec<u8>,
    /// C leaves it alone on `deserialize` of an empty buffer.
    inside_interpolated_string: bool,
    /// The newlines after a comment, up to the next code.
    comment_lines: Walk,
    /// The backslashes of a run of line continuations.
    continuations: Walk,
    /// The inside of a block comment without an end.
    unclosed: Walk,
}

impl Default for Scanner {
    fn default() -> Self {
        Scanner {
            indents: vec![0],
            delimiters: Vec::new(),
            inside_interpolated_string: false,
            comment_lines: Walk::default(),
            continuations: Walk::default(),
            unclosed: Walk::default(),
        }
    }
}

impl Scanner {
    /// Pops the delimiter and ends its string here.
    fn end_string(&mut self, lexer: &mut Lexer<'_>) -> bool {
        self.delimiters.pop();
        self.inside_interpolated_string = false;
        symbol(lexer, STRING_END)
    }

    /// The content of the string of `delimiter`, or its end. `None` when the input ends first.
    fn scan_string_content(&mut self, lexer: &mut Lexer<'_>, delimiter: u8) -> Option<bool> {
        let end_char = end_character(delimiter);
        let format = delimiter & FORMAT != 0;
        let mut has_content = false;
        while lexer.lookahead != 0 {
            if format && at(lexer, b'[') {
                lexer.mark_end();
                symbol(lexer, STRING_CONTENT);
                return Some(has_content);
            }
            if at(lexer, b'\\') {
                if delimiter & RAW != 0 {
                    // Over the backslash, an escaped quote or backslash, and a newline.
                    advance(lexer);
                    if lexer.lookahead == end_char || at(lexer, b'\\') {
                        advance(lexer);
                    }
                    if at(lexer, b'\r') {
                        advance(lexer);
                        if at(lexer, b'\n') {
                            advance(lexer);
                        }
                    } else if at(lexer, b'\n') {
                        advance(lexer);
                    }
                    continue;
                }
                lexer.mark_end();
                advance(lexer);
                if delimiter & BYTES == 0 && format && (at(lexer, b'[') || at(lexer, b']')) {
                    advance(lexer);
                    has_content = true;
                    continue;
                }
                symbol(lexer, STRING_CONTENT);
                return Some(has_content);
            } else if lexer.lookahead == end_char {
                if delimiter & BRACED != 0 {
                    lexer.mark_end();
                    advance(lexer);
                    if at(lexer, b'}') {
                        if has_content {
                            symbol(lexer, STRING_CONTENT);
                        } else {
                            advance(lexer);
                            lexer.mark_end();
                            self.end_string(lexer);
                        }
                        return Some(true);
                    }
                    has_content = true;
                    continue;
                }

                if delimiter & TRIPLE != 0 {
                    lexer.mark_end();
                    advance(lexer);
                    if lexer.lookahead == end_char {
                        advance(lexer);
                        if lexer.lookahead == end_char {
                            if has_content {
                                symbol(lexer, STRING_CONTENT);
                            } else {
                                advance(lexer);
                                lexer.mark_end();
                                self.end_string(lexer);
                            }
                            return Some(true);
                        }
                    }
                    lexer.mark_end();
                    symbol(lexer, STRING_CONTENT);
                    return Some(true);
                }
                if has_content {
                    lexer.mark_end();
                    symbol(lexer, STRING_CONTENT);
                    return Some(true);
                }
                advance(lexer);
                self.end_string(lexer);
                lexer.mark_end();
                return Some(true);
            } else if at(lexer, b'\n') && has_content && delimiter & (TRIPLE | BRACED) == 0 {
                return Some(false);
            }
            advance(lexer);
            has_content = true;
        }
        None
    }

    fn scan_string_start(&mut self, lexer: &mut Lexer<'_>) -> bool {
        let mut delimiter = 0;
        let mut braced = false;
        if at(lexer, b'@') {
            delimiter |= RAW;
            advance(lexer);
        }
        if at(lexer, b'{') {
            braced = true;
            advance(lexer);
        }
        if delimiter & RAW == 0 {
            delimiter |= FORMAT;
        }

        if at(lexer, b'`') {
            delimiter |= BACK_QUOTE;
            advance(lexer);
            lexer.mark_end();
        } else if at(lexer, b'\'') || at(lexer, b'"') {
            let quote = lexer.lookahead;
            delimiter |= if at(lexer, b'\'') {
                SINGLE_QUOTE
            } else {
                DOUBLE_QUOTE
            };
            advance(lexer);
            lexer.mark_end();
            if !braced && lexer.lookahead == quote {
                advance(lexer);
                if lexer.lookahead == quote {
                    advance(lexer);
                    lexer.mark_end();
                    delimiter |= TRIPLE;
                }
            }
        }

        if end_character(delimiter) == 0 {
            return false;
        }
        if braced {
            delimiter |= BRACED;
        }
        self.delimiters.push(delimiter);
        self.inside_interpolated_string = delimiter & FORMAT != 0;
        symbol(lexer, STRING_START)
    }
}

impl ExternalScanner for Scanner {
    fn scan(&mut self, lexer: &mut Lexer<'_>, valid_symbols: &[bool]) -> bool {
        let error_recovery_mode = valid_symbols[STRING_CONTENT] && valid_symbols[INDENT];

        if let Some(&delimiter) = self.delimiters.last()
            && !error_recovery_mode
        {
            // `[[` in a string is a literal `[`.
            if valid_symbols[ESCAPE_INTERPOLATION] && at(lexer, b'[') && delimiter & FORMAT != 0 {
                lexer.mark_end();
                advance(lexer);
                if at(lexer, b'[') {
                    advance(lexer);
                    lexer.mark_end();
                    return symbol(lexer, ESCAPE_INTERPOLATION);
                }
                return false;
            }
            if valid_symbols[STRING_CONTENT]
                && let Some(found) = self.scan_string_content(lexer, delimiter)
            {
                return found;
            }
        }

        lexer.mark_end();

        let mut found_end_of_line = false;
        let mut indent_length = 0u16;
        let mut first_comment_indent_length = -1i32;
        // After a newline that follows a comment, or a `\` with no end of line yet, the rest of
        // the walk depends on nothing before it.
        let (mut seen_line, mut seen_continuation) = (false, false);
        loop {
            if at(lexer, b'\n') {
                if first_comment_indent_length != -1 {
                    self.comment_lines.pass(lexer, &mut seen_line);
                }
                found_end_of_line = true;
                indent_length = 0;
                skip(lexer);
            } else if at(lexer, b' ') {
                indent_length = indent_length.wrapping_add(1);
                skip(lexer);
            } else if at(lexer, b'\r') || at(lexer, 0x0c) {
                indent_length = 0;
                skip(lexer);
            } else if at(lexer, b'\t') {
                indent_length = indent_length.wrapping_add(8);
                skip(lexer);
            } else if at(lexer, b'/')
                && (valid_symbols[INDENT] || valid_symbols[DEDENT] || valid_symbols[NEWLINE])
            {
                if !found_end_of_line {
                    return false;
                }
                let start = lexer.position().byte();
                skip(lexer);
                if at(lexer, b'/') {
                    if first_comment_indent_length == -1 {
                        first_comment_indent_length = i32::from(indent_length);
                    }
                    while lexer.lookahead != 0 && !at(lexer, b'\n') {
                        skip(lexer);
                    }
                    if at(lexer, b'\n') {
                        self.comment_lines.pass(lexer, &mut seen_line);
                        skip(lexer);
                    }
                    indent_length = 0;
                } else if at(lexer, b'*') {
                    if first_comment_indent_length == -1 {
                        first_comment_indent_length = i32::from(indent_length);
                    }
                    skip(lexer);
                    if self.unclosed.jump(lexer) {
                        continue; // at the end of input
                    }
                    let mut walk = Walk::start(lexer);
                    let mut closed = false;
                    while lexer.lookahead != 0 {
                        if at(lexer, b'*') {
                            skip(lexer);
                            if at(lexer, b'/') {
                                skip(lexer);
                                closed = true;
                                break;
                            }
                        } else {
                            if at(lexer, b'\n') {
                                indent_length = 0;
                            }
                            skip(lexer);
                        }
                    }
                    if closed && seen_line {
                        // A newline in the comment is not one between comments.
                        self.comment_lines
                            .except(start, lexer.position().byte() - 1);
                    } else if !closed && lexer.eof() {
                        walk.reach(lexer);
                        self.unclosed = walk;
                    }
                } else {
                    break;
                }
            } else if at(lexer, b'\\') {
                if !found_end_of_line {
                    self.continuations.pass(lexer, &mut seen_continuation);
                }
                skip(lexer);
                if at(lexer, b'\r') {
                    skip(lexer);
                }
                if at(lexer, b'\n') || lexer.eof() {
                    if seen_line {
                        // This newline keeps the indent.
                        let newline = lexer.position().byte();
                        self.comment_lines.except(newline, newline);
                    }
                    skip(lexer);
                } else {
                    return false;
                }
            } else if lexer.eof() {
                indent_length = 0;
                found_end_of_line = true;
                break;
            } else {
                break;
            }
        }

        if found_end_of_line {
            if let Some(&current) = self.indents.last() {
                let is_preprocessor_line = at(lexer, b'#');
                let can_preprocessor_dedent = is_preprocessor_line
                    && valid_symbols[DEDENT]
                    && is_preproc_closing_directive(lexer);

                if valid_symbols[INDENT] && indent_length > current && !is_preprocessor_line {
                    self.indents.push(indent_length);
                    return symbol(lexer, INDENT);
                }

                let next_tok_is_string_start = b"\"'`@{".iter().any(|&b| at(lexer, b));

                if (valid_symbols[DEDENT]
                    || (!valid_symbols[NEWLINE]
                        && !(valid_symbols[STRING_START] && next_tok_is_string_start)))
                    && indent_length < current
                    && !self.inside_interpolated_string
                    && (!is_preprocessor_line || can_preprocessor_dedent)
                    && first_comment_indent_length < i32::from(current)
                {
                    self.indents.pop();
                    return symbol(lexer, DEDENT);
                }
            }

            if valid_symbols[NEWLINE] && !error_recovery_mode {
                return symbol(lexer, NEWLINE);
            }
        }

        first_comment_indent_length == -1
            && valid_symbols[STRING_START]
            && self.scan_string_start(lexer)
    }

    /// C's layout: the flag, the delimiter count and bytes, the indents above the first.
    fn serialize(&self, buf: &mut [u8; SERIALIZATION_BUFFER_SIZE]) -> usize {
        buf[0] = u8::from(self.inside_interpolated_string);
        let count = self.delimiters.len().min(usize::from(u8::MAX));
        buf[1] = count as u8;
        let mut size = 2 + count;
        buf[2..size].copy_from_slice(&self.delimiters[..count]);
        // C writes its last indent past the buffer when only one byte is left; this stops.
        for indent in self.indents.iter().skip(1) {
            if size + 2 > SERIALIZATION_BUFFER_SIZE {
                break;
            }
            buf[size..size + 2].copy_from_slice(&indent.to_le_bytes());
            size += 2;
        }
        size
    }

    fn deserialize(&mut self, buf: &[u8]) {
        self.delimiters.clear();
        self.indents.clear();
        self.indents.push(0);
        if let [inside, count, rest @ ..] = buf {
            let (delimiters, indents) = rest.split_at(usize::from(*count));
            self.inside_interpolated_string = *inside != 0;
            self.delimiters.extend_from_slice(delimiters);
            self.indents.extend(
                indents
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|&b| u16::from_le_bytes(b)),
            );
        }
    }

    fn reset(&mut self) -> bool {
        // The next parse can have another source.
        *self = Scanner::default();
        true
    }
}

pub(crate) fn new() -> Box<dyn ExternalScanner> {
    Box::<Scanner>::default()
}
