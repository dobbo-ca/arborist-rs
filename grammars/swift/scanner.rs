//! Port of tree-sitter-swift 0.7.4 `src/scanner.c` (PyPI sdist): state, serialize,
//! deserialize and scan.
//!
//! Unlike C, the scanner keeps what some walks have seen of the source (`Walk`), until `reset`.
//! The results are those of C.

use std::collections::BTreeSet;

use crate::cctype::{iswalnum, iswspace};
use crate::lex::Walk;
use arborist::SERIALIZATION_BUFFER_SIZE;

// enum TokenType; the index is the external token index.
#[allow(dead_code)]
mod tok {
    pub const BLOCK_COMMENT: u16 = 0;
    pub const RAW_STR_PART: u16 = 1;
    pub const RAW_STR_CONTINUING_INDICATOR: u16 = 2;
    pub const RAW_STR_END_PART: u16 = 3;
    pub const IMPLICIT_SEMI: u16 = 4;
    pub const EXPLICIT_SEMI: u16 = 5;
    pub const ARROW_OPERATOR: u16 = 6;
    pub const DOT_OPERATOR: u16 = 7;
    pub const CONJUNCTION_OPERATOR: u16 = 8;
    pub const DISJUNCTION_OPERATOR: u16 = 9;
    pub const NIL_COALESCING_OPERATOR: u16 = 10;
    pub const DOUBLE_OPTIONAL: u16 = 11;
    pub const EQUAL_SIGN: u16 = 12;
    pub const EQ_EQ: u16 = 13;
    pub const PLUS_THEN_WS: u16 = 14;
    pub const MINUS_THEN_WS: u16 = 15;
    pub const BANG: u16 = 16;
    pub const THROWS_KEYWORD: u16 = 17;
    pub const RETHROWS_KEYWORD: u16 = 18;
    pub const DEFAULT_KEYWORD: u16 = 19;
    pub const WHERE_KEYWORD: u16 = 20;
    pub const ELSE_KEYWORD: u16 = 21;
    pub const CATCH_KEYWORD: u16 = 22;
    pub const AS_KEYWORD: u16 = 23;
    pub const AS_QUEST: u16 = 24;
    pub const AS_BANG: u16 = 25;
    pub const ASYNC_KEYWORD: u16 = 26;
    pub const CUSTOM_OPERATOR: u16 = 27;
    pub const HASH_SYMBOL: u16 = 28;
    pub const DIRECTIVE_IF: u16 = 29;
    pub const DIRECTIVE_ELSEIF: u16 = 30;
    pub const DIRECTIVE_ELSE: u16 = 31;
    pub const DIRECTIVE_ENDIF: u16 = 32;
    pub const FAKE_TRY_BANG: u16 = 33;
}

const TOKEN_COUNT: u64 = 34;
const OPERATOR_COUNT: usize = 20;

// enum OperatorIndex
const OPERATOR_INDEX_ARROW: u8 = 0;
const OPERATOR_INDEX_DOT: u8 = 1;
const OPERATOR_INDEX_CONJUNCTION: u8 = 2;
const OPERATOR_INDEX_DISJUNCTION: u8 = 3;
const OPERATOR_INDEX_NIL_COALESCING: u8 = 4;
const OPERATOR_INDEX_EQUAL_SIGN: u8 = 5;
const OPERATOR_INDEX_EQUALITY: u8 = 6;
const OPERATOR_INDEX_PLUS_THEN_WHITESPACE: u8 = 7;
const OPERATOR_INDEX_MINUS_THEN_WHITESPACE: u8 = 8;
const OPERATOR_INDEX_BANG: u8 = 9;
const OPERATOR_INDEX_THROWS: u8 = 10;
const OPERATOR_INDEX_RETHROWS: u8 = 11;
const OPERATOR_INDEX_DEFAULT: u8 = 12;
const OPERATOR_INDEX_WHERE: u8 = 13;
const OPERATOR_INDEX_ELSE: u8 = 14;
const OPERATOR_INDEX_CATCH: u8 = 15;
const OPERATOR_INDEX_AS: u8 = 16;
const OPERATOR_INDEX_AS_QUESTION: u8 = 17;
const OPERATOR_INDEX_AS_BANG: u8 = 18;
const OPERATOR_INDEX_ASYNC: u8 = 19;

const OPERATORS: [&[u8]; OPERATOR_COUNT] = [
    b"->",
    b".",
    b"&&",
    b"||",
    b"??",
    b"=",
    b"==",
    b"+",
    b"-",
    b"!",
    b"throws",
    b"rethrows",
    b"default",
    b"where",
    b"else",
    b"catch",
    b"as",
    b"as?",
    b"as!",
    b"async",
];

// enum IllegalTerminatorGroup
#[derive(Clone, Copy, PartialEq, Eq)]
enum IllegalTerminatorGroup {
    Alphanumeric,
    OperatorSymbols,
    OperatorOrDot,
    NonWhitespace,
}

use IllegalTerminatorGroup::{Alphanumeric, NonWhitespace, OperatorOrDot, OperatorSymbols};

