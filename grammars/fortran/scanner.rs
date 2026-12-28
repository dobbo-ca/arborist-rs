//! Port of tree-sitter-fortran 0.6.0 `src/scanner.c` (copyright tree-sitter-fortran authors, MIT:
//! `LICENSE`): ends of statements, line continuations, number, BOZ, string and Hollerith literals,
//! and the stack of open labelled `do` loops. C passes some code points through a `char`, so there
//! only the low byte counts (`as u8`).

use arborist::{ExternalScanner, Lexer, SERIALIZATION_BUFFER_SIZE};

use crate::cctype::{iswalnum, iswalpha, iswdigit, iswspace, iswxdigit};

// enum TokenType; the index is the external token index.
const LINE_CONTINUATION: usize = 0;
const INTEGER_LITERAL: usize = 1;
const FLOAT_LITERAL: usize = 2;
const BOZ_LITERAL: usize = 3;
const STRING_LITERAL: usize = 4;
const STRING_LITERAL_KIND: usize = 5;
const END_OF_STATEMENT: usize = 6;
const PREPROC_UNARY_OPERATOR: usize = 7;
const HOLLERITH_CONSTANT: usize = 8;
const DO_LABEL: usize = 9;
const DO_LABEL_VIRTUAL: usize = 10;
const DO_LABEL_CONTINUE: usize = 11;

const MAX_LABEL_STACK: usize = 100;

#[derive(PartialEq, Eq, Clone, Copy)]
enum Number {
    None,
    Integer,
    Float,
}

/// The next code point is the ASCII byte `b`.
fn at(lexer: &Lexer<'_>, b: u8) -> bool {
    lexer.lookahead == i32::from(b)
}

fn symbol(lexer: &mut Lexer<'_>, symbol: usize) -> bool {
    lexer.result_symbol = symbol as u16;
    true
}

fn advance(lexer: &mut Lexer<'_>) {
    lexer.advance(false);
}

fn skip(lexer: &mut Lexer<'_>) {
    lexer.advance(true);
}

fn iswblank(c: i32) -> bool {
    c == 32 || c == 9
}

fn is_identifier_char(c: i32) -> bool {
    iswalnum(i32::from(c as u8)) || c as u8 == b'_'
}

fn is_boz_sentinel(c: i32) -> bool {
    matches!(c as u8, b'B' | b'b' | b'O' | b'o' | b'Z' | b'z')
}

fn is_exp_sentinel(c: i32) -> bool {
    matches!(c as u8, b'D' | b'd' | b'E' | b'e' | b'Q' | b'q')
}

/// In the middle of a literal, `&` is required in both lines.
fn skip_literal_continuation_sequence(lexer: &mut Lexer<'_>) -> bool {
    if !at(lexer, b'&') {
        return true;
    }
    advance(lexer);
    while iswspace(lexer.lookahead) {
        advance(lexer);
    }
    if at(lexer, b'&') {
        advance(lexer);
        return true;
    }
    false
}

/// Consumes digits over continuation lines. With `out`, also the value and count of the first
/// seven digits.
fn scan_int(lexer: &mut Lexer<'_>, mut out: Option<(&mut i32, &mut u32)>) -> bool {
    if !iswdigit(lexer.lookahead) {
        return false;
    }
    loop {
        while iswdigit(lexer.lookahead) {
            if let Some((value, count)) = out.as_mut()
                && **count < 7
            {
                **value = **value * 10 + (lexer.lookahead - i32::from(b'0'));
                **count += 1;
            }
            advance(lexer);
        }
        lexer.mark_end();

        if at(lexer, b'&') && skip_literal_continuation_sequence(lexer) {
            continue;
        }
        return true;
    }
}

