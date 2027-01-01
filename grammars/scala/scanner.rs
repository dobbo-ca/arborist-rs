//! Port of tree-sitter-scala v0.26.15 `src/scanner.c`: state, serialize,
//! deserialize and scan.
//!
//! The C `token_name` table, the `LOG` calls and `debug_indents` only feed
//! debug logging and are dropped.
//!
//! Unlike C, the scanner keeps what some walks have seen of the source
//! (`Walk`), until the next parse. The results are those of C.

use crate::cctype::{iswalnum, iswalpha, iswspace};
use crate::lex::Walk;
use arborist::SERIALIZATION_BUFFER_SIZE;

// enum TokenType. The index is the external token index.
#[allow(dead_code)]
mod tok {
    pub const AUTOMATIC_SEMICOLON: u16 = 0;
    pub const INDENT: u16 = 1;
    pub const OUTDENT: u16 = 2;
    pub const COMMA_OUTDENT: u16 = 3;
    pub const SIMPLE_STRING_START: u16 = 4;
    pub const SIMPLE_STRING_MIDDLE: u16 = 5;
    pub const SIMPLE_MULTILINE_STRING_START: u16 = 6;
    pub const INTERPOLATED_STRING_MIDDLE: u16 = 7;
    pub const INTERPOLATED_MULTILINE_STRING_MIDDLE: u16 = 8;
    pub const RAW_STRING_START: u16 = 9;
    pub const RAW_STRING_MIDDLE: u16 = 10;
    pub const RAW_STRING_MULTILINE_MIDDLE: u16 = 11;
    pub const SINGLE_LINE_STRING_END: u16 = 12;
    pub const MULTILINE_STRING_END: u16 = 13;
    pub const ELSE: u16 = 14;
    pub const CATCH: u16 = 15;
    pub const FINALLY: u16 = 16;
    pub const EXTENDS: u16 = 17;
    pub const DERIVES: u16 = 18;
    pub const WITH: u16 = 19;
    pub const BLOCK_COMMENT: u16 = 20;
    pub const SUPPRESS_BLOCK_COMMENT: u16 = 21;
    pub const ERROR_SENTINEL: u16 = 22;
    pub const COLON_EOL: u16 = 23;
    pub const POSTFIX_OP: u16 = 24;
    pub const POSTFIX_STAR: u16 = 25;
    pub const FLOATING_POINT_WITH_SEPARATORS: u16 = 26;
    pub const END_KEYWORD: u16 = 27;
    pub const CONTROL_TAIL_GATE: u16 = 28;
    pub const XML_TAG_START: u16 = 29;
    pub const ERASED_MODIFIER: u16 = 30;
    pub const OPEN_MODIFIER: u16 = 31;
    pub const OPAQUE_MODIFIER: u16 = 32;
    pub const INFIX_MODIFIER: u16 = 33;
    pub const TRACKED_MODIFIER: u16 = 34;
    pub const TRANSPARENT_MODIFIER: u16 = 35;
    pub const INLINE_MODIFIER: u16 = 36;
    pub const INTO_MODIFIER: u16 = 37;
    pub const UPDATE_MODIFIER: u16 = 38;
    pub const CONSUME_MODIFIER: u16 = 39;
    pub const USES: u16 = 40;
    pub const OP_LEFT_OR: u16 = 41;
    pub const OP_LEFT_XOR: u16 = 42;
    pub const OP_LEFT_AND: u16 = 43;
    pub const OP_LEFT_EQ: u16 = 44;
    pub const OP_LEFT_REL: u16 = 45;
    pub const OP_LEFT_COLON: u16 = 46;
    pub const OP_LEFT_ADD: u16 = 47;
    pub const OP_LEFT_MUL: u16 = 48;
    pub const OP_LEFT_OTHER: u16 = 49;
    pub const OP_NAME: u16 = 50;
    pub const USING_DIRECTIVE_START: u16 = 51;
    pub const CASE_DEFINITION_KEYWORD: u16 = 52;
    pub const DEF_SEMICOLON: u16 = 53;
    pub const WILDCARD_BOUND_START: u16 = 54;
    pub const WORD_OPERATOR_EOL: u16 = 55;
    pub const NAME_GATE: u16 = 56;
    pub const CASE_BODY_INDENT: u16 = 57;
}

/// All seven scalars are `int16_t` in C and wrap the same way here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scanner {
    indents: Vec<i16>,
    last_indentation_size: i16,
    last_newline_count: i16,
    last_column: i16,
    last_char: i16,
    after_colon_eol: i16,
    statement_indent: i16,
    lambda_column: i16,
    /// The newlines between comments at the end of a case body.
    comment_lines: Walk,
    /// A search for the end of a simple string that got to the end of its line.
    unclosed: Walk,
}

impl Default for Scanner {
    fn default() -> Self {
        Self::new()
    }
}

/// A char as the `int32_t` the lexer's lookahead is compared with.
const fn ch(c: char) -> i32 {
    c as i32
}

fn is_word_start(c: i32) -> bool {
    iswalpha(c) || c == ch('_') || c == ch('$')
}

impl Scanner {
    /// `tree_sitter_scala_external_scanner_create`
    pub fn new() -> Self {
        Self {
            indents: Vec::new(),
            last_indentation_size: -1,
            last_newline_count: 0,
            last_column: -1,
            last_char: 0,
            after_colon_eol: 0,
            statement_indent: -1,
            lambda_column: -1,
            comment_lines: Walk::default(),
            unclosed: Walk::default(),
        }
    }
}

fn advance(lexer: &mut arborist::Lexer<'_>) {
    lexer.advance(false);
}

fn skip(lexer: &mut arborist::Lexer<'_>) {
    lexer.advance(true);
}

fn advance_past_blanks(lexer: &mut arborist::Lexer<'_>) -> bool {
    let mut found = false;
    while lexer.lookahead == ch(' ') || lexer.lookahead == ch('\t') {
        advance(lexer);
        found = true;
    }
    found
}

// Marks an indent region whose `case` clauses align with their `match`/`catch`.
const CASE_INDENT_FLAG: i16 = 0x4000;
// Marks the region of a `case` clause's body (CASE_BODY_INDENT).
const CASE_BODY_FLAG: i16 = 0x2000;
// Marks the region of a lambda body that starts on the line of its colon.
const LAMBDA_LINE_FLAG: i16 = 0x1000;
const AFTER_CONTROL_TAIL: i16 = -2;

fn indent_width(entry: i16) -> i16 {
    if entry == -1 { -1 } else { entry & 0x0FFF }
}

/// From anywhere on a line, the column of the next line that isn't blank, or
/// -1 at the end of the input.
fn next_line_column(lexer: &mut arborist::Lexer<'_>) -> i16 {
    while !lexer.eof() && lexer.lookahead != ch('\n') {
        advance(lexer);
    }
    while !lexer.eof() {
        advance(lexer); // the '\n'
        advance_past_blanks(lexer);
        if lexer.lookahead == ch('\r') {
            advance(lexer);
        }
        if lexer.lookahead != ch('\n') && !lexer.eof() {
            return lexer.get_column() as i16;
        }
    }
    -1
}

/// Does a line at `width` sit exactly at the width of a flagged same-width
/// case region `prev`?
fn at_case_region_width(prev: i16, width: i16) -> bool {
    prev != -1 && (prev & CASE_INDENT_FLAG) != 0 && width == indent_width(prev)
}

/// `is_op_char`: ASCII opchars, without `/`.
fn is_op_char(c: i32) -> bool {
    matches!(
        u8::try_from(c),
        Ok(b'!'
            | b'#'
            | b'%'
            | b'&'
            | b'*'
            | b'+'
            | b'-'
            | b'<'
            | b'='
            | b'>'
            | b'?'
            | b'@'
            | b'\\'
            | b'^'
            | b'|'
            | b'~'
            | b':')
    )
}

/// `op_left_class`
fn op_left_class(first: i32) -> u16 {
    match u8::try_from(first) {
        Ok(b'|') => tok::OP_LEFT_OR,
        Ok(b'^') => tok::OP_LEFT_XOR,
        Ok(b'&') => tok::OP_LEFT_AND,
        Ok(b'=' | b'!') => tok::OP_LEFT_EQ,
        Ok(b'<' | b'>') => tok::OP_LEFT_REL,
        Ok(b':') => tok::OP_LEFT_COLON,
        Ok(b'+' | b'-') => tok::OP_LEFT_ADD,
        Ok(b'*' | b'%') => tok::OP_LEFT_MUL,
        _ => tok::OP_LEFT_OTHER,
    }
}

fn is_xml_name_start(c: i32) -> bool {
    iswalpha(c) || c == ch('_') || c > 127
}

fn is_close_or_separator(c: i32) -> bool {
    c == ch(')') || c == ch(']') || c == ch('}') || c == ch(',') || c == ch(';')
}

// enum StringMode
const STRING_MODE_SIMPLE: u8 = 0;
const STRING_MODE_INTERPOLATED: u8 = 1;
const STRING_MODE_RAW: u8 = 2;

/// `scan_string_content`
fn scan_string_content(
    lexer: &mut arborist::Lexer<'_>,
    is_multiline: bool,
    string_mode: u8,
) -> bool {
    let mut closing_quote_count = 0u32;
    loop {
        if lexer.lookahead == ch('"') {
            advance(lexer);
            closing_quote_count = closing_quote_count.wrapping_add(1);
            if !is_multiline {
                lexer.result_symbol = tok::SINGLE_LINE_STRING_END;
                lexer.mark_end();
                return true;
            }
            if closing_quote_count >= 3 && lexer.lookahead != ch('"') {
                lexer.result_symbol = tok::MULTILINE_STRING_END;
                lexer.mark_end();
                return true;
            }
        } else if lexer.lookahead == ch('$') && string_mode != STRING_MODE_SIMPLE {
            match string_mode {
                STRING_MODE_INTERPOLATED => {
                    lexer.result_symbol = if is_multiline {
                        tok::INTERPOLATED_MULTILINE_STRING_MIDDLE
                    } else {
                        tok::INTERPOLATED_STRING_MIDDLE
                    };
                }
                STRING_MODE_RAW => {
                    lexer.result_symbol = if is_multiline {
                        tok::RAW_STRING_MULTILINE_MIDDLE
                    } else {
                        tok::RAW_STRING_MIDDLE
                    };
                }
                _ => {}
            }
            lexer.mark_end();
            return true;
        } else {
            closing_quote_count = 0;
            if lexer.lookahead == ch('\\') {
                // Multiline strings ignore escape sequences.
                if is_multiline || string_mode == STRING_MODE_RAW {
                    advance(lexer);
                    // In a single-line raw string \" does not close the
                    // string and \\ keeps the next quote able to.
                    if !is_multiline
                        && string_mode == STRING_MODE_RAW
                        && (lexer.lookahead == ch('"') || lexer.lookahead == ch('\\'))
                    {
                        advance(lexer);
                    }
                } else {
                    lexer.result_symbol = if string_mode == STRING_MODE_SIMPLE {
                        tok::SIMPLE_STRING_MIDDLE
                    } else {
                        tok::INTERPOLATED_STRING_MIDDLE
                    };
                    lexer.mark_end();
                    return true;
                }
                // With every symbol valid (error recovery) this runs outside
                // a string; a newline or the end of input stops it.
            } else if (lexer.lookahead == ch('\n') && !is_multiline) || lexer.eof() {
                return false;
            } else {
                advance(lexer);
            }
        }
    }
}