const OP_ILLEGAL_TERMINATORS: [IllegalTerminatorGroup; OPERATOR_COUNT] = [
    OperatorSymbols, // ->
    OperatorOrDot,   // .
    OperatorSymbols, // &&
    OperatorSymbols, // ||
    OperatorSymbols, // ??
    OperatorSymbols, // =
    OperatorSymbols, // ==
    NonWhitespace,   // +
    NonWhitespace,   // -
    OperatorSymbols, // !
    Alphanumeric,    // throws
    Alphanumeric,    // rethrows
    Alphanumeric,    // default
    Alphanumeric,    // where
    Alphanumeric,    // else
    Alphanumeric,    // catch
    Alphanumeric,    // as
    OperatorSymbols, // as?
    OperatorSymbols, // as!
    Alphanumeric,    // async
];

const OP_SYMBOLS: [u16; OPERATOR_COUNT] = [
    tok::ARROW_OPERATOR,
    tok::DOT_OPERATOR,
    tok::CONJUNCTION_OPERATOR,
    tok::DISJUNCTION_OPERATOR,
    tok::NIL_COALESCING_OPERATOR,
    tok::EQUAL_SIGN,
    tok::EQ_EQ,
    tok::PLUS_THEN_WS,
    tok::MINUS_THEN_WS,
    tok::BANG,
    tok::THROWS_KEYWORD,
    tok::RETHROWS_KEYWORD,
    tok::DEFAULT_KEYWORD,
    tok::WHERE_KEYWORD,
    tok::ELSE_KEYWORD,
    tok::CATCH_KEYWORD,
    tok::AS_KEYWORD,
    tok::AS_QUEST,
    tok::AS_BANG,
    tok::ASYNC_KEYWORD,
];

const OP_SYMBOL_SUPPRESSOR: [u64; OPERATOR_COUNT] = [
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    1u64 << tok::FAKE_TRY_BANG, // BANG
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
];

const RESERVED_OP_COUNT: usize = 31;

const RESERVED_OPS: [&[u8]; RESERVED_OP_COUNT] = [
    b"/", b"=", b"-", b"+", b"!", b"*", b"%", b"<", b">", b"&", b"|", b"^", b"?", b"~", b".",
    b"..", b"->", b"/*", b"*/", b"+=", b"-=", b"*=", b"/=", b"%=", b">>", b"<<", b"++", b"--",
    b"===", b"...", b"..<",
];

fn is_cross_semi_token(op: u16) -> bool {
    matches!(
        op,
        tok::ARROW_OPERATOR
            | tok::DOT_OPERATOR
            | tok::EQUAL_SIGN
            | tok::EQ_EQ
            | tok::PLUS_THEN_WS
            | tok::MINUS_THEN_WS
            | tok::THROWS_KEYWORD
            | tok::RETHROWS_KEYWORD
            | tok::DEFAULT_KEYWORD
            | tok::WHERE_KEYWORD
            | tok::ELSE_KEYWORD
            | tok::CATCH_KEYWORD
            | tok::AS_KEYWORD
            | tok::AS_QUEST
            | tok::AS_BANG
            | tok::ASYNC_KEYWORD
            | tok::CUSTOM_OPERATOR
    )
}

const NON_CONSUMING_CROSS_SEMI_CHARS: [i32; 8] = [
    '?' as i32, ':' as i32, '{' as i32, '&' as i32, '|' as i32, '^' as i32, '<' as i32, '>' as i32,
];

// enum ParseDirective
#[derive(Clone, Copy, PartialEq, Eq)]
enum ParseDirective {
    ContinueParsingNothingFound,
    ContinueParsingTokenFound,
    ContinueParsingSlashConsumed,
    StopParsingNothingFound,
    StopParsingTokenFound,
    StopParsingEndOfFile,
}

use ParseDirective::{
    ContinueParsingNothingFound, ContinueParsingSlashConsumed, ContinueParsingTokenFound,
    StopParsingEndOfFile, StopParsingNothingFound, StopParsingTokenFound,
};

/// `struct ScannerState`; `calloc` leaves it zero.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Scanner {
    ongoing_raw_str_hash_count: u32,
    /// The inside of a block comment without an end.
    comment: Walk,
    /// A run of `#`.
    hashes: Walk,
    raw_str: RawStr,
}

/// A search for the end of a raw string, or an interpolation in it, that found none, and what
/// one with another hash count finds in the same source: error recovery searches again from every
/// `#` of `###"`, each time with one less.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct RawStr {
    walk: Walk,
    /// The longest run of `#` after a `"`: it ends a string with as many or less.
    quoted: u32,
    /// The runs of `#` in a `\#(`: it is an interpolation in a string with as many.
    escaped: BTreeSet<u32>,
}

impl RawStr {
    /// Goes to the end if a search with `hash_count` from here finds nothing.
    fn jump(&self, hash_count: u32, lexer: &mut arborist::Lexer<'_>) -> bool {
        hash_count > self.quoted && !self.escaped.contains(&hash_count) && self.walk.jump(lexer)
    }
}

/// `s[i]` of a C string: the terminator reads as 0.
fn cat(s: &[u8], i: usize) -> u8 {
    s.get(i).copied().unwrap_or(0)
}

impl Scanner {}

fn advance(lexer: &mut arborist::Lexer<'_>) {
    lexer.advance(false);
}