/// An integer or float of the forms 1XXX, 1.0XXX, 0.1XXX, 1.XDX, .1X etc., with the value and
/// digit count of its leading digits.
fn scan_number(lexer: &mut Lexer<'_>) -> (Number, i32, u32) {
    let mut kind = Number::Integer;
    let (mut value, mut count) = (0, 0);
    let mut digits = scan_int(lexer, Some((&mut value, &mut count)));

    if at(lexer, b'.') {
        advance(lexer);
        if digits && !iswalnum(lexer.lookahead) {
            lexer.mark_end();
        }
        kind = Number::Float;
    }

    digits = scan_int(lexer, None) || digits;

    if digits && is_exp_sentinel(lexer.lookahead) {
        advance(lexer);
        if at(lexer, b'+') || at(lexer, b'-') {
            advance(lexer);
            lexer.mark_end();
        }
        if !scan_int(lexer, None) {
            // A valid number token with junk after it.
            return (Number::Integer, value, count);
        }
        kind = Number::Float;
    }

    if !digits {
        kind = Number::None;
    }
    (kind, value, count)
}

fn scan_boz(lexer: &mut Lexer<'_>) -> bool {
    lexer.result_symbol = BOZ_LITERAL as u16;
    let mut boz_prefix = false;
    if is_boz_sentinel(lexer.lookahead) {
        advance(lexer);
        boz_prefix = true;
    }
    if !(at(lexer, b'\'') || at(lexer, b'"')) {
        return false;
    }
    let quote = lexer.lookahead;
    advance(lexer);
    if !iswxdigit(lexer.lookahead) {
        return false;
    }
    while iswxdigit(lexer.lookahead) {
        advance(lexer);
    }
    if lexer.lookahead != quote {
        return false;
    }
    advance(lexer);
    if !boz_prefix && !is_boz_sentinel(lexer.lookahead) {
        return false;
    }
    lexer.mark_end();
    true
}

/// `nH<text>`, where `n` is the number of characters in `<text>`.
fn scan_hollerith_constant(lexer: &mut Lexer<'_>) -> bool {
    let mut length = 0u32;
    while iswdigit(lexer.lookahead) {
        let new_length = length
            .wrapping_mul(10)
            .wrapping_add((lexer.lookahead - i32::from(b'0')) as u32);
        if new_length < length {
            return false;
        }
        length = new_length;
        advance(lexer);

        if !skip_literal_continuation_sequence(lexer) {
            return false;
        }
    }

    if length == 0 || !(at(lexer, b'H') || at(lexer, b'h')) {
        return false;
    }
    advance(lexer);

    for _ in 0..length {
        if lexer.lookahead == 0 || lexer.eof() {
            return false;
        }
        if !skip_literal_continuation_sequence(lexer) {
            return false;
        }
        advance(lexer);
    }
    lexer.mark_end();
    symbol(lexer, HOLLERITH_CONSTANT)
}

fn scan_string_literal_kind(lexer: &mut Lexer<'_>) -> bool {
    if !iswalpha(lexer.lookahead) {
        return false;
    }
    lexer.result_symbol = STRING_LITERAL_KIND as u16;

    // Two characters of lookahead to see `_"`.
    let mut current = 0u8;
    while is_identifier_char(lexer.lookahead) && !lexer.eof() {
        current = lexer.lookahead as u8;
        // The trailing underscore is not part of the kind.
        if at(lexer, b'_') {
            lexer.mark_end();
        }
        advance(lexer);
    }

    current == b'_' && (at(lexer, b'"') || at(lexer, b'\''))
}

fn scan_string_literal(lexer: &mut Lexer<'_>) -> bool {
    let opening_quote = lexer.lookahead as u8;
    if opening_quote != b'"' && opening_quote != b'\'' {
        return false;
    }
    advance(lexer);
    lexer.result_symbol = STRING_LITERAL as u16;

    while !at(lexer, b'\n') && !lexer.eof() {
        // A continuation inside the literal.
        if at(lexer, b'&') {
            advance(lexer);
            while iswblank(lexer.lookahead) {
                advance(lexer);
            }
            if at(lexer, b'\n') || at(lexer, b'\r') {
                while iswspace(lexer.lookahead) {
                    advance(lexer);
                }
            }
            continue;
        }

        if at(lexer, opening_quote) {
            advance(lexer);
            lexer.mark_end();
            skip_literal_continuation_sequence(lexer);
            if !at(lexer, opening_quote) {
                return true;
            }
        }
        advance(lexer);
    }
    false
}