/// `consume_block_comment_body_ex`: nesting block comment body, the caller has
/// consumed the leading "/*". Returns whether it closed on the line it started on.
fn consume_block_comment_body_ex(lexer: &mut arborist::Lexer<'_>, stop_at_newline: bool) -> bool {
    let mut depth = 1u32;
    while depth > 0 {
        if lexer.eof() || (stop_at_newline && lexer.lookahead == ch('\n')) {
            return false;
        }
        if lexer.lookahead == ch('/') {
            advance(lexer);
            if lexer.lookahead == ch('*') {
                advance(lexer);
                depth = depth.wrapping_add(1);
            }
        } else if lexer.lookahead == ch('*') {
            advance(lexer);
            if lexer.lookahead == ch('/') {
                advance(lexer);
                depth = depth.wrapping_sub(1);
            }
        } else {
            advance(lexer);
        }
    }
    true
}

fn consume_block_comment_body(lexer: &mut arborist::Lexer<'_>) {
    consume_block_comment_body_ex(lexer, false);
}

fn consume_block_comment_body_on_line(lexer: &mut arborist::Lexer<'_>) -> bool {
    consume_block_comment_body_ex(lexer, true)
}

fn finish_block_comment(lexer: &mut arborist::Lexer<'_>) -> bool {
    lexer.mark_end();
    lexer.result_symbol = tok::BLOCK_COMMENT;
    true
}

/// The caller has consumed the leading "/*".
fn lex_block_comment(lexer: &mut arborist::Lexer<'_>) -> bool {
    consume_block_comment_body(lexer);
    finish_block_comment(lexer)
}

/// `scan_word`
fn scan_word(lexer: &mut arborist::Lexer<'_>, word: &str) -> bool {
    for &b in word.as_bytes() {
        if lexer.lookahead != b as i32 {
            return false;
        }
        advance(lexer);
    }
    // `match_` must not match the keyword `match`.
    !(iswalnum(lexer.lookahead) || lexer.lookahead == ch('_') || lexer.lookahead == ch('$'))
}

/// What `read_word` leaves in its `char buf[]`, plus its return value and the
/// `underscore_tail` out-parameter. The longest C buffer is `sizeof "transparent"`.
struct Word {
    buf: [u8; 12],
    len: usize,
    /// The C return value: -1 when the word cannot be an ASCII keyword.
    ret: i32,
    underscore_tail: bool,
}

impl Word {
    /// `strcmp(word, w) == 0`
    fn is(&self, w: &str) -> bool {
        &self.buf[..self.len] == w.as_bytes()
    }

    /// `word_in`
    fn is_in(&self, ws: &[&str]) -> bool {
        ws.iter().any(|w| self.is(w))
    }
}

/// `read_word`: `cap` is the C buffer size.
fn read_word(lexer: &mut arborist::Lexer<'_>, cap: usize) -> Word {
    let mut buf = [0u8; 12];
    let mut len = 0usize;
    let mut count = 0usize;
    let mut not_keyword = false;
    let mut last = 0i32;
    while iswalnum(lexer.lookahead) || lexer.lookahead == ch('_') || lexer.lookahead == ch('$') {
        if lexer.lookahead > 127 || len >= cap - 1 {
            not_keyword = true;
        } else {
            buf[len] = lexer.lookahead as u8;
            len += 1;
        }
        last = lexer.lookahead;
        count += 1;
        advance(lexer);
    }
    Word {
        buf,
        len,
        ret: if not_keyword { -1 } else { len as i32 },
        underscore_tail: count > 1 && last == ch('_'),
    }
}

fn skip_blanks_and_block_comments(lexer: &mut arborist::Lexer<'_>) {
    loop {
        advance_past_blanks(lexer);
        if lexer.lookahead != ch('/') {
            return;
        }
        advance(lexer);
        if lexer.lookahead != ch('*') {
            return;
        }
        advance(lexer);
        consume_block_comment_body(lexer);
    }
}

fn name_follows_word(lexer: &mut arborist::Lexer<'_>) -> bool {
    skip_blanks_and_block_comments(lexer);
    iswalpha(lexer.lookahead)
        || lexer.lookahead == ch('_')
        || lexer.lookahead == ch('$')
        || lexer.lookahead == ch('`')
        || lexer.lookahead > 127
}

fn word_is_expression_tail(lexer: &mut arborist::Lexer<'_>) -> bool {
    const EXPRESSION_TAILS: [&str; 10] = [
        "match", "catch", "finally", "else", "then", "do", "yield", "while", "with", "extends",
    ];
    let w = read_word(lexer, 8); // sizeof "finally"
    w.ret > 0 && w.is_in(&EXPRESSION_TAILS)
}

fn modifier_word_allowed(lexer: &mut arborist::Lexer<'_>) -> bool {
    !word_is_expression_tail(lexer)
}

fn operand_word_allowed(lexer: &mut arborist::Lexer<'_>) -> bool {
    !word_is_expression_tail(lexer)
}

fn modifier_name_follows(lexer: &mut arborist::Lexer<'_>) -> bool {
    name_follows_word(lexer) && modifier_word_allowed(lexer)
}

fn definition_follows_modifier(lexer: &mut arborist::Lexer<'_>) -> bool {
    const FOLLOWERS: [&str; 19] = [
        "def",
        "val",
        "var",
        "type",
        "given",
        "class",
        "object",
        "trait",
        "enum",
        "case",
        "abstract",
        "final",
        "sealed",
        "implicit",
        "lazy",
        "override",
        "private",
        "protected",
        "inline",
    ];
    const SOFT_WORDS: [&str; 9] = [
        "erased",
        "open",
        "opaque",
        "infix",
        "tracked",
        "transparent",
        "into",
        "update",
        "consume",
    ];
    loop {
        if !name_follows_word(lexer) {
            return false;
        }
        let w = read_word(lexer, 12); // sizeof "transparent"
        if w.ret <= 0 {
            return false;
        }
        if w.is_in(&FOLLOWERS) {
            return true;
        }
        if !w.is_in(&SOFT_WORDS) {
            return false;
        }
    }
}

fn inline_modifier_follows(lexer: &mut arborist::Lexer<'_>) -> bool {
    if name_follows_word(lexer) {
        return modifier_word_allowed(lexer);
    }
    let la = lexer.lookahead;
    if (ch('0')..=ch('9')).contains(&la)
        || la == ch('"')
        || la == ch('\'')
        || la == ch('(')
        || la == ch('{')
        || la == ch('-')
    {
        return true;
    }
    if lexer.lookahead != ch('\n') && lexer.lookahead != ch('\r') {
        return false;
    }
    while iswspace(lexer.lookahead) {
        advance(lexer);
    }
    const DEFINITION_STARTS: [&str; 17] = [
        "def",
        "val",
        "var",
        "type",
        "given",
        "class",
        "object",
        "trait",
        "enum",
        "final",
        "lazy",
        "override",
        "private",
        "protected",
        "sealed",
        "abstract",
        "implicit",
    ];
    let w = read_word(lexer, 12); // sizeof "transparent"
    w.ret > 0 && w.is_in(&DEFINITION_STARTS)
}

fn is_case_definition_word(lexer: &mut arborist::Lexer<'_>) -> bool {
    advance_past_blanks(lexer);
    let w = read_word(lexer, 7); // sizeof "object"
    w.ret > 0 && (w.is("class") || w.is("object"))
}

fn is_case_clause_intro(lexer: &mut arborist::Lexer<'_>) -> bool {
    scan_word(lexer, "case") && !is_case_definition_word(lexer)
}

/// `CommentAtLayout`
enum CommentAtLayout {
    /// Not a comment; the lexer may have advanced past a lone '/'.
    NoComment,
    /// A block comment was lexed as BLOCK_COMMENT: return true.
    Lexed,
    /// A comment starts here: give up on the layout token.
    Abort,
    /// Comments skipped, code follows on the same line.
    SameLineCode,
}

fn check_comment_at_layout(
    lexer: &mut arborist::Lexer<'_>,
    valid_symbols: &[bool],
) -> CommentAtLayout {
    if lexer.lookahead != ch('/') {
        return CommentAtLayout::NoComment;
    }
    advance(lexer);
    if lexer.lookahead == ch('*') && valid_symbols[tok::BLOCK_COMMENT as usize] {
        advance(lexer);
        loop {
            consume_block_comment_body(lexer);
            advance_past_blanks(lexer);
            if lexer.eof() || lexer.lookahead == ch('\n') || lexer.lookahead == ch('\r') {
                finish_block_comment(lexer);
                return CommentAtLayout::Lexed;
            }
            if lexer.lookahead == ch('/') {
                advance(lexer);
                if lexer.lookahead == ch('*') {
                    advance(lexer);
                    continue; // another block comment on the same line
                }
                if lexer.lookahead == ch('/') {
                    // The extent cannot be re-marked back, so consume the
                    // trailing line comment into the comment token.
                    while !lexer.eof() && lexer.lookahead != ch('\n') {
                        advance(lexer);
                    }
                    finish_block_comment(lexer);
                    return CommentAtLayout::Lexed;
                }
                // A lone '/' is code.
                return CommentAtLayout::SameLineCode;
            }
            return CommentAtLayout::SameLineCode;
        }
    }
    if lexer.lookahead == ch('/') || lexer.lookahead == ch('*') {
        return CommentAtLayout::Abort;
    }
    // A lone '/' is not a comment. The lexer stays advanced past it.
    CommentAtLayout::NoComment
}