fn should_treat_as_wspace(character: i32) -> bool {
    iswspace(character) || ';' as i32 == character
}

fn any_reserved_ops(encountered_reserved_ops: &[u8; RESERVED_OP_COUNT]) -> bool {
    encountered_reserved_ops.contains(&2)
}

fn is_legal_custom_operator(char_idx: i32, first_char: i32, cur_char: i32) -> bool {
    let is_first_char = char_idx == 0;
    let c = cur_char;
    match u8::try_from(c) {
        Ok(b'=' | b'-' | b'+' | b'!' | b'%' | b'<' | b'>' | b'&' | b'|' | b'^' | b'?' | b'~') => {
            true
        }
        // Grammar allows `.` for any operator that starts with `.`
        Ok(b'.') => is_first_char || first_char == '.' as i32,
        // Not listed in the grammar, but `/*` and `//` can't be the start of an operator since
        // they start comments
        Ok(b'*' | b'/') => char_idx != 1 || first_char != '/' as i32,
        _ => {
            if (0x00A1..=0x00A7).contains(&c)
                || c == 0x00A9
                || c == 0x00AB
                || c == 0x00AC
                || c == 0x00AE
                || (0x00B0..=0x00B1).contains(&c)
                || c == 0x00B6
                || c == 0x00BB
                || c == 0x00BF
                || c == 0x00D7
                || c == 0x00F7
                || (0x2016..=0x2017).contains(&c)
                || (0x2020..=0x2027).contains(&c)
                || (0x2030..=0x203E).contains(&c)
                || (0x2041..=0x2053).contains(&c)
                || (0x2055..=0x205E).contains(&c)
                || (0x2190..=0x23FF).contains(&c)
                || (0x2500..=0x2775).contains(&c)
                || (0x2794..=0x2BFF).contains(&c)
                || (0x2E00..=0x2E7F).contains(&c)
                || (0x3001..=0x3003).contains(&c)
                || (0x3008..=0x3020).contains(&c)
                || c == 0x3030
            {
                true
            } else if (0x0300..=0x036f).contains(&c)
                || (0x1DC0..=0x1DFF).contains(&c)
                || (0x20D0..=0x20FF).contains(&c)
                || (0xFE00..=0xFE0F).contains(&c)
                || (0xFE20..=0xFE2F).contains(&c)
                || (0xE0100..=0xE01EF).contains(&c)
            {
                !is_first_char
            } else {
                false
            }
        }
    }
}

/// Collects valid fixed operators that can begin with the character.
fn collect_fixed_operator_candidates(
    character: i32,
    valid_symbols: &[bool],
    candidates: &mut [u8; 4],
) -> usize {
    let v = |t: u16| valid_symbols[t as usize];
    let mut count = 0;
    let mut push = |i: u8| {
        candidates[count] = i;
        count += 1;
    };
    match u8::try_from(character) {
        Ok(b'-') => {
            if v(tok::ARROW_OPERATOR) {
                push(OPERATOR_INDEX_ARROW);
            }
            if v(tok::MINUS_THEN_WS) {
                push(OPERATOR_INDEX_MINUS_THEN_WHITESPACE);
            }
        }
        Ok(b'.') => {
            if v(tok::DOT_OPERATOR) {
                push(OPERATOR_INDEX_DOT);
            }
        }
        Ok(b'&') => {
            if v(tok::CONJUNCTION_OPERATOR) {
                push(OPERATOR_INDEX_CONJUNCTION);
            }
        }
        Ok(b'|') => {
            if v(tok::DISJUNCTION_OPERATOR) {
                push(OPERATOR_INDEX_DISJUNCTION);
            }
        }
        Ok(b'?') => {
            if v(tok::NIL_COALESCING_OPERATOR) || v(tok::DOUBLE_OPTIONAL) {
                push(OPERATOR_INDEX_NIL_COALESCING);
            }
        }
        Ok(b'=') => {
            if v(tok::EQUAL_SIGN) {
                push(OPERATOR_INDEX_EQUAL_SIGN);
            }
            if v(tok::EQ_EQ) {
                push(OPERATOR_INDEX_EQUALITY);
            }
        }
        Ok(b'+') => {
            if v(tok::PLUS_THEN_WS) {
                push(OPERATOR_INDEX_PLUS_THEN_WHITESPACE);
            }
        }
        Ok(b'!') => {
            if v(tok::BANG) {
                push(OPERATOR_INDEX_BANG);
            }
        }
        Ok(b't') => {
            if v(tok::THROWS_KEYWORD) {
                push(OPERATOR_INDEX_THROWS);
            }
        }
        Ok(b'r') => {
            if v(tok::RETHROWS_KEYWORD) {
                push(OPERATOR_INDEX_RETHROWS);
            }
        }
        Ok(b'd') => {
            if v(tok::DEFAULT_KEYWORD) {
                push(OPERATOR_INDEX_DEFAULT);
            }
        }
        Ok(b'w') => {
            if v(tok::WHERE_KEYWORD) {
                push(OPERATOR_INDEX_WHERE);
            }
        }
        Ok(b'e') => {
            if v(tok::ELSE_KEYWORD) {
                push(OPERATOR_INDEX_ELSE);
            }
        }
        Ok(b'c') => {
            if v(tok::CATCH_KEYWORD) {
                push(OPERATOR_INDEX_CATCH);
            }
        }
        Ok(b'a') => {
            if v(tok::AS_KEYWORD) {
                push(OPERATOR_INDEX_AS);
            }
            if v(tok::AS_QUEST) {
                push(OPERATOR_INDEX_AS_QUESTION);
            }
            if v(tok::AS_BANG) {
                push(OPERATOR_INDEX_AS_BANG);
            }
            if v(tok::ASYNC_KEYWORD) {
                push(OPERATOR_INDEX_ASYNC);
            }
        }
        _ => {}
    }
    count
}