fn scan_preproc_unary_operator(lexer: &mut Lexer<'_>) -> bool {
    if at(lexer, b'!') || at(lexer, b'~') || at(lexer, b'-') || at(lexer, b'+') {
        advance(lexer);
        return symbol(lexer, PREPROC_UNARY_OPERATOR);
    }
    false
}

#[derive(Default)]
struct Scanner {
    in_line_continuation: bool,
    /// Open labelled `do` loops: label and how many loops share it, at most `MAX_LABEL_STACK`.
    labels: Vec<(i32, i32)>,
    /// Virtual label tokens still to close loops.
    pending_label_virtual: i32,
    /// An end of statement is due right after a virtual label token.
    is_pending_eos_virtual: bool,
}

impl Scanner {
    fn scan_end_of_statement(&self, lexer: &mut Lexer<'_>) -> bool {
        if lexer.eof() {
            skip(lexer);
            return symbol(lexer, END_OF_STATEMENT);
        }
        if self.in_line_continuation {
            return false;
        }
        // `\n`, `\r\n` or `\r`; a comment also ends the statement, without being consumed.
        if at(lexer, b'\r') {
            skip(lexer);
            if at(lexer, b'\n') {
                skip(lexer);
            }
        } else if at(lexer, b'\n') {
            skip(lexer);
        } else if !at(lexer, b'!') {
            return false;
        }
        symbol(lexer, END_OF_STATEMENT)
    }

    fn scan_start_line_continuation(&mut self, lexer: &mut Lexer<'_>) -> bool {
        self.in_line_continuation = at(lexer, b'&');
        if !self.in_line_continuation {
            return false;
        }
        advance(lexer);
        symbol(lexer, LINE_CONTINUATION)
    }

    fn scan_end_line_continuation(&mut self, lexer: &mut Lexer<'_>) -> bool {
        // Everything except comments ends a line continuation.
        if !self.in_line_continuation || at(lexer, b'!') {
            return false;
        }
        self.in_line_continuation = false;
        if at(lexer, b'&') {
            advance(lexer);
        }
        symbol(lexer, LINE_CONTINUATION)
    }

    fn track_labeled_do(&mut self, label: i32) {
        match self.labels.last_mut() {
            Some((l, count)) if *l == label => *count = count.wrapping_add(1),
            _ => {
                if self.labels.len() < MAX_LABEL_STACK {
                    self.labels.push((label, 1));
                }
            }
        }
    }

    fn scan_do_label_eos(&mut self, lexer: &mut Lexer<'_>) -> bool {
        if !self.is_pending_eos_virtual {
            return false;
        }
        self.is_pending_eos_virtual = false;
        symbol(lexer, END_OF_STATEMENT)
    }

    fn scan_do_label_pending(&mut self, lexer: &mut Lexer<'_>) -> bool {
        if self.pending_label_virtual <= 0 {
            return false;
        }
        if self.pending_label_virtual > 1 {
            self.pending_label_virtual -= 1;
            self.is_pending_eos_virtual = true;
            symbol(lexer, DO_LABEL_VIRTUAL)
        } else {
            self.pending_label_virtual = 0;
            symbol(lexer, DO_LABEL_CONTINUE)
        }
    }

    fn scan_do_label_continue(&mut self, lexer: &mut Lexer<'_>, label: i32) -> bool {
        let loops_to_close = match self.labels.last() {
            Some(&(l, count)) if l == label => {
                self.labels.pop();
                count
            }
            _ => 0,
        };
        if loops_to_close == 0 {
            return false;
        }
        self.pending_label_virtual = loops_to_close;
        self.is_pending_eos_virtual = false;
        self.scan_do_label_pending(lexer);
        true
    }

