//! Port of tree-sitter-ocaml 0.26.0 `common/scanner.h` (copyright Max Brunsfeld and Pieter
//! Goetschalckx, MIT: `LICENSE`): comments, `{id|...|id}` quoted strings, string delimiters, line
//! number directives and NUL. The sdist does not ship the header; it is the one at tag v0.26.0.

use arborist::{ExternalScanner, Lexer, SERIALIZATION_BUFFER_SIZE};

use crate::cctype::{iswdigit, iswspace};

// enum TokenType; the index is the external token index.
const COMMENT: usize = 0;
const LEFT_QUOTED_STRING_DELIM: usize = 1;
const RIGHT_QUOTED_STRING_DELIM: usize = 2;
const STRING_DELIM: usize = 3;
const LINE_NUMBER_DIRECTIVE: usize = 4;
const NULL_CHARACTER: usize = 5;
const ERROR_SENTINEL: usize = 6;

/// The non-ASCII lower case letters of a quoted string id, sorted.
const LOWER_UTF8_CHARS: [i32; 35] = [
    0xdf, 0xe0, 0xe1, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xeb, 0xec, 0xed, 0xee,
    0xef, 0xf0, 0xf1, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf8, 0xf9, 0xfa, 0xfb, 0xfc, 0xfd, 0xfe, 0xff,
    0x153, 0x161, 0x17e,
];

/// ASCII letter, combining mark, composed letter; sorted by the first two.
const LOWER_UTF8_PAIRS: [(u8, i32, i32); 29] = [
    (b'a', 0x300, 0xe0),
    (b'a', 0x301, 0xe1),
    (b'a', 0x302, 0xe2),
    (b'a', 0x303, 0xe3),
    (b'a', 0x308, 0xe4),
    (b'a', 0x30a, 0xe5),
    (b'c', 0x327, 0xe7),
    (b'e', 0x300, 0xe8),
    (b'e', 0x301, 0xe9),
    (b'e', 0x302, 0xea),
    (b'e', 0x308, 0xeb),
    (b'i', 0x300, 0xec),
    (b'i', 0x301, 0xed),
    (b'i', 0x302, 0xee),
    (b'i', 0x308, 0xef),
    (b'n', 0x303, 0xf1),
    (b'o', 0x300, 0xf2),
    (b'o', 0x301, 0xf3),
    (b'o', 0x302, 0xf4),
    (b'o', 0x303, 0xf5),
    (b'o', 0x308, 0xf6),
    (b's', 0x30c, 0x161),
    (b'u', 0x300, 0xf9),
    (b'u', 0x301, 0xfa),
    (b'u', 0x302, 0xfb),
    (b'u', 0x308, 0xfc),
    (b'y', 0x301, 0xfd),
    (b'y', 0x308, 0xff),
    (b'z', 0x30c, 0x17e),
];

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

fn is_lowercase_ext(c: i32) -> bool {
    matches!(u8::try_from(c), Ok(b'a'..=b'z' | b'_')) || c >= 192
}

fn is_identstart(c: i32) -> bool {
    is_lowercase_ext(c) || matches!(u8::try_from(c), Ok(b'A'..=b'Z'))
}

fn is_identchar(c: i32) -> bool {
    is_identstart(c) || iswdigit(c) || c == i32::from(b'\'')
}

fn scan_identifier(lexer: &mut Lexer<'_>) -> bool {
    if !is_identstart(lexer.lookahead) {
        return false;
    }
    lexer.advance(false);
    while is_identchar(lexer.lookahead) {
        lexer.advance(false);
    }
    true
}

fn scan_extattrident(lexer: &mut Lexer<'_>) -> bool {
    while scan_identifier(lexer) {
        if !eat(lexer, b'.') {
            return true;
        }
    }
    false
}

/// The rest of a string literal in a comment, after its `"`.
fn scan_string(lexer: &mut Lexer<'_>) {
    loop {
        if eat(lexer, b'\\') {
            lexer.advance(false);
        } else if eat(lexer, b'"') || (lexer.lookahead == 0 && lexer.eof()) {
            return;
        } else {
            lexer.advance(false);
        }
    }
}

/// The next letter of a quoted string id, 0 if there is none.
fn scan_quoted_string_delim_char(lexer: &mut Lexer<'_>) -> i32 {
    let c = lexer.lookahead;
    if c == i32::from(b'_') {
        lexer.advance(false);
        return c;
    }
    if let Ok(letter @ b'a'..=b'z') = u8::try_from(c) {
        lexer.advance(false);
        let mark = lexer.lookahead;
        if (0x300..=0x327).contains(&mark)
            && let Ok(i) = LOWER_UTF8_PAIRS.binary_search_by_key(&(letter, mark), |p| (p.0, p.1))
        {
            lexer.advance(false);
            return LOWER_UTF8_PAIRS[i].2;
        }
        return c;
    }
    if LOWER_UTF8_CHARS.binary_search(&c).is_ok() {
        lexer.advance(false);
        return c;
    }
    0
}