/// `eat_operators`: `Some(symbol)` is C's `true` plus `*symbol_result`.
fn eat_operators(
    lexer: &mut arborist::Lexer<'_>,
    valid_symbols: &[bool],
    mark_end: bool,
    token_is_immediate: bool,
    prior_char: i32,
) -> Option<u16> {
    let first_char = if prior_char != 0 {
        prior_char
    } else {
        lexer.lookahead
    };
    let mut possible_custom_operator = valid_symbols[tok::CUSTOM_OPERATOR as usize]
        && is_legal_custom_operator(0, first_char, first_char);
    let mut possible_operators = [0u8; 4];
    let mut possible_operator_count =
        collect_fixed_operator_candidates(first_char, valid_symbols, &mut possible_operators);
    if possible_operator_count == 0 && !possible_custom_operator {
        return None;
    }

    // Only read while `possible_custom_operator` is still true, which implies it was set here.
    let mut reserved_operators = [0u8; RESERVED_OP_COUNT];
    if possible_custom_operator {
        for (op_idx, r) in reserved_operators.iter_mut().enumerate() {
            *r = (RESERVED_OPS[op_idx][0] as i32 == first_char) as u8;
        }
    }

    let mut last_examined_char = first_char;

    let mut str_idx: usize = if prior_char != 0 { 1 } else { 0 };
    let mut full_match: i32 = -1;
    loop {
        let mut candidate_idx = 0;
        while candidate_idx < possible_operator_count {
            let op_idx = possible_operators[candidate_idx] as usize;
            let expected = cat(OPERATORS[op_idx], str_idx);

            if expected == 0 {
                // Make sure that the operator is allowed to have the next character as its
                // lookahead.
                let illegal_terminators = OP_ILLEGAL_TERMINATORS[op_idx];
                let la = lexer.lookahead;
                // See "Operators":
                // https://docs.swift.org/swift-book/ReferenceManual/LexicalStructure.html#ID418
                let is_symbol = matches!(
                    u8::try_from(la),
                    Ok(b'/'
                        | b'='
                        | b'-'
                        | b'+'
                        | b'!'
                        | b'*'
                        | b'%'
                        | b'<'
                        | b'>'
                        | b'&'
                        | b'|'
                        | b'^'
                        | b'?'
                        | b'~')
                );
                let is_dot = la == '.' as i32;
                // The C switch falls through symbol -> dot -> default; `blocked` is its `break`.
                let blocked = (is_symbol && illegal_terminators == OperatorSymbols)
                    || ((is_symbol || is_dot) && illegal_terminators == OperatorOrDot)
                    || (iswalnum(la) && illegal_terminators == Alphanumeric)
                    || (!iswspace(la) && illegal_terminators == NonWhitespace);
                if !blocked {
                    full_match = op_idx as i32;
                    if mark_end {
                        lexer.mark_end();
                    }
                }

                possible_operator_count -= 1;
                possible_operators[candidate_idx] = possible_operators[possible_operator_count];
                continue;
            }

            if expected as i32 != lexer.lookahead {
                possible_operator_count -= 1;
                possible_operators[candidate_idx] = possible_operators[possible_operator_count];
                continue;
            }

            candidate_idx += 1;
        }

        if possible_custom_operator {
            for op_idx in 0..RESERVED_OP_COUNT {
                if reserved_operators[op_idx] == 0 {
                    continue;
                }

                if cat(RESERVED_OPS[op_idx], str_idx) == 0 {
                    reserved_operators[op_idx] = 0;
                    continue;
                }

                if cat(RESERVED_OPS[op_idx], str_idx) as i32 != lexer.lookahead {
                    reserved_operators[op_idx] = 0;
                    continue;
                }

                if cat(RESERVED_OPS[op_idx], str_idx + 1) == 0 {
                    reserved_operators[op_idx] = 2;
                    continue;
                }
            }
        }

        possible_custom_operator = possible_custom_operator
            && is_legal_custom_operator(str_idx as i32, first_char, lexer.lookahead);

        let encountered_ops = possible_operator_count;
        if encountered_ops == 0 {
            if !possible_custom_operator {
                break;
            } else if mark_end && full_match == -1 {
                lexer.mark_end();
            }
        }

        last_examined_char = lexer.lookahead;
        lexer.advance(false);
        str_idx += 1;

        if encountered_ops == 0
            && !is_legal_custom_operator(str_idx as i32, first_char, lexer.lookahead)
        {
            break;
        }
    }

    if full_match != -1 {
        // We have a match -- first see if that match has a symbol that suppresses it. For
        // example, in `try!`, we do not want to emit the `!` as a symbol in our scanner, because
        // we want the parser to have the chance to parse it as an immediate token.
        let suppressing_symbols = OP_SYMBOL_SUPPRESSOR[full_match as usize];
        if suppressing_symbols != 0 {
            for suppressor in 0..TOKEN_COUNT {
                if suppressing_symbols & (1u64 << suppressor) == 0 {
                    continue;
                }

                // The suppressing symbol is valid in this position, so skip it.
                if valid_symbols[suppressor as usize] {
                    return None;
                }
            }
        }
        let mut matched_symbol = OP_SYMBOLS[full_match as usize];
        if matched_symbol == tok::NIL_COALESCING_OPERATOR
            && valid_symbols[tok::DOUBLE_OPTIONAL as usize]
        {
            if !token_is_immediate && !valid_symbols[tok::NIL_COALESCING_OPERATOR as usize] {
                return None;
            }
            matched_symbol = if token_is_immediate {
                tok::DOUBLE_OPTIONAL
            } else {
                tok::NIL_COALESCING_OPERATOR
            };
        }
        return Some(matched_symbol);
    }

    if possible_custom_operator && !any_reserved_ops(&reserved_operators) {
        if (last_examined_char != '<' as i32 || iswspace(lexer.lookahead)) && mark_end {
            lexer.mark_end();
        }
        return Some(tok::CUSTOM_OPERATOR);
    }

    None
}