    fn scan_label_number_boz(&mut self, lexer: &mut Lexer<'_>, valid_symbols: &[bool]) -> bool {
        let (kind, value, digit_count) = scan_number(lexer);

        // A do label has at most 5 digits.
        if kind == Number::Integer && digit_count < 6 {
            if valid_symbols[DO_LABEL] {
                self.track_labeled_do(value);
                return symbol(lexer, DO_LABEL);
            }
            if valid_symbols[DO_LABEL_CONTINUE] && self.scan_do_label_continue(lexer, value) {
                return true;
            }
        }

        match kind {
            Number::Integer => symbol(lexer, INTEGER_LITERAL),
            Number::Float => symbol(lexer, FLOAT_LITERAL),
            Number::None => scan_boz(lexer),
        }
    }
}

impl ExternalScanner for Scanner {
    fn scan(&mut self, lexer: &mut Lexer<'_>, valid_symbols: &[bool]) -> bool {
        // Pending virtual labels and ends of statements first.
        if valid_symbols[END_OF_STATEMENT] && self.scan_do_label_eos(lexer) {
            return true;
        }
        if (valid_symbols[DO_LABEL_CONTINUE] || valid_symbols[DO_LABEL_VIRTUAL])
            && self.scan_do_label_pending(lexer)
        {
            return true;
        }

        while iswblank(lexer.lookahead) {
            skip(lexer);
        }
        if valid_symbols[END_OF_STATEMENT] && self.scan_end_of_statement(lexer) {
            return true;
        }
        // In a line continuation or between statements: newlines go too.
        while iswspace(lexer.lookahead) {
            skip(lexer);
        }
        if self.scan_end_line_continuation(lexer) {
            return true;
        }
        if valid_symbols[STRING_LITERAL] && scan_string_literal(lexer) {
            return true;
        }
        if valid_symbols[HOLLERITH_CONSTANT] && scan_hollerith_constant(lexer) {
            return true;
        }
        if (valid_symbols[INTEGER_LITERAL]
            || valid_symbols[FLOAT_LITERAL]
            || valid_symbols[BOZ_LITERAL]
            || valid_symbols[DO_LABEL]
            || valid_symbols[DO_LABEL_CONTINUE])
            && self.scan_label_number_boz(lexer, valid_symbols)
        {
            return true;
        }
        if valid_symbols[PREPROC_UNARY_OPERATOR] && scan_preproc_unary_operator(lexer) {
            return true;
        }
        if self.scan_start_line_continuation(lexer) {
            return true;
        }
        // Much lookahead, so last.
        valid_symbols[STRING_LITERAL_KIND] && scan_string_literal_kind(lexer)
    }

    /// C's layout: the flag, the depth, the labels, the counts, the pending count, the flag.
    fn serialize(&self, buf: &mut [u8; SERIALIZATION_BUFFER_SIZE]) -> usize {
        let mut size = 0;
        let mut put = |bytes: &[u8]| {
            buf[size..size + bytes.len()].copy_from_slice(bytes);
            size += bytes.len();
        };
        put(&[u8::from(self.in_line_continuation)]);
        put(&(self.labels.len() as i32).to_le_bytes());
        for (label, _) in &self.labels {
            put(&label.to_le_bytes());
        }
        for (_, count) in &self.labels {
            put(&count.to_le_bytes());
        }
        put(&self.pending_label_virtual.to_le_bytes());
        put(&[u8::from(self.is_pending_eos_virtual)]);
        size
    }

    fn deserialize(&mut self, buf: &[u8]) {
        self.reset();
        let Some((&continuation, rest)) = buf.split_first() else {
            return;
        };
        let int = |i: usize| i32::from_le_bytes(std::array::from_fn(|k| rest[4 * i + k]));
        let depth = int(0) as usize;
        self.in_line_continuation = continuation != 0;
        self.labels
            .extend((0..depth).map(|i| (int(1 + i), int(1 + depth + i))));
        self.pending_label_virtual = int(1 + 2 * depth);
        self.is_pending_eos_virtual = rest[4 * (2 + 2 * depth)] != 0;
    }

    fn reset(&mut self) -> bool {
        self.in_line_continuation = false;
        self.labels.clear();
        self.pending_label_virtual = 0;
        self.is_pending_eos_virtual = false;
        true
    }
}

pub(crate) fn new() -> Box<dyn ExternalScanner> {
    Box::<Scanner>::default()
}
