//! Port of tree-sitter-blood 0.1.4 `src/scanner.c` (PyPI sdist): string content, raw strings, the
//! tokens that depend on a line break, and the lookahead that tells a closure header or a type
//! argument list from a block or a `<`. The C comments give the contract of each token. No state.
//!
//! Unlike C, the scanner keeps what a raw string without an end has shown of the source, until
//! `reset`: C reads the rest of the file again from every opening that it is called at, which
//! takes quadratic time. The results are those of C.

use arborist::{ExternalScanner, Lexer, LexerPosition, SERIALIZATION_BUFFER_SIZE};

// enum TokenType; the index is the external token index.
const STRING_CONTENT: usize = 0;
const RAW_STRING: usize = 1;
const NO_NL_LBRACKET: usize = 2;
const NO_NL_LPAREN: usize = 3;
const NO_NL_CLOSURE_LBRACE: usize = 4;
const MEMBER_DOT: usize = 5;
const VIEW_EOL: usize = 6;
const APPLIED_END: usize = 7;
const APPLIED_LBRACE: usize = 8;
const TYPE_ARG_NL: usize = 9;
const NO_POSTFIX_OPEN: usize = 10;
const NO_POSTFIX_BRACE: usize = 11;
const NO_DETACHED_DOT: usize = 12;
const NO_MEMBER_DOT: usize = 13;
const TYPE_ARGS_LT: usize = 14;
const ERROR_SENTINEL: usize = 15;

const MAX_NEST_DEPTH: usize = 64;
const MAX_LOOKAHEAD: usize = 4096;
const MAX_OPEN_ANGLES: usize = 32;
/// The `char buf[8]` of the C identifier reads.
const CAP: usize = 8;