fn eat_comment(
    lexer: &mut arborist::Lexer<'_>,
    unclosed: &mut Walk,
    mark_end: bool,
    symbol_result: &mut u16,
) -> ParseDirective {
    if lexer.lookahead != '/' as i32 {
        return ContinueParsingNothingFound;
    }

    advance(lexer);

    if lexer.lookahead != '*' as i32 {
        return ContinueParsingSlashConsumed;
    }

    advance(lexer);

    if unclosed.jump(lexer) {
        return StopParsingEndOfFile;
    }
    let mut walk = Walk::start(lexer);
    // Where the nested comments that are open begin.
    let mut open = Vec::new();
    let mut after_star = false;
    let mut nesting_depth: u32 = 1;
    loop {
        match lexer.lookahead {
            0 => {
                walk.reach(lexer);
                *unclosed = walk;
                return StopParsingEndOfFile;
            }
            42 => {
                // '*'
                advance(lexer);
                after_star = true;
            }
            47 => {
                // '/'
                let at = lexer.position().byte();
                if after_star {
                    advance(lexer);
                    after_star = false;
                    nesting_depth = nesting_depth.wrapping_sub(1);
                    if nesting_depth == 0 {
                        if mark_end {
                            lexer.mark_end();
                        }
                        *symbol_result = tok::BLOCK_COMMENT;
                        return StopParsingTokenFound;
                    }
                    // From the inside of the comment that ends here, this ends the walk.
                    if let Some(start) = open.pop() {
                        walk.except(start + 1, at);
                    }
                } else {
                    advance(lexer);
                    after_star = false;
                    if lexer.lookahead == '*' as i32 {
                        open.push(at);
                        nesting_depth = nesting_depth.wrapping_add(1);
                        advance(lexer);
                    }
                }
            }
            _ => {
                advance(lexer);
                after_star = false;
            }
        }
    }
}