/// What follows a `'` in a comment: a character literal is consumed. The result is the character
/// the comment scanner still has to look at, if this was no literal.
fn scan_character(lexer: &mut Lexer<'_>) -> i32 {
    let mut last = 0;
    let c = lexer.lookahead;
    match u8::try_from(c) {
        Ok(b'\\') => {
            lexer.advance(false);
            if iswdigit(lexer.lookahead) {
                lexer.advance(false);
                for _ in 0..2 {
                    if !iswdigit(lexer.lookahead) {
                        return 0;
                    }
                    lexer.advance(false);
                }
            } else {
                match u8::try_from(lexer.lookahead) {
                    Ok(b'x') => {
                        lexer.advance(false);
                        for _ in 0..2 {
                            let d = lexer.lookahead;
                            // towupper in the "C" locale: ASCII only.
                            if !iswdigit(d)
                                && !matches!(u8::try_from(d), Ok(b'A'..=b'F' | b'a'..=b'f'))
                            {
                                return 0;
                            }
                            lexer.advance(false);
                        }
                    }
                    Ok(b'o') => {
                        lexer.advance(false);
                        for _ in 0..3 {
                            if !iswdigit(lexer.lookahead) || lexer.lookahead > i32::from(b'7') {
                                return 0;
                            }
                            lexer.advance(false);
                        }
                    }
                    Ok(b'\'' | b'"' | b'\\' | b'n' | b't' | b'b' | b'r' | b' ') => {
                        last = lexer.lookahead;
                        lexer.advance(false);
                    }
                    _ => return 0,
                }
            }
        }
        Ok(b'\'') => {}
        Ok(b'\r') => {
            lexer.advance(false);
            while eat(lexer, b'\r') {}
            if !eat(lexer, b'\n') {
                return 0;
            }
        }
        _ if c == 0 && lexer.eof() => return 0,
        // `lookahead < 256`; invalid UTF-8 (-1) is below it too.
        _ => {
            if c >= 256 {
                return 0;
            }
            last = c;
            lexer.advance(false);
        }
    }
    if eat(lexer, b'\'') { 0 } else { last }
}

#[derive(Default)]
struct Scanner {
    in_string: bool,
    /// C `quoted_string_id`: it only grows, and keeps its old contents past `len`, because
    /// serialize and deserialize copy `len` BYTES of it, not `len` code points.
    id: Vec<i32>,
    /// C `quoted_string_id_length`.
    len: usize,
}

impl Scanner {
    fn push(&mut self, c: i32) {
        if self.len < self.id.len() {
            self.id[self.len] = c;
        } else {
            self.id.push(c);
        }
        self.len += 1;
    }

    fn scan_left_quoted_string_delimiter(&mut self, lexer: &mut Lexer<'_>) -> bool {
        loop {
            let c = scan_quoted_string_delim_char(lexer);
            if c == 0 {
                break;
            }
            self.push(c);
        }
        if eat(lexer, b'|') {
            self.in_string = true;
            true
        } else {
            self.len = 0;
            false
        }
    }

    fn scan_right_quoted_string_delimiter(&mut self, lexer: &mut Lexer<'_>) -> bool {
        for &c in &self.id[..self.len] {
            if scan_quoted_string_delim_char(lexer) != c {
                return false;
            }
        }
        if !at(lexer, b'}') {
            return false;
        }
        self.in_string = false;
        self.len = 0;
        true
    }

    fn scan_quoted_string(&mut self, lexer: &mut Lexer<'_>) -> bool {
        if !self.scan_left_quoted_string_delimiter(lexer) {
            return false;
        }
        loop {
            if eat(lexer, b'|') {
                if self.scan_right_quoted_string_delimiter(lexer) {
                    return true;
                }
            } else if lexer.lookahead == 0 && lexer.eof() {
                return false;
            } else {
                lexer.advance(false);
            }
        }
    }