#[derive(PartialEq, Eq)]
enum Raw {
    None,
    Ok,
    Err,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Ident {
    None,
    Plain,
    Raw,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Prev {
    Other,
    Dot,
    BraceKw,
    PipeOpen,
    PipeOpenLine,
}

/// `size_t *budget`: `None` is the C `NULL`, an unbounded lookahead.
type Budget<'a> = Option<&'a mut usize>;

fn is(c: i32, b: u8) -> bool {
    c == i32::from(b)
}

fn is_any(c: i32, set: &[u8]) -> bool {
    u8::try_from(c).is_ok_and(|b| set.contains(&b))
}

fn is_newline(c: i32) -> bool {
    is_any(c, b"\n\r")
}

fn is_hspace(c: i32) -> bool {
    is_any(c, b" \t\x0b\x0c") || matches!(c, 0xFEFF | 0x2060 | 0x200B)
}

fn is_string_stop(c: i32) -> bool {
    is_any(c, b"\"\\$")
}

fn is_digit(c: i32) -> bool {
    u8::try_from(c).is_ok_and(|b| b.is_ascii_digit())
}

fn is_upper(c: i32) -> bool {
    u8::try_from(c).is_ok_and(|b| b.is_ascii_uppercase())
}

fn is_ident_start(c: i32) -> bool {
    u8::try_from(c).is_ok_and(|b| b.is_ascii_alphabetic() || b == b'_')
}

fn is_ident_cont(c: i32) -> bool {
    is_ident_start(c) || is_digit(c)
}

fn advance_bounded(lexer: &mut Lexer<'_>, budget: &mut Budget<'_>) -> bool {
    if let Some(b) = budget {
        if **b == 0 {
            return false;
        }
        **b -= 1;
    }
    lexer.advance(false);
    true
}

/// Consumes the rest of an identifier.
fn skip_ident(lexer: &mut Lexer<'_>, budget: &mut Budget<'_>) -> bool {
    while !lexer.eof() && is_ident_cont(lexer.lookahead) {
        if !advance_bounded(lexer, budget) {
            return false;
        }
    }
    true
}

/// What a search for the end of a raw string saw, when it reached the end of input at `eof`.
/// It began at `from`. `closers` are the `"` that no later `"` has as many `#` after it as:
/// the position and that count, by position, so the counts fall.
struct Unclosed {
    from: u32,
    closers: Vec<(u32, u32)>,
    eof: LexerPosition,
}

impl Unclosed {
    /// No `"` at or after `from` has `hashes` `#` after it.
    fn rules_out(&self, from: u32, hashes: u32) -> bool {
        let next = self.closers.partition_point(|&(at, _)| at < from);
        from >= self.from && self.closers.get(next).is_none_or(|&(_, n)| n < hashes)
    }
}

fn scan_raw_string_after_r(
    lexer: &mut Lexer<'_>,
    budget: &mut Budget<'_>,
    unclosed: Option<&mut Option<Unclosed>>,
) -> Raw {
    let mut hashes = 0u32;
    while !lexer.eof() && is(lexer.lookahead, b'#') {
        if hashes == u32::MAX {
            return Raw::Err;
        }
        hashes += 1;
        if !advance_bounded(lexer, budget) {
            return Raw::Err;
        }
    }
    if lexer.eof() || !is(lexer.lookahead, b'"') {
        return Raw::None;
    }
    if !advance_bounded(lexer, budget) {
        return Raw::Err;
    }
    let from = lexer.position().byte();
    if let Some(Some(seen)) = unclosed.as_deref()
        && seen.rules_out(from, hashes)
        && lexer.skip_to(seen.eof)
    {
        return Raw::Err;
    }
    let mut closers: Vec<(u32, u32)> = Vec::new();
    while !lexer.eof() {
        if is(lexer.lookahead, b'"') {
            let at = lexer.position().byte();
            if !advance_bounded(lexer, budget) {
                return Raw::Err;
            }
            let mut k = 0;
            while k < hashes && !lexer.eof() && is(lexer.lookahead, b'#') {
                k += 1;
                if !advance_bounded(lexer, budget) {
                    return Raw::Err;
                }
            }
            if k == hashes {
                return Raw::Ok;
            }
            if unclosed.is_some() {
                while closers.last().is_some_and(|&(_, n)| n <= k) {
                    closers.pop();
                }
                closers.push((at, k));
            }
            continue;
        }
        if !advance_bounded(lexer, budget) {
            return Raw::Err;
        }
    }
    if let Some(unclosed) = unclosed {
        *unclosed = Some(Unclosed {
            from,
            closers,
            eof: lexer.position(),
        });
    }
    Raw::Err
}

fn peek_next_token_char(lexer: &mut Lexer<'_>, budget: &mut Budget<'_>, saw_nl: &mut bool) -> i32 {
    while !lexer.eof() {
        if is_newline(lexer.lookahead) {
            *saw_nl = true;
            if !advance_bounded(lexer, budget) {
                return 0;
            }
        } else if is_hspace(lexer.lookahead) {
            if !advance_bounded(lexer, budget) {
                return 0;
            }
        } else if is(lexer.lookahead, b'/') {
            if !advance_bounded(lexer, budget) {
                return 0;
            }
            if lexer.eof() || !is(lexer.lookahead, b'/') {
                return i32::from(b'/');
            }
            while !lexer.eof() && !is_newline(lexer.lookahead) {
                if !advance_bounded(lexer, budget) {
                    return 0;
                }
            }
        } else {
            return lexer.lookahead;
        }
    }
    0
}

fn skip_lookahead_trivia(
    lexer: &mut Lexer<'_>,
    budget: &mut Budget<'_>,
    saw_nl: &mut bool,
) -> bool {
    let c = peek_next_token_char(lexer, budget, saw_nl);
    c != 0 && !is(c, b'/')
}

/// The first bytes of an identifier; `len` saturates at `CAP + 1`, so a cut name equals none.
#[derive(Default)]
struct Name {
    buf: [u8; CAP],
    len: usize,
}

impl Name {
    fn eq(&self, lit: &str) -> bool {
        self.len <= CAP && &self.buf[..self.len] == lit.as_bytes()
    }
}

fn scan_ident(lexer: &mut Lexer<'_>, budget: &mut Budget<'_>, name: &mut Name) -> Ident {
    name.len = 0;
    let mut kind = Ident::Plain;
    if lexer.eof() || !is_ident_start(lexer.lookahead) {
        return Ident::None;
    }
    if is(lexer.lookahead, b'r') {
        if !advance_bounded(lexer, budget) {
            return Ident::None;
        }
        if !lexer.eof() && is(lexer.lookahead, b'#') {
            if !advance_bounded(lexer, budget) {
                return Ident::None;
            }
            if lexer.eof() || !is_ident_start(lexer.lookahead) {
                return Ident::None;
            }
            kind = Ident::Raw;
        } else {
            name.buf[0] = b'r';
            name.len = 1;
        }
    }
    while !lexer.eof() && is_ident_cont(lexer.lookahead) {
        if name.len < CAP {
            name.buf[name.len] = lexer.lookahead as u8;
            name.len += 1;
        } else if name.len == CAP {
            name.len += 1;
        }
        if !advance_bounded(lexer, budget) {
            return Ident::None;
        }
    }
    if name.len > 0 { kind } else { Ident::None }
}

fn skip_char_literal(lexer: &mut Lexer<'_>, budget: &mut Budget<'_>) -> bool {
    if !advance_bounded(lexer, budget) {
        return false;
    }
    while !lexer.eof() {
        if is(lexer.lookahead, b'\\') {
            if !advance_bounded(lexer, budget) {
                return false;
            }
            if lexer.eof() || is_newline(lexer.lookahead) {
                return false;
            }
            if !advance_bounded(lexer, budget) {
                return false;
            }
        } else if is(lexer.lookahead, b'\'') {
            return advance_bounded(lexer, budget);
        } else if is_newline(lexer.lookahead) || !advance_bounded(lexer, budget) {
            return false;
        }
    }
    false
}

/// `interp` is the C `INTERP_ALLOW`.
fn skip_string_or_block_string(
    lexer: &mut Lexer<'_>,
    budget: &mut Budget<'_>,
    depth: usize,
    interp: bool,
) -> bool {
    if !advance_bounded(lexer, budget) {
        return false;
    }
    let mut is_block = false;
    if !lexer.eof() && is(lexer.lookahead, b'"') {
        if !advance_bounded(lexer, budget) {
            return false;
        }
        if !lexer.eof() && is(lexer.lookahead, b'"') {
            if !interp || !advance_bounded(lexer, budget) {
                return false;
            }
            is_block = true;
        } else {
            return true;
        }
    }
    let mut quotes = 0;
    while !lexer.eof() {
        let c = lexer.lookahead;
        if is(c, b'\\') {
            quotes = 0;
            if !advance_bounded(lexer, budget) || lexer.eof() || !advance_bounded(lexer, budget) {
                return false;
            }
        } else if interp && is(c, b'$') {
            quotes = 0;
            if !advance_bounded(lexer, budget) {
                return false;
            }
            if !lexer.eof() && is(lexer.lookahead, b'$') {
                if !advance_bounded(lexer, budget) {
                    return false;
                }
            } else if !lexer.eof()
                && is(lexer.lookahead, b'{')
                && !skip_balanced(lexer, budget, b'{', depth + 1)
            {
                return false;
            }
        } else if is(c, b'"') {
            if !advance_bounded(lexer, budget) {
                return false;
            }
            if !is_block {
                return true;
            }
            quotes += 1;
            if quotes == 3 {
                return true;
            }
        } else {
            quotes = 0;
            if !advance_bounded(lexer, budget) {
                return false;
            }
        }
    }
    false
}

fn skip_balanced(lexer: &mut Lexer<'_>, budget: &mut Budget<'_>, open: u8, depth: usize) -> bool {
    if depth >= MAX_NEST_DEPTH {
        return false;
    }
    let mut stack = [0u8; MAX_NEST_DEPTH];
    let mut sp = 1;
    stack[0] = open;
    if !advance_bounded(lexer, budget) {
        return false;
    }
    while !lexer.eof() && sp > 0 {
        let c = lexer.lookahead;
        let ok = if is(c, b'/') {
            if !advance_bounded(lexer, budget) {
                return false;
            }
            if !lexer.eof() && is(lexer.lookahead, b'/') {
                while !lexer.eof() && !is_newline(lexer.lookahead) {
                    if !advance_bounded(lexer, budget) {
                        return false;
                    }
                }
            }
            true
        } else if is(c, b'"') {
            skip_string_or_block_string(lexer, budget, depth + sp, true)
        } else if is(c, b'\'') {
            skip_char_literal(lexer, budget)
        } else if is(c, b'r') {
            if !advance_bounded(lexer, budget) {
                return false;
            }
            match scan_raw_string_after_r(lexer, budget, None) {
                Raw::Err => false,
                Raw::None => skip_ident(lexer, budget),
                Raw::Ok => true,
            }
        } else if is_any(c, b"bc") {
            if !advance_bounded(lexer, budget) {
                return false;
            }
            if !lexer.eof() && is(lexer.lookahead, b'"') {
                skip_string_or_block_string(lexer, budget, depth + sp, false)
            } else {
                skip_ident(lexer, budget)
            }
        } else if is_ident_start(c) {
            skip_ident(lexer, budget)
        } else if is_any(c, b"([{") {
            if depth + sp >= MAX_NEST_DEPTH {
                return false;
            }
            stack[sp] = c as u8;
            sp += 1;
            advance_bounded(lexer, budget)
        } else if is_any(c, b")]}") {
            let want = match c as u8 {
                b')' => b'(',
                b']' => b'[',
                _ => b'{',
            };
            if stack[sp - 1] != want {
                return false;
            }
            sp -= 1;
            advance_bounded(lexer, budget)
        } else {
            advance_bounded(lexer, budget)
        };
        if !ok {
            return false;
        }
    }
    sp == 0
}

fn skip_brace_list(lexer: &mut Lexer<'_>, budget: &mut Budget<'_>) -> bool {
    if lexer.eof() || !is(lexer.lookahead, b'{') || !advance_bounded(lexer, budget) {
        return false;
    }
    let mut nl = false;
    loop {
        if !skip_lookahead_trivia(lexer, budget, &mut nl) {
            return false;
        }
        if is(lexer.lookahead, b'}') {
            return advance_bounded(lexer, budget);
        }
        let mut name = Name::default();
        if scan_ident(lexer, budget, &mut name) == Ident::None {
            return false;
        }
        loop {
            if !skip_lookahead_trivia(lexer, budget, &mut nl) {
                return false;
            }
            if !is(lexer.lookahead, b'.') {
                break;
            }
            if !advance_bounded(lexer, budget)
                || !skip_lookahead_trivia(lexer, budget, &mut nl)
                || scan_ident(lexer, budget, &mut name) == Ident::None
            {
                return false;
            }
        }
        if is(lexer.lookahead, b',') && !advance_bounded(lexer, budget) {
            return false;
        }
    }
}

fn scan_closure_header(lexer: &mut Lexer<'_>) -> bool {
    let mut left = MAX_LOOKAHEAD;
    let budget = &mut Some(&mut left);
    let mut nl = false;
    if !skip_lookahead_trivia(lexer, budget, &mut nl) {
        return false;
    }
    let mut lead_paren = false;
    let mut prev = Prev::Other;
    let mut name = Name::default();

    if is(lexer.lookahead, b'=') {
        return advance_bounded(lexer, budget) && !lexer.eof() && is(lexer.lookahead, b'>');
    }
    if is(lexer.lookahead, b'(') {
        lead_paren = true;
    } else {
        let kind = scan_ident(lexer, budget, &mut name);
        if kind == Ident::None {
            return false;
        }
        if kind == Ident::Plain
            && (name.eq("mut") || name.eq("move"))
            && (!skip_lookahead_trivia(lexer, budget, &mut nl)
                || scan_ident(lexer, budget, &mut name) == Ident::None)
        {
            return false;
        }
        if !skip_lookahead_trivia(lexer, budget, &mut nl) {
            return false;
        }
        let sep = lexer.lookahead;
        if is(sep, b'=') {
            return advance_bounded(lexer, budget) && !lexer.eof() && is(lexer.lookahead, b'>');
        }
        if !is_any(sep, b",:") || !advance_bounded(lexer, budget) {
            return false;
        }
        if is(sep, b':') {
            if !lexer.eof() && is(lexer.lookahead, b':') {
                return false;
            }
            prev = Prev::PipeOpen;
        }
    }

    // Open `(`, `[` (flipped to `;` after the array-length semicolon) and `<`.
    let mut stack = [0u8; MAX_NEST_DEPTH];
    let mut sp = 0;
    let mut pipes = 0;

    loop {
        let mut saw_nl = false;
        if !skip_lookahead_trivia(lexer, budget, &mut saw_nl) {
            return false;
        }
        if saw_nl && prev == Prev::PipeOpenLine {
            prev = Prev::Other;
        }

        let c = lexer.lookahead;
        if is(c, b'=') {
            if !advance_bounded(lexer, budget) || lexer.eof() || !is(lexer.lookahead, b'>') {
                return false;
            }
            return sp == 0 && pipes == 0;
        }
        if is(c, b'{') {
            if prev != Prev::BraceKw || !skip_brace_list(lexer, budget) {
                return false;
            }
            prev = Prev::Other;
        } else if is(c, b'$') {
            if !advance_bounded(lexer, budget) || !skip_lookahead_trivia(lexer, budget, &mut nl) {
                return false;
            }
            if is(lexer.lookahead, b'(') {
                if !skip_balanced(lexer, budget, b'(', sp) {
                    return false;
                }
            } else if scan_ident(lexer, budget, &mut name) == Ident::None {
                return false;
            }
            prev = Prev::Other;
        } else if is_any(c, b"([<") {
            if sp >= MAX_NEST_DEPTH {
                return false;
            }
            stack[sp] = c as u8;
            sp += 1;
            if !advance_bounded(lexer, budget) {
                return false;
            }
            prev = Prev::Other;
        } else if is_any(c, b")]>") {
            if sp == 0 {
                return false;
            }
            let top = stack[sp - 1];
            let ok = (is(c, b')') && top == b'(')
                || (is(c, b']') && (top == b'[' || top == b';'))
                || (is(c, b'>') && top == b'<');
            if !ok {
                return false;
            }
            sp -= 1;
            if !advance_bounded(lexer, budget) {
                return false;
            }
            prev = Prev::Other;
            if sp == 0 && lead_paren {
                if !skip_lookahead_trivia(lexer, budget, &mut nl)
                    || !is(lexer.lookahead, b'-')
                    || !advance_bounded(lexer, budget)
                    || lexer.eof()
                    || !is(lexer.lookahead, b'>')
                    || !advance_bounded(lexer, budget)
                {
                    return false;
                }
                lead_paren = false;
                prev = Prev::PipeOpen;
            }
        } else if is(c, b';') {
            if sp == 0 || stack[sp - 1] != b'[' {
                return false;
            }
            stack[sp - 1] = b';';
            if !advance_bounded(lexer, budget) {
                return false;
            }
            prev = Prev::Other;
        } else if is(c, b'|') {
            if !advance_bounded(lexer, budget) {
                return false;
            }
            if !lexer.eof() && is(lexer.lookahead, b'|') {
                // `||` is a single zero-argument pipe-closure type atom.
                if !advance_bounded(lexer, budget) {
                    return false;
                }
            } else if sp == 0 {
                if matches!(prev, Prev::PipeOpen | Prev::PipeOpenLine) {
                    if pipes >= MAX_NEST_DEPTH {
                        return false;
                    }
                    pipes += 1;
                } else if pipes > 0 {
                    pipes -= 1;
                } else {
                    return false;
                }
            }
            prev = Prev::Other;
        } else if is(c, b'-') {
            if !advance_bounded(lexer, budget)
                || lexer.eof()
                || !is(lexer.lookahead, b'>')
                || !advance_bounded(lexer, budget)
            {
                return false;
            }
            prev = if sp == 0 { Prev::PipeOpen } else { Prev::Other };
        } else if is(c, b':') {
            if !advance_bounded(lexer, budget) || (!lexer.eof() && is(lexer.lookahead, b':')) {
                return false;
            }
            prev = if sp == 0 { Prev::PipeOpen } else { Prev::Other };
        } else if is(c, b'.') {
            if !advance_bounded(lexer, budget) || (!lexer.eof() && is(lexer.lookahead, b'.')) {
                return false;
            }
            prev = Prev::Dot;
        } else if is(c, b',') {
            if !advance_bounded(lexer, budget) {
                return false;
            }
            prev = Prev::Other;
        } else if is_digit(c) {
            if sp == 0 || !matches!(stack[sp - 1], b'<' | b';') || !skip_ident(lexer, budget) {
                return false;
            }
            prev = Prev::Other;
        } else if is_ident_start(c) {
            let kind = scan_ident(lexer, budget, &mut name);
            if kind == Ident::None {
                return false;
            }
            let mut next = Prev::Other;
            let keyword = kind == Ident::Plain && prev != Prev::Dot;
            if keyword && (name.eq("from") || name.eq("fails")) {
                next = Prev::BraceKw;
            } else if keyword && sp == 0 {
                if name.eq("mut") || name.eq("move") {
                    next = Prev::PipeOpen;
                } else if name.eq("view") {
                    next = Prev::PipeOpenLine;
                }
            }
            prev = next;
        } else {
            return false;
        }
    }
}

fn angle_may_close(lexer: &mut Lexer<'_>) -> bool {
    // Brackets around each open `<`.
    let mut opened_in = [0i32; MAX_OPEN_ANGLES + 1];
    let mut depth = 1;
    let mut brackets = 0i32;
    let mut prev = i32::from(b'<');
    // The quote or newline ending what is stepped over.
    let mut skip_to = 0;
    let mut i = 0;
    while i < MAX_LOOKAHEAD && !lexer.eof() {
        let mut c = lexer.lookahead;
        if skip_to != 0 {
            if c == skip_to && (is(c, b'\n') || !is(prev, b'\\')) {
                skip_to = 0;
            }
        } else if is(c, b'/') && is(prev, b'/') {
            skip_to = i32::from(b'\n');
        } else if is_any(c, b"\"'") {
            skip_to = c;
        } else if is_any(c, b"([{") {
            brackets += 1;
        } else if is_any(c, b")]}") {
            brackets -= 1;
            while depth > 0 && opened_in[depth - 1] > brackets {
                depth -= 1;
            }
            if depth == 0 {
                return false;
            }
        } else if is(prev, b'<') && is_any(c, b"<=") {
            depth -= 1;
            if depth == 0 {
                return true; // `<<` and `<=` open nothing
            }
            c = 0;
        } else if is(c, b'<') {
            if depth == MAX_OPEN_ANGLES {
                return false;
            }
            opened_in[depth] = brackets;
            depth += 1;
        } else if is(c, b'>') && !is_any(prev, b"-=") && opened_in[depth - 1] == brackets {
            depth -= 1;
            if depth == 0 {
                return true;
            }
        }
        prev = if is(c, b'\\') && is(prev, b'\\') {
            0
        } else {
            c
        };
        lexer.advance(false);
        i += 1;
    }
    lexer.eof()
}

fn found(lexer: &mut Lexer<'_>, token: usize) -> bool {
    lexer.result_symbol = token as u16;
    true
}

#[derive(Default)]
struct Scanner {
    unclosed: Option<Unclosed>,
}

impl ExternalScanner for Scanner {
    fn scan(&mut self, lexer: &mut Lexer<'_>, valid: &[bool]) -> bool {
        if valid[ERROR_SENTINEL] {
            return false;
        }

        if valid[STRING_CONTENT] {
            if lexer.eof() || is_string_stop(lexer.lookahead) {
                return false;
            }
            lexer.advance(false);
            while !lexer.eof() && !is_string_stop(lexer.lookahead) {
                lexer.advance(false);
            }
            lexer.mark_end();
            return found(lexer, STRING_CONTENT);
        }

        if !valid[RAW_STRING]
            && !valid[NO_NL_LBRACKET]
            && !valid[NO_NL_LPAREN]
            && !valid[NO_NL_CLOSURE_LBRACE]
            && !valid[MEMBER_DOT]
            && !valid[VIEW_EOL]
            && !valid[APPLIED_END]
            && !valid[APPLIED_LBRACE]
            && !valid[TYPE_ARG_NL]
            && !valid[TYPE_ARGS_LT]
        {
            return false;
        }

        if valid[APPLIED_END] || valid[APPLIED_LBRACE] || valid[TYPE_ARG_NL] {
            lexer.mark_end();
        }

        let mut saw_newline = false;
        let mut saw_hspace = false;
        while !lexer.eof() {
            if is_newline(lexer.lookahead) {
                saw_newline = true;
                lexer.advance(true);
            } else if is_hspace(lexer.lookahead) {
                saw_hspace = true;
                lexer.advance(true);
            } else {
                break;
            }
        }
        if lexer.eof() {
            return valid[APPLIED_END] && found(lexer, APPLIED_END);
        }

        let mut nl = false;
        if valid[APPLIED_END] {
            let c = lexer.lookahead;
            if is(c, b'/') {
                lexer.advance(false);
                if !lexer.eof() && is(lexer.lookahead, b'/') {
                    return false;
                }
                return saw_newline && found(lexer, APPLIED_END);
            }
            if is_any(c, b")]},;") {
                return found(lexer, APPLIED_END);
            }
            if saw_newline {
                if is(c, b'.') {
                    lexer.advance(false);
                    if !lexer.eof() && is(lexer.lookahead, b'.') {
                        return found(lexer, APPLIED_END);
                    }
                    if !valid[MEMBER_DOT] || valid[NO_MEMBER_DOT] {
                        return found(lexer, APPLIED_END);
                    }
                    let mut next = if lexer.eof() { 0 } else { lexer.lookahead };
                    if is_upper(next) || is(next, b'{') {
                        return found(lexer, APPLIED_END);
                    }
                    lexer.mark_end();
                    if is_hspace(next) || is_newline(next) || is(next, b'/') {
                        next = peek_next_token_char(lexer, &mut None, &mut nl);
                        if is_upper(next) || is(next, b'{') {
                            return false;
                        }
                    }
                    return found(lexer, MEMBER_DOT);
                }
                // Before VIEW_EOL and RAW_STRING, so a next-line `v...` or `r...` does not
                // return false early; the next lex step scans that token.
                return found(lexer, APPLIED_END);
            }
        }

        if valid[APPLIED_LBRACE] && !saw_newline && is(lexer.lookahead, b'{') {
            return found(lexer, APPLIED_LBRACE);
        }

        if valid[TYPE_ARG_NL] && saw_newline {
            let c = lexer.lookahead;
            if is(c, b'f') {
                let mut left = MAX_LOOKAHEAD;
                let budget = &mut Some(&mut left);
                let mut name = Name::default();
                let kind = scan_ident(lexer, budget, &mut name);
                if kind == Ident::Plain && name.eq("from") {
                    if is(peek_next_token_char(lexer, budget, &mut nl), b'{') {
                        return false;
                    }
                } else if kind == Ident::Plain && name.eq("fails") {
                    let mut after_nl = false;
                    let next = peek_next_token_char(lexer, budget, &mut after_nl);
                    if is(next, b'{') || (!after_nl && is_ident_start(next)) {
                        return false;
                    }
                }
                return found(lexer, TYPE_ARG_NL);
            }
            if is_ident_start(c) || is_digit(c) || is_any(c, b"([|$") {
                return found(lexer, TYPE_ARG_NL);
            }
        }

        if valid[TYPE_ARGS_LT] && is(lexer.lookahead, b'<') {
            lexer.advance(false);
            lexer.mark_end();
            // `<<`, `<=` and `<<=` are operators.
            if is_any(lexer.lookahead, b"<=") || !angle_may_close(lexer) {
                return false;
            }
            return found(lexer, TYPE_ARGS_LT);
        }

        if valid[VIEW_EOL] && is(lexer.lookahead, b'v') {
            for &p in b"view" {
                if lexer.eof() || !is(lexer.lookahead, p) {
                    return false;
                }
                lexer.advance(false);
            }
            if !lexer.eof() && is_ident_cont(lexer.lookahead) {
                return false;
            }
            lexer.mark_end();
            while !lexer.eof() && is_hspace(lexer.lookahead) {
                lexer.advance(false);
            }
            if lexer.eof() {
                return false;
            }
            let mut eol = is_newline(lexer.lookahead);
            if !eol && is(lexer.lookahead, b'/') {
                lexer.advance(false);
                eol = !lexer.eof() && is(lexer.lookahead, b'/');
            }
            return eol && found(lexer, VIEW_EOL);
        }

        if valid[RAW_STRING] && is(lexer.lookahead, b'r') {
            lexer.advance(false);
            let unclosed = Some(&mut self.unclosed);
            if scan_raw_string_after_r(lexer, &mut None, unclosed) != Raw::Ok {
                return false;
            }
            lexer.mark_end();
            return found(lexer, RAW_STRING);
        }

        if valid[NO_NL_LBRACKET]
            && !valid[NO_POSTFIX_OPEN]
            && !saw_newline
            && is(lexer.lookahead, b'[')
        {
            lexer.advance(false);
            lexer.mark_end();
            return found(lexer, NO_NL_LBRACKET);
        }

        if valid[NO_NL_LPAREN]
            && !valid[NO_POSTFIX_OPEN]
            && !saw_newline
            && is(lexer.lookahead, b'(')
        {
            lexer.advance(false);
            lexer.mark_end();
            return found(lexer, NO_NL_LPAREN);
        }

        if valid[NO_NL_CLOSURE_LBRACE]
            && !valid[NO_POSTFIX_BRACE]
            && !saw_newline
            && is(lexer.lookahead, b'{')
        {
            lexer.advance(false);
            lexer.mark_end();
            return scan_closure_header(lexer) && found(lexer, NO_NL_CLOSURE_LBRACE);
        }

        if valid[MEMBER_DOT]
            && !valid[NO_MEMBER_DOT]
            && !(valid[NO_DETACHED_DOT] && !saw_newline && saw_hspace)
            && is(lexer.lookahead, b'.')
        {
            lexer.advance(false);
            lexer.mark_end();
            if !lexer.eof() && is(lexer.lookahead, b'.') {
                return false;
            }
            if saw_newline {
                let c = peek_next_token_char(lexer, &mut None, &mut nl);
                if is_upper(c) || is(c, b'{') {
                    return false;
                }
            }
            return found(lexer, MEMBER_DOT);
        }

        false
    }

    fn serialize(&self, _buf: &mut [u8; SERIALIZATION_BUFFER_SIZE]) -> usize {
        0
    }

    fn deserialize(&mut self, _buf: &[u8]) {}

    fn reset(&mut self) -> bool {
        // The next parse can have another source.
        self.unclosed = None;
        true
    }
}

pub(crate) fn new() -> Box<dyn ExternalScanner> {
    Box::new(Scanner::default())
}