fn eat_whitespace(
    lexer: &mut arborist::Lexer<'_>,
    unclosed: &mut Walk,
    valid_symbols: &[bool],
    symbol_result: &mut u16,
) -> ParseDirective {
    let mut ws_directive = ContinueParsingNothingFound;
    let semi_is_valid =
        valid_symbols[tok::IMPLICIT_SEMI as usize] && valid_symbols[tok::EXPLICIT_SEMI as usize];
    let mut lookahead;
    loop {
        lookahead = lexer.lookahead;
        if !should_treat_as_wspace(lookahead) {
            break;
        }
        if lookahead == ';' as i32 {
            if semi_is_valid {
                ws_directive = StopParsingTokenFound;
                lexer.advance(false);
            }

            break;
        }

        lexer.advance(true);

        lexer.mark_end();

        if ws_directive == ContinueParsingNothingFound
            && (lookahead == '\n' as i32 || lookahead == '\r' as i32)
        {
            ws_directive = ContinueParsingTokenFound;
        }
    }

    if ws_directive == ContinueParsingTokenFound && lookahead == '/' as i32 {
        let mut has_seen_single_comment = false;
        while lexer.lookahead == '/' as i32 {
            // It's possible that this is a comment - start an exploratory mission to find out,
            // and if it is, look for what comes after it. We care about what comes after it for
            // the purpose of suppressing the newline.

            let mut multiline_comment_result = 0u16;
            let any_comment = eat_comment(lexer, unclosed, false, &mut multiline_comment_result);
            if any_comment == StopParsingTokenFound {
                // This is a multiline comment. This scanner should be parsing those, so we might
                // want to bail out and emit it instead. However, we only want to do that if we
                // haven't advanced through a _single_ line comment on the way - otherwise that
                // will get lumped into this.
                if !has_seen_single_comment {
                    lexer.mark_end();
                    *symbol_result = multiline_comment_result;
                    return StopParsingTokenFound;
                }
            } else if any_comment == StopParsingEndOfFile {
                return StopParsingEndOfFile;
            } else if any_comment == ContinueParsingSlashConsumed {
                // We accidentally ate a slash -- we should actually bail out, say we saw nothing,
                // and let the next pass take it from after the newline.
                return ContinueParsingSlashConsumed;
            } else if lexer.lookahead == '/' as i32 {
                // Single-line comment (the comment parser ate its `/` and bailed out).
                has_seen_single_comment = true;
                while lexer.lookahead != '\n' as i32 && lexer.lookahead != 0 {
                    lexer.advance(true);
                }
            } else if iswspace(lexer.lookahead) {
                // We didn't see any type of comment - in fact, we saw an operator that we don't
                // normally treat as an operator. Still, this is a reason to stop parsing.
                return StopParsingNothingFound;
            }

            // If we skipped through some comment, we're at whitespace now, so advance. (C also
            // resets its `any_comment` here; nothing reads it afterwards, so it is dropped.)
            while iswspace(lexer.lookahead) {
                lexer.advance(true);
            }
        }

        let saw_operator = eat_operators(lexer, valid_symbols, false, false, 0);
        if saw_operator.is_some() {
            // The operator we saw should suppress the newline, so bail out.
            return StopParsingNothingFound;
        } else {
            // Promote the implicit newline to an explicit one so we don't check for operators
            // again.
            *symbol_result = tok::IMPLICIT_SEMI;
            ws_directive = StopParsingTokenFound;
        }
    }

    // Let's consume operators that can live after a "semicolon" style newline. Before we do
    // that, though, we want to check for a set of characters that we do not consume, but that
    // still suppress the semi.
    if ws_directive == ContinueParsingTokenFound
        && NON_CONSUMING_CROSS_SEMI_CHARS.contains(&lookahead)
    {
        return ContinueParsingNothingFound;
    }

    if semi_is_valid && ws_directive != ContinueParsingNothingFound {
        // If the upcoming token is a compiler directive (`#if`/`#elseif`/`#else`/`#endif`) that
        // is valid in this parse state, prefer emitting the directive over an implicit
        // semicolon (see the C source for the full rationale).
        let directive_is_valid = valid_symbols[tok::DIRECTIVE_IF as usize]
            || valid_symbols[tok::DIRECTIVE_ELSEIF as usize]
            || valid_symbols[tok::DIRECTIVE_ELSE as usize]
            || valid_symbols[tok::DIRECTIVE_ENDIF as usize];
        if lookahead == '#' as i32 && directive_is_valid {
            return ContinueParsingNothingFound;
        }

        *symbol_result = if lookahead == ';' as i32 {
            tok::EXPLICIT_SEMI
        } else {
            tok::IMPLICIT_SEMI
        };
        return ws_directive;
    }

    ContinueParsingNothingFound
}

const DIRECTIVE_COUNT: usize = 4;
const DIRECTIVES: [&[u8]; DIRECTIVE_COUNT] = [b"if", b"elseif", b"else", b"endif"];
const DIRECTIVE_SYMBOLS: [u16; DIRECTIVE_COUNT] = [
    tok::DIRECTIVE_IF,
    tok::DIRECTIVE_ELSEIF,
    tok::DIRECTIVE_ELSE,
    tok::DIRECTIVE_ENDIF,
];

fn find_possible_compiler_directive(lexer: &mut arborist::Lexer<'_>) -> u16 {
    let mut possible_directives = [true; DIRECTIVE_COUNT];

    let mut str_idx: usize = 0;
    let mut full_match: i32 = -1;
    loop {
        for dir_idx in 0..DIRECTIVE_COUNT {
            if !possible_directives[dir_idx] {
                continue;
            }

            // C reads `DIRECTIVES[dir_idx][str_idx]`, which runs past the terminator only when
            // the lookahead is 0 (EOF) right after a full match (`#if` at end of input). It reads
            // the neighbouring string literal there, which can never equal 0; treat it as a
            // mismatch.
            if str_idx > DIRECTIVES[dir_idx].len() {
                possible_directives[dir_idx] = false;
                continue;
            }
            let expected_char = cat(DIRECTIVES[dir_idx], str_idx);
            if expected_char == 0 {
                full_match = dir_idx as i32;
                lexer.mark_end();
            }

            if expected_char as i32 != lexer.lookahead {
                possible_directives[dir_idx] = false;
                continue;
            }
        }

        let match_count = possible_directives.iter().filter(|&&p| p).count();

        if match_count == 0 {
            break;
        }

        lexer.advance(false);
        str_idx += 1;
    }

    if full_match == -1 {
        // No compiler directive found, so just match the starting symbol
        return tok::HASH_SYMBOL;
    }

    DIRECTIVE_SYMBOLS[full_match as usize]
}