/// With the lexer just past the `/` that opens a comment, skips that comment
/// and any after it. Returns the column of the code that follows, or -1 at the
/// end of the input. `lines`: the newlines between comments.
fn code_column_past_comments(lexer: &mut arborist::Lexer<'_>, lines: &mut Walk) -> i16 {
    let mut seen = false;
    loop {
        if lexer.lookahead == ch('*') {
            let start = lexer.position().byte();
            advance(lexer);
            consume_block_comment_body(lexer);
            if seen {
                lines.except(start, lexer.position().byte() - 1);
            }
        } else {
            while !lexer.eof() && lexer.lookahead != ch('\n') {
                advance(lexer);
            }
        }
        while !lexer.eof() && iswspace(lexer.lookahead) {
            if lexer.lookahead == ch('\n') {
                lines.pass(lexer, &mut seen);
            }
            advance(lexer);
        }
        if lexer.eof() {
            return -1;
        }
        let column = lexer.get_column() as i16;
        if lexer.lookahead != ch('/') {
            return column;
        }
        advance(lexer);
        if lexer.lookahead != ch('/') && lexer.lookahead != ch('*') {
            return column; // a lone '/' is code
        }
    }
}

/// Skips a delimited body whose opening delimiter the caller has consumed.
fn skip_delimited(lexer: &mut arborist::Lexer<'_>, close: i32, escapes: bool) {
    while !lexer.eof() && lexer.lookahead != close && lexer.lookahead != ch('\n') {
        if escapes && lexer.lookahead == ch('\\') {
            advance(lexer);
        }
        advance(lexer);
    }
    if lexer.lookahead == close {
        advance(lexer);
    }
}

/// After an opening `'`. A character literal returns 0; a quote returns its
/// first character.
fn skip_char_or_quote_tail(lexer: &mut arborist::Lexer<'_>) -> i32 {
    if lexer.lookahead == ch('\\') {
        advance(lexer);
        if !lexer.eof() && lexer.lookahead != ch('\n') {
            advance(lexer);
        }
        if lexer.lookahead == ch('\'') {
            advance(lexer);
        }
        return 0;
    }
    if lexer.eof() || lexer.lookahead == ch('\n') {
        return 0;
    }
    let quoted = lexer.lookahead;
    advance(lexer);
    if lexer.lookahead == ch('\'') {
        advance(lexer); // a character literal: `quoted` was not code
        return 0;
    }
    quoted
}

/// Whether the rest of the line holds only blanks and comments.
fn rest_of_line_is_blank_or_comments(lexer: &mut arborist::Lexer<'_>) -> bool {
    loop {
        advance_past_blanks(lexer);
        if lexer.eof() || lexer.lookahead == ch('\n') || lexer.lookahead == ch('\r') {
            return true;
        }
        if lexer.lookahead != ch('/') {
            return false;
        }
        advance(lexer);
        if lexer.lookahead == ch('/') {
            while !lexer.eof() && lexer.lookahead != ch('\n') {
                advance(lexer);
            }
            return true;
        }
        if lexer.lookahead != ch('*') {
            return false; // a lone '/' is code
        }
        advance(lexer);
        if !consume_block_comment_body_on_line(lexer) {
            return true; // the comment runs past the line end
        }
    }
}

/// scalac's followingIsLambdaAfterColon. When the body starts on this line,
/// `body_column` is set to its column.
fn colon_lambda_follows(
    lexer: &mut arborist::Lexer<'_>,
    region_width: i16,
    same_line: bool,
    body_column: &mut i16,
) -> bool {
    *body_column = -1;
    if lexer.lookahead == ch('c') {
        let column = lexer.get_column() as i16;
        let w = read_word(lexer, 5); // sizeof "case"
        if w.ret == 4 && w.is("case") {
            *body_column = column | CASE_INDENT_FLAG;
            return true;
        }
    } else if lexer.lookahead == ch('(') || lexer.lookahead == ch('[') {
        let open = lexer.lookahead;
        let close = if open == ch('(') { ch(')') } else { ch(']') };
        let mut depth = 0i32;
        loop {
            if lexer.lookahead == open {
                depth += 1;
            } else if lexer.lookahead == close {
                depth -= 1;
            }
            advance(lexer);
            if !(depth > 0 && !lexer.eof()) {
                break;
            }
        }
    } else if iswalpha(lexer.lookahead) || lexer.lookahead == ch('_') || lexer.lookahead == ch('$')
    {
        read_word(lexer, 2); // char word[2]
    } else {
        return false;
    }
    advance_past_blanks(lexer);
    if lexer.lookahead == ch('?') {
        advance(lexer);
    }
    if lexer.lookahead == 0x21D2 {
        advance(lexer);
    } else {
        if lexer.lookahead != ch('=') {
            return false;
        }
        advance(lexer);
        if lexer.lookahead != ch('>') {
            return false;
        }
        advance(lexer);
    }
    if is_op_char(lexer.lookahead) {
        return false;
    }
    if !rest_of_line_is_blank_or_comments(lexer) {
        if !same_line {
            return false;
        }
        *body_column = lexer.get_column() as i16;
        return true;
    }
    loop {
        if lexer.eof() {
            return true;
        }
        if lexer.lookahead == ch('\r') {
            advance(lexer);
        }
        if lexer.lookahead != ch('\n') {
            return false;
        }
        advance(lexer);
        let mut width = 0i16;
        while lexer.lookahead == ch(' ') || lexer.lookahead == ch('\t') {
            advance(lexer);
            width = width.wrapping_add(1);
        }
        if !lexer.eof() && lexer.lookahead != ch('\n') && lexer.lookahead != ch('\r') {
            return width > region_width;
        }
    }
}

/// Whether a real operand follows the operator.
fn has_operand(lexer: &mut arborist::Lexer<'_>) -> bool {
    loop {
        if lexer.eof() {
            return false;
        }
        if iswspace(lexer.lookahead) {
            advance(lexer);
            continue;
        }
        if lexer.lookahead != ch('/') {
            return !is_close_or_separator(lexer.lookahead);
        }
        advance(lexer);
        if lexer.lookahead == ch('/') {
            while !lexer.eof() && lexer.lookahead != ch('\n') {
                advance(lexer);
            }
            continue;
        }
        if lexer.lookahead != ch('*') {
            return true; // a lone '/' is code
        }
        advance(lexer);
        consume_block_comment_body(lexer);
    }
}

/// Reads the run of opchars into `op` (the first 3 only) and returns the full length.
fn read_op_chars(lexer: &mut arborist::Lexer<'_>, op: &mut [u8; 4]) -> usize {
    let mut len = 0usize;
    while is_op_char(lexer.lookahead) {
        if len < 3 {
            op[len] = lexer.lookahead as u8;
        }
        len += 1;
        advance(lexer);
    }
    op[len.min(3)] = 0;
    len
}

fn is_symbolic_keyword(op: &[u8; 4], len: usize) -> bool {
    match len {
        1 => op[0] == b'=' || op[0] == b':' || op[0] == b'#' || op[0] == b'@',
        2 => {
            (op[0] == b'=' && op[1] == b'>')
                || (op[0] == b'<' && (op[1] == b'-' || op[1] == b':' || op[1] == b'%'))
                || (op[0] == b'>' && op[1] == b':')
        }
        3 => {
            (op[0] == b'?' && op[1] == b'=' && op[2] == b'>')
                || (op[0] == b'=' && op[1] == b'>' && op[2] == b'>')
        }
        _ => false,
    }
}

fn is_unary_op(op: &[u8; 4], len: usize) -> bool {
    len == 1 && (op[0] == b'-' || op[0] == b'+' || op[0] == b'~' || op[0] == b'!')
}

/// `word_in(op, list)` for an operator read by `read_op_chars`; C guards it
/// with `op_len <= 3`.
fn op_in(op: &[u8; 4], op_len: usize, list: &[&str]) -> bool {
    op_len <= 3 && list.iter().any(|w| w.as_bytes() == &op[..op_len])
}

fn operand_follows(lexer: &mut arborist::Lexer<'_>) -> bool {
    if !advance_past_blanks(lexer) || !has_operand(lexer) {
        return false;
    }
    if is_op_char(lexer.lookahead) {
        let mut op = [0u8; 4];
        let len = read_op_chars(lexer, &mut op);
        return is_unary_op(&op, len);
    }
    operand_word_allowed(lexer)
}

fn operand_on_next_line(lexer: &mut arborist::Lexer<'_>, op_column: u32) -> bool {
    if lexer.lookahead == ch('\r') {
        advance(lexer);
    }
    if lexer.lookahead == ch('\n') {
        advance(lexer);
    }
    let mut width = 0u32;
    while lexer.lookahead == ch(' ') || lexer.lookahead == ch('\t') {
        advance(lexer);
        width = width.wrapping_add(1);
    }
    if lexer.eof()
        || lexer.lookahead == ch('\n')
        || lexer.lookahead == ch('\r')
        || width < op_column
        || !has_operand(lexer)
    {
        return false;
    }
    if is_op_char(lexer.lookahead) {
        let mut op = [0u8; 4];
        let len = read_op_chars(lexer, &mut op);
        return is_unary_op(&op, len);
    }
    operand_word_allowed(lexer)
}

/// True if the lookahead starts a leading infix operator. Advances the lexer.
/// `alone` reports an operator alone on its line.
fn is_leading_infix_continuation(lexer: &mut arborist::Lexer<'_>, alone: &mut bool) -> bool {
    *alone = false;
    if is_op_char(lexer.lookahead) {
        let column = lexer.get_column();
        let mut op = [0u8; 4];
        let len = read_op_chars(lexer, &mut op);
        if is_symbolic_keyword(&op, len) {
            return false;
        }
        // An operator alone on its line takes its operand from the next one.
        if lexer.lookahead == ch('\n') || lexer.lookahead == ch('\r') {
            *alone = true;
            return operand_on_next_line(lexer, column);
        }
        return operand_follows(lexer);
    }
    if lexer.lookahead == ch('`') {
        advance(lexer);
        while lexer.lookahead != ch('`') && !lexer.eof() {
            advance(lexer);
        }
        if lexer.lookahead != ch('`') {
            return false;
        }
        advance(lexer);
        return operand_follows(lexer);
    }
    false
}

/// The region test of scalac's isLeadingInfixOperator, for the region at `index`.
fn region_keeps_operator(indents: &[i16], index: usize, width: i16, alone: bool) -> bool {
    let entry = indents[index];
    let outer = if index >= 1 {
        indent_width(indents[index - 1])
    } else {
        -1
    };
    !(alone || (entry & (CASE_INDENT_FLAG | CASE_BODY_FLAG)) != 0) || width > outer
}

/// `LineScan`
struct LineScan {
    ends_conditional: bool,
    has_conditional_end: bool,
    has_case_arrow: bool,
    closes_bracket: bool,
    generator_first: bool,
}