    /// The rest of a comment, after its `(`. C recurses for a nested comment; a depth count does
    /// the same (an unterminated one ends every level at EOF) with no stack overflow.
    fn scan_comment(&mut self, lexer: &mut Lexer<'_>) -> bool {
        if !eat(lexer, b'*') {
            return false;
        }
        let mut depth = 1usize;
        // A character `scan_character` consumed that still has to be looked at.
        let mut last = 0;
        loop {
            let c = if last != 0 { last } else { lexer.lookahead };
            // Consumes `c` unless it is already consumed.
            let take = |lexer: &mut Lexer<'_>, last: &mut i32| {
                if *last != 0 {
                    *last = 0;
                } else {
                    lexer.advance(false);
                }
            };
            match u8::try_from(c) {
                Ok(b'(') => {
                    take(lexer, &mut last);
                    if eat(lexer, b'*') {
                        depth += 1;
                    }
                }
                Ok(b'*') => {
                    take(lexer, &mut last);
                    if eat(lexer, b')') {
                        depth -= 1;
                        if depth == 0 {
                            return true;
                        }
                    }
                }
                Ok(b'\'') => {
                    take(lexer, &mut last);
                    last = scan_character(lexer);
                }
                Ok(b'"') => {
                    take(lexer, &mut last);
                    scan_string(lexer);
                }
                Ok(b'{') => {
                    take(lexer, &mut last);
                    if eat(lexer, b'%') {
                        eat(lexer, b'%');
                        if !scan_extattrident(lexer) {
                            continue;
                        }
                        while iswspace(lexer.lookahead) {
                            lexer.advance(false);
                        }
                    }
                    if self.scan_quoted_string(lexer) {
                        lexer.advance(false);
                    }
                }
                _ if c == 0 => {
                    if lexer.eof() {
                        return true;
                    }
                    take(lexer, &mut last);
                }
                _ => {
                    if scan_identifier(lexer) || last != 0 {
                        last = 0;
                    } else {
                        lexer.advance(false);
                    }
                }
            }
        }
    }

    fn scan_line_number_directive(lexer: &mut Lexer<'_>) -> bool {
        let skip_blanks = |lexer: &mut Lexer<'_>| {
            while at(lexer, b' ') || at(lexer, b'\t') {
                lexer.advance(false);
            }
        };
        let in_line = |lexer: &Lexer<'_>| !at(lexer, b'\n') && !at(lexer, b'\r') && !lexer.eof();

        lexer.advance(false);
        skip_blanks(lexer);
        if !iswdigit(lexer.lookahead) {
            return false;
        }
        while iswdigit(lexer.lookahead) {
            lexer.advance(false);
        }
        skip_blanks(lexer);
        if !eat(lexer, b'"') {
            return false;
        }
        while in_line(lexer) && !at(lexer, b'"') {
            lexer.advance(false);
        }
        if !eat(lexer, b'"') {
            return false;
        }
        while in_line(lexer) {
            lexer.advance(false);
        }
        true
    }
}

impl ExternalScanner for Scanner {
    fn scan(&mut self, lexer: &mut Lexer<'_>, valid_symbols: &[bool]) -> bool {
        if !valid_symbols[ERROR_SENTINEL]
            && valid_symbols[LEFT_QUOTED_STRING_DELIM]
            && (is_lowercase_ext(lexer.lookahead) || at(lexer, b'|'))
        {
            lexer.result_symbol = LEFT_QUOTED_STRING_DELIM as u16;
            return self.scan_left_quoted_string_delimiter(lexer);
        }

        if !valid_symbols[ERROR_SENTINEL]
            && valid_symbols[RIGHT_QUOTED_STRING_DELIM]
            && at(lexer, b'|')
        {
            lexer.advance(false);
            lexer.result_symbol = RIGHT_QUOTED_STRING_DELIM as u16;
            return self.scan_right_quoted_string_delimiter(lexer);
        }

        if self.in_string && valid_symbols[STRING_DELIM] && eat(lexer, b'"') {
            self.in_string = false;
            lexer.result_symbol = STRING_DELIM as u16;
            return true;
        }

        while iswspace(lexer.lookahead) {
            lexer.advance(true);
        }

        if !self.in_string && valid_symbols[STRING_DELIM] && eat(lexer, b'"') {
            self.in_string = true;
            lexer.result_symbol = STRING_DELIM as u16;
            return true;
        }

        if !self.in_string
            && valid_symbols[LINE_NUMBER_DIRECTIVE]
            && at(lexer, b'#')
            && lexer.get_column() == 0
        {
            lexer.result_symbol = LINE_NUMBER_DIRECTIVE as u16;
            return Self::scan_line_number_directive(lexer);
        }

        if !self.in_string && valid_symbols[COMMENT] && eat(lexer, b'(') {
            lexer.result_symbol = COMMENT as u16;
            return self.scan_comment(lexer);
        }

        if valid_symbols[NULL_CHARACTER] && lexer.lookahead == 0 && !lexer.eof() {
            lexer.advance(false);
            lexer.result_symbol = NULL_CHARACTER as u16;
            return true;
        }

        false
    }

    fn serialize(&self, buf: &mut [u8; SERIALIZATION_BUFFER_SIZE]) -> usize {
        buf[0] = u8::from(self.in_string);
        if self.len >= SERIALIZATION_BUFFER_SIZE {
            return 1;
        }
        let bytes = self.id.iter().flat_map(|c| c.to_le_bytes());
        for (out, b) in buf[1..=self.len].iter_mut().zip(bytes) {
            *out = b;
        }
        self.len + 1
    }

    fn deserialize(&mut self, buf: &[u8]) {
        let Some((&in_string, id)) = buf.split_first() else {
            self.in_string = false;
            self.len = 0;
            return;
        };
        self.in_string = in_string != 0;
        if self.id.len() < id.len() {
            self.id.resize(id.len(), 0);
        }
        for (i, &b) in id.iter().enumerate() {
            let mut word = self.id[i / 4].to_le_bytes();
            word[i % 4] = b;
            self.id[i / 4] = i32::from_le_bytes(word);
        }
        self.len = id.len();
    }

    fn reset(&mut self) -> bool {
        *self = Self::default();
        true
    }
}

pub(crate) fn new() -> Box<dyn ExternalScanner> {
    Box::<Scanner>::default()
}