fn eat_raw_str_part(
    state: &mut Scanner,
    lexer: &mut arborist::Lexer<'_>,
    valid_symbols: &[bool],
    symbol_result: &mut u16,
) -> bool {
    let mut hash_count = state.ongoing_raw_str_hash_count;
    if !valid_symbols[tok::RAW_STR_PART as usize] {
        return false;
    } else if hash_count == 0 {
        // If this is a raw_str_part, it's the first one - look for hashes
        if lexer.lookahead != '#' as i32 {
            return false;
        }
        let start = lexer.position().byte();
        if !state.hashes.jump(lexer) {
            state.hashes = Walk::start(lexer);
            while lexer.lookahead == '#' as i32 {
                advance(lexer);
            }
            state.hashes.reach(lexer);
        }
        hash_count = lexer.position().byte() - start;

        if lexer.lookahead == '"' as i32 {
            advance(lexer);
        } else if hash_count == 1 {
            lexer.mark_end();
            *symbol_result = find_possible_compiler_directive(lexer);
            return true;
        } else {
            return false;
        }
    } else if valid_symbols[tok::RAW_STR_CONTINUING_INDICATOR as usize] {
        // End of an interpolation: a synthetic marker, nothing to do but continue.
    } else {
        return false;
    }

    if state.raw_str.jump(hash_count, lexer) {
        return false;
    }
    let mut unclosed = RawStr {
        walk: Walk::start(lexer),
        ..RawStr::default()
    };

    // We're in a state where anything other than `hash_count` hash symbols in a row should be
    // eaten and is part of a string. The last character _before_ the hashes tells us what
    // happens next. We don't consume every character we visit; a `\#(` with the appropriate
    // number of hash symbols ends our parsing _before_ that sequence.
    while lexer.lookahead != 0 {
        let mut last_char: u8 = 0;
        lexer.mark_end(); // We always want to parse thru the start of the string so far
        // Advance through anything that isn't a hash symbol, because we want to count those.
        while lexer.lookahead != '#' as i32 && lexer.lookahead != 0 {
            // `uint8_t last_char = lexer->lookahead`: truncates to the low byte.
            last_char = lexer.lookahead as u8;
            advance(lexer);
            if last_char != b'\\' || lexer.lookahead == '\\' as i32 {
                // Mark a new end, but only if we didn't just advance past a `\` symbol, since we
                // don't want to consume that. Exception: a `\` right after another `\` is
                // consumed (a literal `\` followed by something escaped).
                lexer.mark_end();
            }
        }

        // We hit at least one hash - count them and see if they match.
        let mut current_hash_count: u32 = 0;
        while lexer.lookahead == '#' as i32 && current_hash_count < hash_count {
            current_hash_count += 1;
            advance(lexer);
        }

        // If we saw exactly the right number of hashes, we're interpolating, the string just
        // ended, or these were just hash characters doing nothing important.
        if current_hash_count == hash_count {
            if last_char == b'\\' && lexer.lookahead == '(' as i32 {
                // Interpolation case! Don't consume those chars; they get saved for grammar.js.
                *symbol_result = tok::RAW_STR_PART;
                state.ongoing_raw_str_hash_count = hash_count;
                return true;
            } else if last_char == b'"' {
                // The string is finished! Mark the end here, on the very last hash symbol.
                lexer.mark_end();
                *symbol_result = tok::RAW_STR_END_PART;
                state.ongoing_raw_str_hash_count = 0;
                return true;
            }
            // Nothing special happened - let the string continue.
        }

        // Take the rest of a longer run, which changes nothing, to know its length.
        while lexer.lookahead == '#' as i32 {
            current_hash_count += 1;
            advance(lexer);
        }
        if last_char == b'"' {
            unclosed.quoted = unclosed.quoted.max(current_hash_count);
        } else if last_char == b'\\' && lexer.lookahead == '(' as i32 {
            unclosed.escaped.insert(current_hash_count);
        }
    }

    unclosed.walk.reach(lexer);
    state.raw_str = unclosed;
    false
}

impl arborist::ExternalScanner for Scanner {
    /// `tree_sitter_swift_external_scanner_scan`
    fn scan(&mut self, lexer: &mut arborist::Lexer<'_>, valid_symbols: &[bool]) -> bool {
        // Consume any whitespace at the start.
        let token_is_immediate = !should_treat_as_wspace(lexer.lookahead);
        let mut ws_result = 0u16;
        let ws_directive = eat_whitespace(lexer, &mut self.comment, valid_symbols, &mut ws_result);
        if ws_directive == StopParsingTokenFound {
            lexer.result_symbol = ws_result;
            return true;
        }

        if ws_directive == StopParsingNothingFound || ws_directive == StopParsingEndOfFile {
            return false;
        }

        let has_ws_result = ws_directive == ContinueParsingTokenFound;

        // Now consume comments (before custom operators so that those aren't treated as
        // comments)
        let mut comment_result = 0u16;
        let comment = if ws_directive == ContinueParsingSlashConsumed {
            ws_directive
        } else {
            eat_comment(lexer, &mut self.comment, true, &mut comment_result)
        };
        if comment == StopParsingTokenFound {
            lexer.mark_end();
            lexer.result_symbol = comment_result;
            return true;
        }

        if comment == StopParsingEndOfFile {
            return false;
        }
        // Now consume any operators that might cause our whitespace to be suppressed.
        let saw_operator = eat_operators(
            lexer,
            valid_symbols,
            !has_ws_result,
            token_is_immediate,
            if comment == ContinueParsingSlashConsumed {
                '/' as i32
            } else {
                0
            },
        );

        if let Some(operator_result) = saw_operator
            && (!has_ws_result || is_cross_semi_token(operator_result))
        {
            lexer.result_symbol = operator_result;
            if has_ws_result {
                lexer.mark_end();
            }
            return true;
        }

        if has_ws_result {
            // Don't `mark_end`, since we may have advanced through some operators.
            lexer.result_symbol = ws_result;
            return true;
        }

        // NOTE: this will consume any `#` characters it sees, even if it does not find a result.
        // Keep it at the end so that it doesn't interfere with special literals or selectors!
        let mut raw_str_result = 0u16;
        if eat_raw_str_part(self, lexer, valid_symbols, &mut raw_str_result) {
            lexer.result_symbol = raw_str_result;
            return true;
        }

        false
    }