fn scan_rest_of_line(lexer: &mut arborist::Lexer<'_>) -> LineScan {
    let mut depth = 0i32;
    let mut r = LineScan {
        ends_conditional: false,
        has_conditional_end: false,
        has_case_arrow: false,
        closes_bracket: false,
        generator_first: false,
    };
    while !lexer.eof() && lexer.lookahead != ch('\n') && lexer.lookahead != ch('\r') {
        let c = lexer.lookahead;
        if c == ch(' ') || c == ch('\t') {
            advance(lexer);
        } else if c == ch('(') || c == ch('[') || c == ch('{') {
            depth += 1;
            r.ends_conditional = false;
            advance(lexer);
        } else if c == ch(')') || c == ch(']') || c == ch('}') {
            depth -= 1;
            if depth < 0 {
                r.closes_bracket = true;
            }
            r.ends_conditional = false;
            advance(lexer);
        } else if c == ch('"') || c == ch('`') {
            // A string or a back-ticked identifier; only a string honours escapes.
            r.ends_conditional = false;
            advance(lexer);
            skip_delimited(lexer, c, c == ch('"'));
        } else if c == ch('\'') {
            r.ends_conditional = false;
            advance(lexer);
            let quoted = skip_char_or_quote_tail(lexer);
            if quoted == ch('(') || quoted == ch('[') || quoted == ch('{') {
                depth += 1;
            } else if quoted == ch(')') || quoted == ch(']') || quoted == ch('}') {
                depth -= 1;
            }
        } else if c == ch('/') {
            advance(lexer);
            if lexer.lookahead == ch('/') {
                break; // rest of the line is a comment
            }
            if lexer.lookahead == ch('*') {
                advance(lexer);
                if !consume_block_comment_body_on_line(lexer) {
                    break; // the comment runs past the line end
                }
            } else {
                r.ends_conditional = false; // a lone '/' is code
            }
        } else if c == 0x21D2 {
            // `⇒`, the Scala 2 spelling of `=>`
            if depth == 0 {
                r.has_case_arrow = true;
            }
            r.ends_conditional = false;
            advance(lexer);
        } else if is_op_char(c) {
            let starts_eq = c == ch('=');
            let starts_lt = c == ch('<');
            advance(lexer);
            let second_gt = lexer.lookahead == ch('>');
            let second_minus = lexer.lookahead == ch('-');
            let mut extra = 0i32;
            while is_op_char(lexer.lookahead) {
                advance(lexer);
                extra += 1;
            }
            // A plain `=>` at depth 0, not `==>` or `=>>`.
            if depth == 0 && starts_eq && second_gt && extra == 1 {
                r.has_case_arrow = true;
            }
            if depth == 0 && starts_lt && second_minus && extra == 1 && !r.has_case_arrow {
                r.generator_first = true;
            }
            r.ends_conditional = false;
        } else if is_word_start(c) {
            let w = read_word(lexer, 5); // sizeof "then"
            r.ends_conditional = depth == 0 && w.ret > 0 && (w.is("then") || w.is("do"));
            r.has_conditional_end |= r.ends_conditional;
        } else {
            r.ends_conditional = false;
            advance(lexer);
        }
    }
    r
}

/// Consumes `digit (digit | '_' digit)*`. Sets `saw_sep` if a separator appears.
fn consume_digit_group(lexer: &mut arborist::Lexer<'_>, saw_sep: &mut bool) -> bool {
    if lexer.lookahead < ch('0') || lexer.lookahead > ch('9') {
        return false;
    }
    advance(lexer);
    loop {
        if lexer.lookahead >= ch('0') && lexer.lookahead <= ch('9') {
            advance(lexer);
        } else if lexer.lookahead == ch('_') {
            advance(lexer);
            if lexer.lookahead < ch('0') || lexer.lookahead > ch('9') {
                return false;
            }
            *saw_sep = true;
            advance(lexer);
        } else {
            return true;
        }
    }
}

/// Lexes a floating point literal whose integer part uses digit separators.
fn scan_float_with_separator(lexer: &mut arborist::Lexer<'_>) -> bool {
    let mut int_sep = false;
    if !consume_digit_group(lexer, &mut int_sep) {
        return false;
    }
    if !int_sep {
        return false;
    }
    let mut is_float = false;
    if lexer.lookahead == ch('.') {
        advance(lexer);
        if !consume_digit_group(lexer, &mut false) {
            return false;
        }
        is_float = true;
    }
    if lexer.lookahead == ch('e') || lexer.lookahead == ch('E') {
        advance(lexer);
        if lexer.lookahead == ch('+') || lexer.lookahead == ch('-') {
            advance(lexer);
        }
        if !consume_digit_group(lexer, &mut false) {
            return false;
        }
        is_float = true;
    }
    if lexer.lookahead == ch('d')
        || lexer.lookahead == ch('D')
        || lexer.lookahead == ch('f')
        || lexer.lookahead == ch('F')
    {
        advance(lexer);
        is_float = true;
    }
    // A bare integer with separators (`1_000`) is the internal lexer's job.
    if !is_float {
        return false;
    }
    lexer.mark_end();
    lexer.result_symbol = tok::FLOATING_POINT_WITH_SEPARATORS;
    true
}

const SOFT_MODIFIERS: [(char, &str, u16); 10] = [
    ('e', "erased", tok::ERASED_MODIFIER),
    ('o', "open", tok::OPEN_MODIFIER),
    ('o', "opaque", tok::OPAQUE_MODIFIER),
    ('i', "infix", tok::INFIX_MODIFIER),
    ('t', "tracked", tok::TRACKED_MODIFIER),
    ('t', "transparent", tok::TRANSPARENT_MODIFIER),
    ('i', "inline", tok::INLINE_MODIFIER),
    ('i', "into", tok::INTO_MODIFIER),
    ('u', "update", tok::UPDATE_MODIFIER),
    ('c', "consume", tok::CONSUME_MODIFIER),
];

impl Scanner {
    /// `scan_impl`
    fn scan_impl(&mut self, lexer: &mut arborist::Lexer<'_>, valid_symbols: &[bool]) -> bool {
        let v = |t: u16| valid_symbols[t as usize];

        // The `>` of a using directive. It is immediate after the `//`, so
        // this runs before the blanks are skipped below.
        if v(tok::USING_DIRECTIVE_START) && !v(tok::ERROR_SENTINEL) && lexer.lookahead == ch('>') {
            advance(lexer);
            lexer.mark_end();
            advance_past_blanks(lexer);
            if !scan_word(lexer, "using") {
                return false;
            }
            lexer.result_symbol = tok::USING_DIRECTIVE_START;
            return true;
        }

        if v(tok::WILDCARD_BOUND_START) && !v(tok::ERROR_SENTINEL) {
            while lexer.lookahead == ch(' ') || lexer.lookahead == ch('\t') {
                skip(lexer);
            }
        }
        if v(tok::WILDCARD_BOUND_START) && !v(tok::ERROR_SENTINEL) && lexer.lookahead == ch('?') {
            advance(lexer);
            lexer.mark_end();
            advance_past_blanks(lexer);
            if lexer.lookahead != ch('<') && lexer.lookahead != ch('>') {
                return false;
            }
            advance(lexer);
            if lexer.lookahead != ch(':') {
                return false;
            }
            advance(lexer);
            advance_past_blanks(lexer);
            if lexer.lookahead != ch('[') {
                return false;
            }
            lexer.result_symbol = tok::WILDCARD_BOUND_START;
            return true;
        }

        let prev = self.indents.last().copied().unwrap_or(-1);
        let prev_width = indent_width(prev);
        let case_body_start = v(tok::CASE_BODY_INDENT)
            && !v(tok::ERROR_SENTINEL)
            && prev != -1
            && (prev & CASE_INDENT_FLAG) != 0;
        let indent_valid = v(tok::INDENT) || case_body_start;
        let mut newline_count = 0i16;
        let mut indentation_size = 0i16;

        while iswspace(lexer.lookahead) {
            if lexer.lookahead == ch('\n') {
                newline_count = newline_count.wrapping_add(1);
                indentation_size = 0;
            } else {
                indentation_size = indentation_size.wrapping_add(1);
            }
            skip(lexer);
        }

        // The body of a same-line colon lambda opens a region here.
        if self.lambda_column >= 0
            && v(tok::INDENT)
            && !v(tok::ERROR_SENTINEL)
            && newline_count == 0
            && lexer.get_column() == indent_width(self.lambda_column) as u32
        {
            let entry = (if prev_width < 0 { 0 } else { prev_width })
                | LAMBDA_LINE_FLAG
                | (self.lambda_column & CASE_INDENT_FLAG);
            self.indents.push(entry);
            lexer.result_symbol = tok::INDENT;
            return true;
        }

        if v(tok::COMMA_OUTDENT) && lexer.lookahead == ch(',') && prev != -1 {
            lexer.mark_end();
            // Error recovery makes every symbol valid, so keep the eager pop there.
            if !v(tok::ERROR_SENTINEL) {
                advance(lexer);
                let mut ends_line = false;
                loop {
                    advance_past_blanks(lexer);
                    if lexer.eof() || lexer.lookahead == ch('\n') || lexer.lookahead == ch('\r') {
                        ends_line = true;
                        break;
                    }
                    if lexer.lookahead != ch('/') {
                        break;
                    }
                    advance(lexer);
                    if lexer.lookahead == ch('/') {
                        ends_line = true; // line comment runs to the line end
                        break;
                    }
                    if lexer.lookahead != ch('*') {
                        break; // a lone '/' is code
                    }
                    advance(lexer);
                    consume_block_comment_body(lexer);
                }
                if !ends_line && !v(tok::POSTFIX_OP) && !scan_rest_of_line(lexer).closes_bracket {
                    return false;
                }
                if ends_line
                    && (v(tok::WITH) || v(tok::DERIVES))
                    && next_line_column(lexer) > prev_width
                {
                    return false;
                }
            }
            if !self.indents.is_empty() {
                self.indents.pop();
            }
            lexer.result_symbol = tok::COMMA_OUTDENT;
            return true;
        }

        // Closes a same-width case region mid-cascade.
        if v(tok::OUTDENT)
            && !v(tok::ERROR_SENTINEL)
            && newline_count == 0
            && self.last_indentation_size != -1
            && at_case_region_width(prev, self.last_indentation_size)
            && (if lexer.eof() {
                self.last_column == -1
            } else {
                lexer.get_column() as i16 == self.last_column
            })
        {
            lexer.mark_end();
            if is_case_clause_intro(lexer) {
                return false;
            }
            self.indents.pop();
            lexer.result_symbol = tok::OUTDENT;
            return true;
        }

        // Before advancing the lexer, check if we can double outdent
        if v(tok::OUTDENT)
            && (lexer.lookahead == 0
                || (prev != -1
                    && (lexer.lookahead == ch(')')
                        || lexer.lookahead == ch(']')
                        || lexer.lookahead == ch('}')))
                || (self.last_indentation_size != -1
                    && prev != -1
                    && self.last_indentation_size < prev_width)
                // A same-line lambda under the regions closed at this line end.
                || (self.last_indentation_size != -1
                    && prev != -1
                    && (prev & LAMBDA_LINE_FLAG) != 0
                    && newline_count == 0
                    && (if lexer.eof() {
                        self.last_column == -1
                    } else {
                        lexer.get_column() as i16 == self.last_column
                    })))
        {
            if !self.indents.is_empty() {
                self.indents.pop();
            }
            lexer.result_symbol = tok::OUTDENT;
            return true;
        }
        self.last_indentation_size = -1;

        // True when the line is deeper than the current region. A same-width
        // line right after a fewer-braces colon also opens a block.
        let indent_geometry = indentation_size > prev_width
            || (self.after_colon_eol != 0 && indentation_size == prev_width);
        if indent_valid
            && newline_count > 0
            && (!v(tok::NAME_GATE) || lexer.lookahead == ch('c'))
            && lexer.lookahead != ch('}')
            && lexer.lookahead != ch(')')
            && lexer.lookahead != ch(']')
            && (indent_geometry
                // A comment at exactly the region width can hide a deeper line
                // behind it. Probe it and let the code's column decide below.
                || (indentation_size == prev_width && lexer.lookahead == ch('/')))
        {
            lexer.mark_end();
            match check_comment_at_layout(lexer, valid_symbols) {
                CommentAtLayout::Lexed => return true,
                CommentAtLayout::Abort => return false,
                CommentAtLayout::SameLineCode => {
                    // The line's content starts after the comment; its column
                    // is the effective indentation.
                    let effective = lexer.get_column() as i16;
                    if effective > prev_width {
                        indentation_size = effective;
                    } else {
                        // The code does not open a block after all, so lex the comment.
                        return finish_block_comment(lexer);
                    }
                }
                CommentAtLayout::NoComment => {
                    if !indent_geometry {
                        return false; // entered only to probe a comment; this is code
                    }
                }
            }
            let mut entry = indentation_size;
            match char::from_u32(lexer.lookahead as u32) {
                Some('e' | 'c' | 'f' | 'y' | 'd') => {
                    let w = read_word(lexer, 8); // sizeof "finally"
                    if v(tok::NAME_GATE) && !(w.ret == 4 && w.is("case")) {
                        return false;
                    }
                    if w.ret > 0 && w.is_in(&["else", "catch", "finally", "yield", "do"]) {
                        // The keyword belongs to an enclosing construct. Where
                        // its gate is valid and the word is a gated one, emit
                        // it (zero width: mark_end ran above).
                        if v(tok::CONTROL_TAIL_GATE)
                            && w.is_in(&["else", "catch", "finally", "yield"])
                        {
                            lexer.result_symbol = tok::CONTROL_TAIL_GATE;
                            return true;
                        }
                        return false;
                    }
                    // scalac's trivial end.
                    if self.after_colon_eol != 0
                        && v(tok::AUTOMATIC_SEMICOLON)
                        && w.ret == 3
                        && w.is("end")
                        && name_follows_word(lexer)
                    {
                        self.statement_indent = indentation_size;
                        lexer.result_symbol = tok::AUTOMATIC_SEMICOLON;
                        return true;
                    }
                    if w.ret == 4 && w.is("case") && !is_case_definition_word(lexer) {
                        // A case body cannot start with a case clause.
                        if case_body_start {
                            return false;
                        }
                        if scan_rest_of_line(lexer).has_case_arrow {
                            entry |= CASE_INDENT_FLAG;
                        }
                    }
                }
                Some('(') => {
                    if v(tok::INFIX_MODIFIER) && !v(tok::SIMPLE_STRING_START) {
                        return false;
                    }
                }
                Some('|' | '&')
                    if self.after_colon_eol == 0
                        && is_leading_infix_continuation(lexer, &mut false) =>
                {
                    return false;
                }
                _ => {}
            }
            if case_body_start {
                entry |= CASE_BODY_FLAG;
            }
            self.indents.push(entry);
            self.statement_indent = indentation_size;
            lexer.result_symbol = if case_body_start {
                tok::CASE_BODY_INDENT
            } else {
                tok::INDENT
            };
            return true;
        }

        // This saves the indentation_size and newline_count so it can be used
        // in subsequent calls for multiple outdent or auto-semicolon.
        let case_region_close = newline_count > 0 && at_case_region_width(prev, indentation_size);
        let lambda_close = newline_count > 0 && prev != -1 && (prev & LAMBDA_LINE_FLAG) != 0;
        if v(tok::OUTDENT)
            && (lexer.lookahead == 0
                || (newline_count > 0 && prev != -1 && indentation_size < prev_width)
                || case_region_close
                || lambda_close)
        {
            lexer.mark_end();
            let mut past_comments = false;
            match check_comment_at_layout(lexer, valid_symbols) {
                CommentAtLayout::Lexed => return true,
                CommentAtLayout::Abort => {
                    // A comment is lexed before the region closes. For a case
                    // body, close the region before the comment when the code
                    // after it is outside the body too.
                    if prev == -1 || (prev & CASE_BODY_FLAG) == 0 {
                        return false;
                    }
                    let column = code_column_past_comments(lexer, &mut self.comment_lines);
                    if column != -1 && column >= prev_width {
                        return false;
                    }
                    past_comments = true;
                    if column != -1 {
                        indentation_size = column;
                    }
                }
                CommentAtLayout::SameLineCode => {
                    let effective = lexer.get_column() as i16;
                    if effective < prev_width {
                        indentation_size = effective;
                    } else {
                        // Not an outdent after all: lex the comment and let the
                        // next scan decide, carrying the newline through the
                        // recovery below.
                        self.last_newline_count = newline_count;
                        self.last_column = effective;
                        self.last_char = (lexer.lookahead & 0x7FFF) as i16;
                        return finish_block_comment(lexer);
                    }
                }
                CommentAtLayout::NoComment => {}
            }
            self.last_indentation_size = indentation_size;
            self.last_newline_count = newline_count;
            if lexer.eof() {
                self.last_column = -1;
                self.last_char = 0;
            } else {
                self.last_column = lexer.get_column() as i16;
                self.last_char = (lexer.lookahead & 0x7FFF) as i16;
            }
            // Keep the indented block open when the next line starts with a
            // leading infix operator. But a line ending in depth-0 `then`/`do`
            // closes the regions up to its conditional.
            let mut alone = false;
            let infix = lexer.lookahead != 0
                && is_leading_infix_continuation(lexer, &mut alone)
                && !scan_rest_of_line(lexer).ends_conditional;
            // C: `uint32_t top = size - 1`; only read when `infix`, which needs a region.
            let top = self.indents.len().wrapping_sub(1);
            if infix
                && !lambda_close
                && region_keeps_operator(&self.indents, top, indentation_size, alone)
            {
                return false;
            }
            if infix
                && (self.indents[top] & CASE_BODY_FLAG) != 0
                && top >= 1
                && region_keeps_operator(&self.indents, top - 1, indentation_size, alone)
            {
                return false;
            }
            // A same-width `case` line continues the case region instead.
            if case_region_close && !lambda_close && is_case_clause_intro(lexer) {
                return false;
            }
            // The cascade of outdents stops at the region that keeps the operator.
            if infix
                && top >= 1
                && indentation_size < indent_width(self.indents[top - 1])
                && region_keeps_operator(&self.indents, top - 1, indentation_size, alone)
            {
                self.last_indentation_size = -1;
            }
            if past_comments {
                self.last_indentation_size = -1;
            }
            if !self.indents.is_empty() {
                self.indents.pop();
            }
            lexer.result_symbol = tok::OUTDENT;
            return true;
        }

        // This scan did not measure the line's indentation when the count
        // below is recovered, so that case takes the saved column.
        let mut line_indent = indentation_size;

        // Recover newline_count from the outdent reset.
        if self.last_newline_count > 0 {
            let is_eof = lexer.eof();
            if (is_eof && self.last_column == -1)
                || (!is_eof
                    && newline_count == 0
                    && (lexer.lookahead & 0x7FFF) as i16 == self.last_char
                    && lexer.get_column() == self.last_column as u32)
            {
                newline_count = newline_count.wrapping_add(self.last_newline_count);
                if !is_eof {
                    line_indent = self.last_column;
                }
            }
        }
        self.last_newline_count = 0;

        // END_KEYWORD is only valid right after the semicolon the grammar puts
        // in front of a marker.
        if v(tok::END_KEYWORD)
            && !v(tok::ERROR_SENTINEL)
            && (lexer.lookahead == ch('e') || lexer.lookahead == ch(';'))
        {
            let mut line_start = true;
            while lexer.lookahead == ch(';') || iswspace(lexer.lookahead) {
                if lexer.lookahead == ch(';') {
                    line_start = false;
                } else if lexer.lookahead == ch('\n') {
                    line_start = true;
                }
                skip(lexer);
            }
            if line_start && scan_word(lexer, "end") && name_follows_word(lexer) {
                lexer.mark_end();
                lexer.result_symbol = tok::END_KEYWORD;
                return true;
            }
            return false;
        }

        // Runs before the plain semicolon below, so the header break wins.
        if v(tok::DEF_SEMICOLON)
            && !v(tok::ERROR_SENTINEL)
            && newline_count > 0
            && (lexer.lookahead == ch('(')
                || lexer.lookahead == ch('[')
                || lexer.lookahead == ch(':'))
        {
            lexer.mark_end();
            lexer.result_symbol = tok::DEF_SEMICOLON;
            return true;
        }

        if v(tok::AUTOMATIC_SEMICOLON) && newline_count > 0 {
            // AUTOMATIC_SEMICOLON should not be issued in the middle of
            // expressions. Thus, we exit this branch when encountering
            // comments, else/catch clauses, etc.

            lexer.mark_end();
            lexer.result_symbol = tok::AUTOMATIC_SEMICOLON;
            // The next statement starts on this line. Kept only if the
            // semicolon is: tree-sitter restores the state when the scan
            // returns false.
            let statement_indent = self.statement_indent;
            self.statement_indent = line_indent;

            // A `{` on the next line, deeper than the statement, continues it
            // as a block argument.
            let deeper_operand_line = newline_count == 1
                && line_indent > statement_indent
                && v(tok::POSTFIX_OP)
                && !v(tok::ERROR_SENTINEL);
            if lexer.lookahead == ch('{') && deeper_operand_line {
                return false;
            }

            // Scala 3 continues a `(` or `[` line the same way (isContinuing).
            if (lexer.lookahead == ch('(') || lexer.lookahead == ch('[')) && deeper_operand_line {
                if v(tok::OUTDENT) && statement_indent == prev_width {
                    return false;
                }
                if v(tok::CONTROL_TAIL_GATE) {
                    return !scan_rest_of_line(lexer).has_conditional_end;
                }
            }

            // Probably, a multi-line field expression, e.g.
            // a
            //  .b
            //  .c
            if lexer.lookahead == ch('.') {
                return false;
            }

            // A statement never ends right before a closing bracket.
            if lexer.lookahead == ch(')')
                || lexer.lookahead == ch(']')
                || lexer.lookahead == ch(',')
            {
                return false;
            }

            // Same, and a `}` line that continues with more code keeps the
            // semicolon. A trailing comment counts as the line end.
            if lexer.lookahead == ch('}') {
                advance(lexer);
                loop {
                    advance_past_blanks(lexer);
                    if lexer.lookahead == ch('}')
                        || lexer.lookahead == ch(')')
                        || lexer.lookahead == ch(']')
                    {
                        advance(lexer);
                        continue;
                    }
                    if lexer.lookahead == ch('/') {
                        advance(lexer);
                        if lexer.lookahead == ch('/') {
                            return false;
                        }
                        if lexer.lookahead == ch('*') {
                            advance(lexer);
                            consume_block_comment_body(lexer);
                            continue;
                        }
                    }
                    break;
                }
                if lexer.lookahead == ch('\n') || lexer.lookahead == ch('\r') || lexer.eof() {
                    return false;
                }
                return true;
            }

            // Single-line and multi-line comments
            if lexer.lookahead == ch('/') {
                advance(lexer);
                if lexer.lookahead == ch('/') {
                    return false;
                }
                if lexer.lookahead == ch('*') && v(tok::BLOCK_COMMENT) {
                    advance(lexer);
                    // The suppression rules must also see code after the
                    // comment. Lex the comment and carry the pending newline
                    // to the next scan through the recovery above.
                    consume_block_comment_body(lexer);
                    advance_past_blanks(lexer);
                    if !(lexer.lookahead == ch('\n') || lexer.lookahead == ch('\r') || lexer.eof())
                    {
                        self.last_newline_count = newline_count;
                        self.last_column = lexer.get_column() as i16;
                        self.last_char = (lexer.lookahead & 0x7FFF) as i16;
                    }
                    return finish_block_comment(lexer);
                }
                // A lone '/' falls through with the lexer advanced past it.
            }

            // A blank line still separates the statements, here and in the
            // word branch below.
            if is_op_char(lexer.lookahead) {
                let mut op = [0u8; 4];
                let len = read_op_chars(lexer, &mut op);
                // No statement break before a symbolic keyword, which cannot
                // start a statement. `@` is the one that can.
                if is_symbolic_keyword(&op, len) {
                    return len == 1 && op[0] == b'@';
                }
                if newline_count == 1
                    && (if lexer.lookahead == ch('\n') || lexer.lookahead == ch('\r') {
                        operand_on_next_line(lexer, indentation_size as u32)
                    } else {
                        operand_follows(lexer)
                    })
                {
                    return false;
                }
                return true;
            }
            if lexer.lookahead == ch('`') {
                if newline_count == 1 && is_leading_infix_continuation(lexer, &mut false) {
                    return false;
                }
                return true;
            }

            // A keyword that continues the enclosing expression suppresses the
            // semicolon, even when several are valid at once.
            if is_word_start(lexer.lookahead) {
                let w = read_word(lexer, 8); // sizeof "finally"
                // A name whose last characters are operator ones is an operator too.
                if w.underscore_tail && is_op_char(lexer.lookahead) {
                    while is_op_char(lexer.lookahead) {
                        advance(lexer);
                    }
                    if newline_count == 1 && operand_follows(lexer) {
                        return false;
                    }
                    return true;
                }
                if w.ret <= 0 {
                    return true;
                }
                // The first three also open a control tail, whose gate is zero
                // width since mark_end ran above.
                const CONTINUING_WORDS: [(&str, u16, bool); 7] = [
                    ("else", tok::ELSE, true),
                    ("catch", tok::CATCH, true),
                    ("finally", tok::FINALLY, true),
                    ("extends", tok::EXTENDS, false),
                    ("with", tok::WITH, false),
                    ("derives", tok::DERIVES, false),
                    ("uses", tok::USES, false),
                ];
                for &(word, symbol, gated) in &CONTINUING_WORDS {
                    let gate = gated && v(tok::CONTROL_TAIL_GATE);
                    if (!gate && !v(symbol)) || !w.is(word) {
                        continue;
                    }
                    if gate {
                        lexer.result_symbol = tok::CONTROL_TAIL_GATE;
                        return true;
                    }
                    return false;
                }
                // A case clause line needs no separator. A case definition
                // keeps its separator, and so does a clause line that closes
                // an enclosing bracket.
                if w.is("case") && !is_case_definition_word(lexer) {
                    let line = scan_rest_of_line(lexer);
                    if line.has_case_arrow && !line.closes_bracket {
                        return false;
                    }
                    return true;
                }
                // `match` never starts a statement.
                if w.is("match") {
                    return false;
                }
            }

            return true;
        }

        // An else/catch/finally that is not directly shiftable must first
        // close the open indented region, and `erased` is the modifier when a
        // name follows. Skipped during error recovery.
        let outdent_arm = v(tok::OUTDENT)
            && !v(tok::CONTROL_TAIL_GATE)
            && newline_count == 0
            && prev != -1
            && ((lexer.lookahead == ch('e') && !v(tok::ELSE))
                || (lexer.lookahead == ch('c') && !v(tok::CATCH))
                || (lexer.lookahead == ch('f') && !v(tok::FINALLY)));
        let modifier_arm = SOFT_MODIFIERS
            .iter()
            .any(|&(first, _, symbol)| lexer.lookahead == ch(first) && v(symbol));
        let case_definition_arm = v(tok::CASE_DEFINITION_KEYWORD) && lexer.lookahead == ch('c');
        if !v(tok::ERROR_SENTINEL) && (outdent_arm || modifier_arm || case_definition_arm) {
            if outdent_arm {
                // OUTDENT is zero-width at the word, and the lexer cannot
                // rewind once read_word has consumed it.
                lexer.mark_end();
            }
            let w = read_word(lexer, 12); // sizeof "transparent"
            if w.ret > 0 {
                if case_definition_arm && w.is("case") {
                    lexer.mark_end();
                    if is_case_definition_word(lexer) {
                        lexer.result_symbol = tok::CASE_DEFINITION_KEYWORD;
                        return true;
                    }
                    return false;
                }
                let mut modifier = 0u16;
                for &(_, word, symbol) in &SOFT_MODIFIERS {
                    if v(symbol) && w.is(word) {
                        modifier = symbol;
                        break;
                    }
                }
                if modifier != 0 {
                    // The modifier spans the word, unlike the zero-width OUTDENT.
                    lexer.mark_end();
                    let statement_start = v(tok::XML_TAG_START) && v(tok::OPEN_MODIFIER);
                    let follows = if modifier == tok::INLINE_MODIFIER {
                        inline_modifier_follows(lexer)
                    } else if statement_start {
                        definition_follows_modifier(lexer)
                    } else {
                        modifier_name_follows(lexer)
                    };
                    if follows {
                        lexer.result_symbol = modifier;
                        return true;
                    }
                    return false;
                }
                if outdent_arm && w.is_in(&["else", "catch", "finally"]) {
                    if !self.indents.is_empty() {
                        self.indents.pop();
                    }
                    lexer.result_symbol = tok::OUTDENT;
                    return true;
                }
            }
            // The lexer has advanced past the word; nothing else can match it.
            return false;
        }

        while iswspace(lexer.lookahead) {
            if lexer.lookahead == ch('\n') {
                newline_count = newline_count.wrapping_add(1);
            }
            skip(lexer);
        }

        // XML mode starts only where the grammar makes XML_TAG_START valid and
        // the `<` is immediately followed by a name-start character.
        if v(tok::XML_TAG_START) && !v(tok::ERROR_SENTINEL) && lexer.lookahead == ch('<') {
            advance(lexer);
            if is_xml_name_start(lexer.lookahead) {
                lexer.mark_end();
                lexer.result_symbol = tok::XML_TAG_START;
                return true;
            }
            return false;
        }

        // A floating point literal whose integer part uses digit separators.
        if v(tok::FLOATING_POINT_WITH_SEPARATORS)
            && !v(tok::ERROR_SENTINEL)
            && lexer.lookahead >= ch('0')
            && lexer.lookahead <= ch('9')
        {
            return scan_float_with_separator(lexer);
        }

        // Right after `enum`, a symbolic word may be the definition's name.
        if v(tok::NAME_GATE)
            && v(tok::OP_NAME)
            && !v(tok::INDENT)
            && !v(tok::ERROR_SENTINEL)
            && is_op_char(lexer.lookahead)
            && lexer.lookahead != ch('/')
        {
            let mut op = [0u8; 4];
            let mut op_len = 0usize;
            loop {
                if op_len < 3 {
                    op[op_len] = lexer.lookahead as u8;
                }
                op_len += 1;
                advance(lexer);
                if !(is_op_char(lexer.lookahead) && lexer.lookahead != ch('/')) {
                    break;
                }
            }
            if lexer.lookahead == ch('/') {
                return false;
            }
            lexer.mark_end();
            // Reserved sequences are never names (`enum = 2`, `{ enum => 1 }`).
            if op_in(
                &op,
                op_len,
                &[
                    "=", "#", "@", "=>", "<-", "<:", ">:", "<%", "?=>", "=>>", ":",
                ],
            ) {
                return false;
            }
            while lexer.lookahead == ch(' ') || lexer.lookahead == ch('\t') {
                advance(lexer);
            }
            let c = lexer.lookahead;
            let mut header = c == ch('[')
                || c == ch('{')
                || c == ch(':')
                || c == ch('(')
                || c == ch('\n')
                || c == ch('\r')
                || lexer.eof();
            if !header && c >= ch('a') && c <= ch('z') {
                let next = read_word(lexer, 8); // sizeof "extends"
                header = next.ret > 0 && next.is_in(&["extends", "derives"]);
            }
            if !header {
                return false;
            }
            lexer.result_symbol = tok::OP_NAME;
            return true;
        }

        // A symbolic operator in postfix position is lexed here, as is the
        // fewer-braces colon.
        if !v(tok::ERROR_SENTINEL)
            && is_op_char(lexer.lookahead)
            && ((v(tok::COLON_EOL) && lexer.lookahead == ch(':'))
                || v(tok::POSTFIX_OP)
                || v(tok::POSTFIX_STAR)
                || v(op_left_class(lexer.lookahead))
                || v(tok::OP_NAME))
        {
            // Collect the operator. Only the first 3 chars are kept.
            let mut op = [0u8; 4];
            let mut op_len = 0usize;
            loop {
                if op_len < 3 {
                    op[op_len] = lexer.lookahead as u8;
                }
                op_len += 1;
                advance(lexer);
                if !is_op_char(lexer.lookahead) {
                    break;
                }
            }
            lexer.mark_end();
            // A `/` next carries the operator on, so the colon is not a lone one.
            if op_len == 1 && op[0] == b':' && lexer.lookahead != ch('/') {
                // A lone `:` ending its line is the fewer-braces colon, as is
                // one before a lambda head that ends its line.
                let mut body_column = -1i16;
                if v(tok::COLON_EOL)
                    && (rest_of_line_is_blank_or_comments(lexer)
                        || colon_lambda_follows(
                            lexer,
                            prev_width,
                            v(tok::AUTOMATIC_SEMICOLON) && v(tok::POSTFIX_OP),
                            &mut body_column,
                        ))
                {
                    self.lambda_column = body_column;
                    lexer.result_symbol = tok::COLON_EOL;
                    return true;
                }
                return false;
            }
            // An operator may end in `/` when that `/` does not open a
            // comment. `#!` opens a script header.
            let shebang = op_len >= 2 && op[0] == b'#' && op[1] == b'!';
            let op_class = op_left_class(op[0] as i32);
            if lexer.lookahead == ch('/') && !shebang && (v(op_class) || v(tok::OP_NAME)) {
                let mut ends_in_slash = false;
                let mut at_comment = false;
                while !at_comment {
                    let c = lexer.lookahead;
                    if c == ch('/') {
                        advance(lexer);
                        at_comment = lexer.lookahead == ch('/') || lexer.lookahead == ch('*');
                    } else if is_op_char(c) {
                        advance(lexer);
                    } else {
                        break;
                    }
                    ends_in_slash = !at_comment && c == ch('/');
                }
                // A Unicode opchar would carry the operator past what this
                // reads, so hand the whole token back to the internal lexer.
                if ends_in_slash && lexer.lookahead < 0x80 {
                    lexer.mark_end();
                    lexer.result_symbol = if v(op_class) { op_class } else { tok::OP_NAME };
                    return true;
                }
                return false;
            }
            // The branch is also entered for COLON_EOL-only states.
            let postfix_sym = if op_len == 1 && op[0] == b'*' {
                tok::POSTFIX_STAR
            } else {
                tok::POSTFIX_OP
            };
            if !v(postfix_sym) {
                return false;
            }
            // These sequences are not infix operators, so the line does not continue.
            if matches!(op[0], b'=' | b'<' | b'>' | b'#' | b'@' | b'?')
                && op_in(
                    &op,
                    op_len,
                    &["=", "#", "@", "=>", "<-", "<:", ">:", "<%", "?=>", "=>>"],
                )
            {
                return false;
            }
            // A trailing comment counts as the line end.
            if !rest_of_line_is_blank_or_comments(lexer) {
                // An operator directly before a closing delimiter or a list
                // separator is postfix.
                if is_close_or_separator(lexer.lookahead) {
                    lexer.result_symbol = postfix_sym;
                    return true;
                }
                // The assignment `=` starts no expression either.
                if lexer.lookahead == ch('=') {
                    advance(lexer);
                    if !is_op_char(lexer.lookahead) {
                        lexer.result_symbol = postfix_sym;
                        return true;
                    }
                }
                return false;
            }
            // The right operand must be able to start an expression.
            if !has_operand(lexer) {
                lexer.result_symbol = postfix_sym;
                return true;
            }
            // A `.` or a `=` next also ends the infix reading.
            if lexer.lookahead == ch('.') || lexer.lookahead == ch('=') {
                return false;
            }
            // No expression starts with `@` either.
            if lexer.lookahead == ch('@') {
                lexer.result_symbol = postfix_sym;
                return true;
            }
            // A next line starting with a definition keyword begins a new
            // statement, so the operator was postfix.
            if lexer.lookahead >= ch('a') && lexer.lookahead <= ch('z') {
                const DEFINITION_WORDS: [&str; 20] = [
                    "abstract",
                    "class",
                    "def",
                    "enum",
                    "export",
                    "final",
                    "given",
                    "import",
                    "implicit",
                    "lazy",
                    "object",
                    "override",
                    "package",
                    "private",
                    "protected",
                    "sealed",
                    "trait",
                    "type",
                    "val",
                    "var",
                ];
                let w = read_word(lexer, 10); // sizeof "protected"
                if w.ret > 0 && w.is_in(&DEFINITION_WORDS) {
                    lexer.result_symbol = postfix_sym;
                    return true;
                }
            }
            // Any other operand continues the expression.
            return false;
        }

        // Mid-line block comments with no layout decision pending. `/*` is
        // plain text where SUPPRESS_BLOCK_COMMENT or a string-content state is
        // valid. In error recovery all symbols look valid.
        if v(tok::BLOCK_COMMENT)
            && lexer.lookahead == ch('/')
            && (v(tok::ERROR_SENTINEL)
                || !(v(tok::SUPPRESS_BLOCK_COMMENT)
                    || v(tok::SIMPLE_STRING_MIDDLE)
                    || v(tok::INTERPOLATED_STRING_MIDDLE)
                    || v(tok::RAW_STRING_MIDDLE)
                    || v(tok::RAW_STRING_MULTILINE_MIDDLE)
                    || v(tok::INTERPOLATED_MULTILINE_STRING_MIDDLE)
                    || v(tok::MULTILINE_STRING_END)))
        {
            advance(lexer);
            if lexer.lookahead == ch('*') {
                advance(lexer);
                return lex_block_comment(lexer);
            }
            // A lone '/' or a line comment. Nothing else external can match here.
            return false;
        }

        if v(tok::SIMPLE_STRING_START) && lexer.lookahead == ch('"') {
            advance(lexer);
            lexer.mark_end();

            if lexer.lookahead == ch('"') {
                advance(lexer);
                if lexer.lookahead == ch('"') {
                    advance(lexer);
                    lexer.result_symbol = tok::SIMPLE_MULTILINE_STRING_START;
                    lexer.mark_end();
                    return true;
                }
            }

            lexer.result_symbol = tok::SIMPLE_STRING_START;
            return true;
        }

        // raw" needs two tokens of lookahead, hence the scanner.
        if v(tok::RAW_STRING_START) && lexer.lookahead == ch('r') {
            advance(lexer);
            if lexer.lookahead == ch('a') {
                advance(lexer);
                if lexer.lookahead == ch('w') {
                    advance(lexer);
                    if lexer.lookahead == ch('"') {
                        lexer.mark_end();
                        lexer.result_symbol = tok::RAW_STRING_START;
                        return true;
                    }
                }
            }
        }

        if v(tok::SIMPLE_STRING_MIDDLE) {
            // Error recovery comes here for every token.
            if self.unclosed.jump(lexer) {
                return false;
            }
            let mut walk = Walk::start(lexer);
            let found = scan_string_content(lexer, false, STRING_MODE_SIMPLE);
            if !found {
                walk.reach(lexer);
                self.unclosed = walk;
            }
            return found;
        }

        if v(tok::INTERPOLATED_STRING_MIDDLE) {
            return scan_string_content(lexer, false, STRING_MODE_INTERPOLATED);
        }

        if v(tok::RAW_STRING_MIDDLE) {
            return scan_string_content(lexer, false, STRING_MODE_RAW);
        }

        if v(tok::RAW_STRING_MULTILINE_MIDDLE) {
            return scan_string_content(lexer, true, STRING_MODE_RAW);
        }

        if v(tok::INTERPOLATED_MULTILINE_STRING_MIDDLE) {
            return scan_string_content(lexer, true, STRING_MODE_INTERPOLATED);
        }

        // The simple multiline case has no MIDDLE token and all three kinds
        // share MULTILINE_STRING_END, so this comes after the two checks above.
        if v(tok::MULTILINE_STRING_END) {
            return scan_string_content(lexer, true, STRING_MODE_SIMPLE);
        }

        // Scala 3 lets a `match`/`catch`'s `case` clauses align with the
        // enclosing region. Open a flagged region so the OUTDENT logic above
        // closes it on a same-width non-case line.
        if v(tok::INDENT)
            && !v(tok::ERROR_SENTINEL)
            && newline_count > 0
            && lexer.lookahead == ch('c')
            && prev != -1
            && indentation_size == prev_width
        {
            lexer.mark_end();
            if is_case_clause_intro(lexer) {
                self.indents.push(indentation_size | CASE_INDENT_FLAG);
                lexer.result_symbol = tok::INDENT;
                return true;
            }
            // The word was not `case`. A `catch` at this width belongs to an
            // enclosing try; the `case` probe stopped at its `t`.
            if v(tok::CONTROL_TAIL_GATE) && scan_word(lexer, "tch") {
                lexer.result_symbol = tok::CONTROL_TAIL_GATE;
                return true;
            }
            return false;
        }

        // Zero-width gate before a control-tail keyword, and the alphanumeric
        // operator that ends its line (WORD_OPERATOR_EOL).
        let gate = v(tok::CONTROL_TAIL_GATE);
        let word_op = v(tok::WORD_OPERATOR_EOL)
            && newline_count == 0
            && indentation_size > 0
            && !v(tok::SIMPLE_STRING_START)
            && !v(tok::NAME_GATE);
        if (gate || word_op)
            && !v(tok::ERROR_SENTINEL)
            && (is_word_start(lexer.lookahead) || lexer.lookahead == ch('`'))
        {
            lexer.mark_end();
            if lexer.lookahead == ch('`') {
                if !word_op {
                    return false;
                }
                advance(lexer);
                while lexer.lookahead != ch('`') {
                    if lexer.eof() || lexer.lookahead == ch('\n') || lexer.lookahead == ch('\r') {
                        return false;
                    }
                    advance(lexer);
                }
                advance(lexer);
            } else {
                let w = read_word(lexer, 10); // sizeof "protected"
                if w.ret > 0 && w.is_in(&["catch", "else", "finally", "then", "yield"]) {
                    if gate {
                        lexer.result_symbol = tok::CONTROL_TAIL_GATE;
                        return true;
                    }
                    return false;
                }
                if !word_op {
                    return false;
                }
                // Keywords never name an operator.
                const KEYWORDS: [&str; 46] = [
                    "abstract",
                    "case",
                    "catch",
                    "class",
                    "def",
                    "derives",
                    "do",
                    "else",
                    "end",
                    "enum",
                    "export",
                    "extends",
                    "false",
                    "final",
                    "finally",
                    "for",
                    "forSome",
                    "given",
                    "if",
                    "implicit",
                    "import",
                    "lazy",
                    "macro",
                    "match",
                    "new",
                    "null",
                    "object",
                    "override",
                    "package",
                    "private",
                    "protected",
                    "return",
                    "sealed",
                    "super",
                    "then",
                    "this",
                    "throw",
                    "trait",
                    "true",
                    "try",
                    "type",
                    "val",
                    "var",
                    "while",
                    "with",
                    "yield",
                ];
                // A lone `_` is a placeholder or an eta-expansion, not a name.
                if w.ret > 0 && (w.is_in(&KEYWORDS) || w.is("_")) {
                    return false;
                }
                // An operator suffix after a final `_` belongs to the name.
                if w.underscore_tail {
                    while is_op_char(lexer.lookahead) {
                        advance(lexer);
                    }
                }
                // A non-ASCII letter carries the name on past what read_word takes.
                if lexer.lookahead > 127 {
                    return false;
                }
            }
            lexer.mark_end();
            // Only a comment may follow on the line.
            if !rest_of_line_is_blank_or_comments(lexer)
                || (lexer.lookahead != ch('\n') && lexer.lookahead != ch('\r'))
            {
                return false;
            }
            if lexer.lookahead == ch('\r') {
                advance(lexer);
            }
            if lexer.lookahead == ch('\n') {
                advance(lexer);
            }
            let mut width = 0i16;
            while lexer.lookahead == ch(' ') || lexer.lookahead == ch('\t') {
                advance(lexer);
                width = width.wrapping_add(1);
            }
            // A blank line ends the expression, and so does a line that closes
            // the indentation region.
            if lexer.eof()
                || lexer.lookahead == ch('\n')
                || lexer.lookahead == ch('\r')
                || width < prev_width
            {
                return false;
            }
            if !has_operand(lexer)
                || lexer.lookahead == ch('.')
                || lexer.lookahead == ch('=')
                || lexer.lookahead == ch('@')
            {
                return false;
            }
            // Words that start a definition or a clause can't start an operand.
            if lexer.lookahead >= ch('a') && lexer.lookahead <= ch('z') {
                const NOT_OPERAND: [&str; 33] = [
                    "abstract",
                    "case",
                    "catch",
                    "class",
                    "def",
                    "derives",
                    "do",
                    "else",
                    "end",
                    "enum",
                    "export",
                    "extends",
                    "final",
                    "finally",
                    "forSome",
                    "given",
                    "implicit",
                    "import",
                    "lazy",
                    "match",
                    "object",
                    "override",
                    "package",
                    "private",
                    "protected",
                    "sealed",
                    "then",
                    "trait",
                    "type",
                    "val",
                    "var",
                    "with",
                    "yield",
                ];
                let next = read_word(lexer, 10); // sizeof "protected"
                if next.ret > 0 && next.is_in(&NOT_OPERAND) {
                    return false;
                }
            }
            lexer.result_symbol = tok::WORD_OPERATOR_EOL;
            return true;
        }

        // A case clause where an expression starts is a partial function
        // (SIP-75). After `catch` the clause is already part of the grammar,
        // so no region opens after a control tail.
        if v(tok::INDENT)
            && !v(tok::ERROR_SENTINEL)
            && newline_count == 0
            && lexer.lookahead == ch('c')
            && self.lambda_column != AFTER_CONTROL_TAIL
        {
            lexer.mark_end();
            if is_case_clause_intro(lexer) {
                // `for case x <- xs` is a generator.
                let line = scan_rest_of_line(lexer);
                if line.has_case_arrow && !line.generator_first {
                    self.indents.push(
                        (if prev_width < 0 { 0 } else { prev_width })
                            | LAMBDA_LINE_FLAG
                            | CASE_INDENT_FLAG,
                    );
                    lexer.result_symbol = tok::INDENT;
                    return true;
                }
            }
        }

        false
    }
}