    /// `tree_sitter_swift_external_scanner_serialize`: the hash count, big-endian.
    fn serialize(&self, buf: &mut [u8; SERIALIZATION_BUFFER_SIZE]) -> usize {
        buf[..4].copy_from_slice(&self.ongoing_raw_str_hash_count.to_be_bytes());
        4
    }

    /// `tree_sitter_swift_external_scanner_deserialize`. Fewer than 4 bytes (including the
    /// empty reset call) leave the state untouched, exactly as in C.
    fn deserialize(&mut self, buf: &[u8]) {
        if buf.len() < 4 {
            return;
        }
        // C ORs `(uint32_t) buffer[i]` where `char` is signed on x86; the bytes come from
        // serialize and a hash count never reaches 2^31, so the sign never shows.
        self.ongoing_raw_str_hash_count = u32::from_be_bytes([buf[0], buf[1], buf[2], buf[3]]);
    }

    /// `tree_sitter_swift_external_scanner_reset` zeroes the state, which is what
    /// `create` (calloc) returns.
    fn reset(&mut self) -> bool {
        *self = Scanner::default();
        true
    }
}

pub(crate) fn new() -> Box<dyn arborist::ExternalScanner> {
    Box::new(Scanner::default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use arborist::ExternalScanner;

    fn serialize(s: &Scanner) -> Vec<u8> {
        let mut buf = [0u8; SERIALIZATION_BUFFER_SIZE];
        let n = s.serialize(&mut buf);
        buf[..n].to_vec()
    }

    #[test]
    fn serialize_roundtrip() {
        assert_eq!(serialize(&Scanner::default()), [0, 0, 0, 0]);

        let s = Scanner {
            ongoing_raw_str_hash_count: 0x0102_0304,
            ..Scanner::default()
        };
        let b = serialize(&s);
        // Big-endian, as the C shifts write it.
        assert_eq!(b, [1, 2, 3, 4]);

        // Dirty target: deserialize must replace the state.
        let mut got = Scanner {
            ongoing_raw_str_hash_count: 9,
            ..Scanner::default()
        };
        got.deserialize(&b);
        assert_eq!(got, s);
    }

    #[test]
    fn deserialize_short_is_noop() {
        // C returns early when length < 4, so even the empty reset call keeps the state.
        let mut s = Scanner {
            ongoing_raw_str_hash_count: 3,
            ..Scanner::default()
        };
        s.deserialize(&[]);
        assert_eq!(s.ongoing_raw_str_hash_count, 3);
        s.deserialize(&[0, 0, 1]);
        assert_eq!(s.ongoing_raw_str_hash_count, 3);
    }

    #[test]
    fn reset_zeroes() {
        let mut s = Scanner {
            ongoing_raw_str_hash_count: 3,
            ..Scanner::default()
        };
        assert!(s.reset());
        assert_eq!(s, Scanner::default());
    }

    #[test]
    fn token_order() {
        assert_eq!(tok::BLOCK_COMMENT, 0);
        assert_eq!(tok::FAKE_TRY_BANG as u64 + 1, TOKEN_COUNT);
        assert_eq!(
            OP_SYMBOLS[OPERATOR_INDEX_ASYNC as usize],
            tok::ASYNC_KEYWORD
        );
        assert_eq!(OP_SYMBOLS[OPERATOR_INDEX_BANG as usize], tok::BANG);
    }

    #[test]
    fn wctype_helpers() {
        for c in 0..300 {
            let want = c == 32 || (9..=13).contains(&c);
            assert_eq!(iswspace(c), want, "iswspace({c})");
        }
        assert!(iswalnum('a' as i32) && iswalnum('Z' as i32) && iswalnum('0' as i32));
        assert!(!iswalnum('_' as i32) && !iswalnum(0xE9) && !iswalnum(0x660));
        assert!(should_treat_as_wspace(';' as i32) && !should_treat_as_wspace('a' as i32));
    }

    #[test]
    fn custom_operator_chars() {
        assert!(is_legal_custom_operator(0, '+' as i32, '+' as i32));
        assert!(is_legal_custom_operator(1, '.' as i32, '.' as i32));
        assert!(!is_legal_custom_operator(1, '+' as i32, '.' as i32));
        // `//` can't start an operator.
        assert!(!is_legal_custom_operator(1, '/' as i32, '/' as i32));
        // Combining marks only continue an operator.
        assert!(!is_legal_custom_operator(0, 0x300, 0x300));
        assert!(is_legal_custom_operator(1, '+' as i32, 0x300));
    }
}