impl arborist::ExternalScanner for Scanner {
    /// `tree_sitter_scala_external_scanner_scan`
    fn scan(&mut self, lexer: &mut arborist::Lexer<'_>, valid_symbols: &[bool]) -> bool {
        let res = self.scan_impl(lexer, valid_symbols);
        // Track whether the last returned token was a fewer-braces colon.
        // Comments in between keep the flag.
        if res {
            if lexer.result_symbol == tok::COLON_EOL {
                self.after_colon_eol = 1;
            } else if lexer.result_symbol != tok::BLOCK_COMMENT {
                self.after_colon_eol = 0;
                self.lambda_column = if lexer.result_symbol == tok::CONTROL_TAIL_GATE {
                    AFTER_CONTROL_TAIL
                } else {
                    -1
                };
            }
        }
        res
    }

    /// `tree_sitter_scala_external_scanner_serialize`
    fn serialize(&self, buf: &mut [u8; SERIALIZATION_BUFFER_SIZE]) -> usize {
        // Too deep to fit: C stores nothing, so the state reads back as reset.
        if (self.indents.len() + 7) * 2 > SERIALIZATION_BUFFER_SIZE {
            return 0;
        }

        let mut size = 0;
        let mut put = |v: i16| {
            // memcpy of an int16_t, little-endian
            buf[size..size + 2].copy_from_slice(&v.to_le_bytes());
            size += 2;
        };
        put(self.last_indentation_size);
        put(self.last_newline_count);
        put(self.last_column);
        put(self.last_char);
        put(self.after_colon_eol);
        put(self.statement_indent);
        put(self.lambda_column);
        for &v in &self.indents {
            put(v);
        }
        size
    }

    /// `tree_sitter_scala_external_scanner_deserialize`
    fn deserialize(&mut self, buf: &[u8]) {
        self.indents.clear();
        self.last_indentation_size = -1;
        self.last_column = -1;
        self.last_char = 0;
        self.last_newline_count = 0;
        self.after_colon_eol = 0;
        self.statement_indent = -1;
        self.lambda_column = -1;

        if buf.is_empty() {
            return;
        }

        // The length is always even and at least 14: it comes from serialize.
        let get = |i: usize| i16::from_le_bytes([buf[i], buf[i + 1]]);
        self.last_indentation_size = get(0);
        self.last_newline_count = get(2);
        self.last_column = get(4);
        self.last_char = get(6);
        self.after_colon_eol = get(8);
        self.statement_indent = get(10);
        self.lambda_column = get(12);
        for size in (14..buf.len() - 1).step_by(2) {
            self.indents.push(get(size));
        }
    }
}

pub(crate) fn new() -> Box<dyn arborist::ExternalScanner> {
    Box::new(Scanner::new())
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

    fn roundtrip(s: &Scanner) -> (Scanner, Vec<u8>) {
        let b = serialize(s);
        // Dirty target: deserialize must replace all of it.
        let mut got = Scanner {
            indents: vec![9, 9],
            last_indentation_size: 7,
            last_newline_count: 7,
            last_column: 7,
            last_char: 7,
            after_colon_eol: 7,
            statement_indent: 7,
            lambda_column: 7,
            ..Scanner::new()
        };
        got.deserialize(&b);
        assert_eq!(b, serialize(&got), "serialize after deserialize differs");
        (got, b)
    }

    #[test]
    fn serialize_bytes() {
        // new() leaves -1, 0, -1, 0, 0, -1, -1 and no indents.
        assert_eq!(
            serialize(&Scanner::new()),
            [
                0xFF, 0xFF, 0, 0, 0xFF, 0xFF, 0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF
            ],
            "fresh scanner"
        );

        let s = Scanner {
            indents: vec![0, 2, 0x1234, -2],
            last_indentation_size: 4,
            last_newline_count: -32768,
            last_column: 0x0102,
            last_char: 0x7FFF,
            after_colon_eol: 1,
            statement_indent: 3,
            lambda_column: -2,
            ..Scanner::new()
        };
        let (got, b) = roundtrip(&s);
        // Seven int16 then the indents, all little-endian.
        let want = [
            4, 0, 0, 0x80, 2, 1, 0xFF, 0x7F, 1, 0, 3, 0, 0xFE, 0xFF, 0, 0, 2, 0, 0x34, 0x12, 0xFE,
            0xFF,
        ];
        assert_eq!(b, want);
        assert_eq!(got, s);
    }

    #[test]
    fn deserialize_empty() {
        let mut s = Scanner {
            indents: vec![0, 4],
            last_indentation_size: 3,
            last_newline_count: 2,
            last_column: 1,
            last_char: 5,
            after_colon_eol: 1,
            statement_indent: 6,
            lambda_column: 8,
            ..Scanner::new()
        };
        s.deserialize(&[]);
        assert_eq!(s, Scanner::new());
    }

    #[test]
    fn serialize_limits() {
        // 505 indents fill the buffer exactly.
        let mut s = Scanner::new();
        s.indents.extend((0..505).map(|i| i as i16));
        let (mut got, b) = roundtrip(&s);
        assert!(
            b.len() == 1024 && got.indents.len() == 505 && got.indents[504] == 504,
            "len = {}, indents = {}",
            b.len(),
            got.indents.len()
        );

        // One more and C writes nothing, so the state comes back reset.
        s.indents.push(505);
        s.last_newline_count = 5;
        let b = serialize(&s);
        got.deserialize(&b);
        assert!(
            b.is_empty() && got == Scanner::new(),
            "len = {}, state = {got:?}",
            b.len()
        );
    }

    // The libc predicates in the "C" locale are ASCII only. U+00A0, U+0085, U+2028, U+3000 and -1
    // are the usual traps.
    #[test]
    fn wctype() {
        for c in -2..0x3100i32 {
            let space = matches!(c, 32 | 9..=13);
            let alpha = (0..128).contains(&c) && matches!(c | 0x20, 97..=122);
            let alnum = alpha || matches!(c, 48..=57);
            assert!(
                iswspace(c) == space && iswalpha(c) == alpha && iswalnum(c) == alnum,
                "c = {c}: iswspace {}, iswalpha {}, iswalnum {}",
                iswspace(c),
                iswalpha(c),
                iswalnum(c)
            );
        }
    }
}
