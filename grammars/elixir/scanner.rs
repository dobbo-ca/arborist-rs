//! Port of tree-sitter-elixir 0.3.5 `src/scanner.c` (copyright The Elixir Team, Apache License 2.0:
//! `LICENSE` and `NOTICE`): quoted content, special newlines, unary `+`/`-`, `not in` and quoted
//! atom starts. No state.
//!
//! Unlike C, the scanner keeps what it has seen of the blank lines (`Walk`), until `reset`. The
//! results are those of C.

use crate::lex::Walk;
use arborist::{ExternalScanner, Lexer, SERIALIZATION_BUFFER_SIZE};

// enum TokenType; the index is the external token index. 0..=19 are the quoted contents: ten with
// interpolation, then the same ten without (`QUOTED_CONTENT_I_SINGLE` is 0).
const QUOTED_CONTENT_I_SINGLE: usize = 0;
const QUOTED_CONTENT_I_DOUBLE: usize = 1;
const QUOTED_CONTENT_COUNT: usize = 20;
const NEWLINE_BEFORE_DO: usize = 20;
const NEWLINE_BEFORE_BINARY_OPERATOR: usize = 21;
const NEWLINE_BEFORE_COMMENT: usize = 22;
const BEFORE_UNARY_OPERATOR: usize = 23;
const NOT_IN: usize = 24;
const QUOTED_ATOM_START: usize = 25;

/// `quoted_content_infos`: the end delimiter of each of the ten forms. Forms 2 and 3 are heredocs.
const END_DELIMITERS: [u8; 10] = *b"'\"'\")}]>|/";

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

fn is_whitespace(c: i32) -> bool {
    matches!(u8::try_from(c), Ok(b' ' | b'\t' | b'\n' | b'\r'))
}

fn is_inline_whitespace(c: i32) -> bool {
    matches!(u8::try_from(c), Ok(b' ' | b'\t'))
}

fn is_newline(c: i32) -> bool {
    matches!(u8::try_from(c), Ok(b'\n' | b'\r'))
}

fn is_digit(c: i32) -> bool {
    (i32::from(b'0')..=i32::from(b'9')).contains(&c)
}

/// `is_token_end`: `token_terminators` or whitespace.
fn is_token_end(c: i32) -> bool {
    u8::try_from(c).is_ok_and(|c| b"@.+-^*/<>|~=&\\%{}[]()\"',;#".contains(&c)) || is_whitespace(c)
}

fn check_operator_end(lexer: &mut Lexer<'_>) -> bool {
    // Keyword
    if eat(lexer, b':') {
        return !is_whitespace(lexer.lookahead);
    }
    while is_inline_whitespace(lexer.lookahead) {
        lexer.advance(false);
    }
    // Operator identifier with arity
    if eat(lexer, b'/') {
        while is_whitespace(lexer.lookahead) {
            lexer.advance(false);
        }
        if is_digit(lexer.lookahead) {
            return false;
        }
    }
    true
}

fn scan_quoted_content(lexer: &mut Lexer<'_>, token: usize) -> bool {
    lexer.result_symbol = token as u16;

    let supports_interpol = token < 10;
    let end_delimiter = END_DELIMITERS[token % 10];
    let is_heredoc = matches!(token % 10, 2 | 3);
    let delimiter_length = if is_heredoc { 3 } else { 1 };

    let mut has_content = false;
    loop {
        let mut newline = false;

        if is_newline(lexer.lookahead) {
            lexer.advance(false);
            has_content = true;
            newline = true;
            while is_whitespace(lexer.lookahead) {
                lexer.advance(false);
            }
        }

        lexer.mark_end();

        if at(lexer, end_delimiter) {
            let mut length = 1;
            while length < delimiter_length {
                lexer.advance(false);
                if !at(lexer, end_delimiter) {
                    break;
                }
                length += 1;
            }
            if length == delimiter_length && (!is_heredoc || newline) {
                return has_content;
            }
        } else if eat(lexer, b'#') {
            if supports_interpol && at(lexer, b'{') {
                return has_content;
            }
        } else if eat(lexer, b'\\') {
            // In a heredoc the newline is not escaped: it is needed to see the end delimiter.
            if !(is_heredoc && at(lexer, b'\n')) && (supports_interpol || at(lexer, end_delimiter))
            {
                return has_content;
            }
        } else if at(lexer, 0) {
            // The end of the file without an end delimiter: all of it is quoted content.
            return has_content;
        } else {
            lexer.advance(false);
        }
        has_content = true;
    }
}

fn scan_newline(lexer: &mut Lexer<'_>, valid_symbols: &[bool], blank: &mut Walk) -> bool {
    lexer.advance(false);

    if !blank.jump(lexer) {
        *blank = Walk::start(lexer);
        while is_whitespace(lexer.lookahead) {
            lexer.advance(false);
        }
        blank.reach(lexer);
    }

    // The whitespace after the newline is part of the token.
    lexer.mark_end();

    if at(lexer, b'#') {
        lexer.result_symbol = NEWLINE_BEFORE_COMMENT as u16;
        return true;
    }

    if at(lexer, b'd') && valid_symbols[NEWLINE_BEFORE_DO] {
        lexer.result_symbol = NEWLINE_BEFORE_DO as u16;
        lexer.advance(false);
        return eat(lexer, b'o') && is_token_end(lexer.lookahead);
    }

    if !valid_symbols[NEWLINE_BEFORE_BINARY_OPERATOR] {
        return false;
    }
    lexer.result_symbol = NEWLINE_BEFORE_BINARY_OPERATOR as u16;

    // A word operator: the word, then a token end.
    let word = |lexer: &mut Lexer<'_>, rest: &[u8]| {
        rest.iter().all(|&b| eat(lexer, b))
            && is_token_end(lexer.lookahead)
            && check_operator_end(lexer)
    };
    let Ok(first) = u8::try_from(lexer.lookahead) else {
        return false;
    };
    if !b"&=:+-<>^!~|*/.\\waoin".contains(&first) {
        return false;
    }
    lexer.advance(false);
    match first {
        // && &&&
        b'&' => {
            if !eat(lexer, b'&') {
                return false;
            }
            eat(lexer, b'&');
        }
        // = == === =~ =>
        b'=' => {
            if eat(lexer, b'=') {
                eat(lexer, b'=');
            } else if !eat(lexer, b'~') {
                eat(lexer, b'>');
            }
        }
        // :: (::: is an atom)
        b':' => {
            if !eat(lexer, b':') || at(lexer, b':') {
                return false;
            }
        }
        // ++ +++
        b'+' => {
            if !eat(lexer, b'+') {
                return false;
            }
            eat(lexer, b'+');
        }
        // -- --- ->
        b'-' => {
            if eat(lexer, b'-') {
                eat(lexer, b'-');
            } else if !eat(lexer, b'>') {
                return false;
            }
        }
        // < <= <- <> <~ <~> <|> <<< <<~
        b'<' => {
            if eat(lexer, b'=') || eat(lexer, b'-') || eat(lexer, b'>') {
            } else if eat(lexer, b'~') {
                eat(lexer, b'>');
            } else if eat(lexer, b'|') {
                if !eat(lexer, b'>') {
                    return false;
                }
            } else if eat(lexer, b'<') && !(eat(lexer, b'<') || eat(lexer, b'~')) {
                return false;
            }
        }
        // > >= >>>
        b'>' => {
            if !eat(lexer, b'=') && eat(lexer, b'>') && !eat(lexer, b'>') {
                return false;
            }
        }
        // ^^^
        b'^' => {
            if !(eat(lexer, b'^') && eat(lexer, b'^')) {
                return false;
            }
        }
        // != !==
        b'!' => {
            if !eat(lexer, b'=') {
                return false;
            }
            eat(lexer, b'=');
        }
        // ~> ~>>
        b'~' => {
            if !eat(lexer, b'>') {
                return false;
            }
            eat(lexer, b'>');
        }
        // | || ||| |>
        b'|' => {
            if eat(lexer, b'|') {
                eat(lexer, b'|');
            } else {
                eat(lexer, b'>');
            }
        }
        // * **
        b'*' => {
            eat(lexer, b'*');
        }
        // / //
        b'/' => {
            eat(lexer, b'/');
        }
        // . .. (... is an identifier)
        b'.' => {
            if eat(lexer, b'.') && at(lexer, b'.') {
                return false;
            }
        }
        // \\
        b'\\' => {
            if !eat(lexer, b'\\') {
                return false;
            }
        }
        b'w' => return word(lexer, b"hen"),
        b'a' => return word(lexer, b"nd"),
        b'o' => return word(lexer, b"r"),
        b'i' => return word(lexer, b"n"),
        // not in
        _ => {
            if !(eat(lexer, b'o') && eat(lexer, b't')) {
                return false;
            }
            while is_inline_whitespace(lexer.lookahead) {
                lexer.advance(false);
            }
            return eat(lexer, b'i') && word(lexer, b"n");
        }
    }
    check_operator_end(lexer)
}

#[derive(Default)]
struct Scanner {
    /// The whitespace after a newline.
    blank: Walk,
}

impl ExternalScanner for Scanner {
    fn scan(&mut self, lexer: &mut Lexer<'_>, valid_symbols: &[bool]) -> bool {
        // `find_quoted_token_info`: only one quoted content is valid inside quotes. Both of the
        // first two valid means code outside quotes.
        if !(valid_symbols[QUOTED_CONTENT_I_SINGLE] && valid_symbols[QUOTED_CONTENT_I_DOUBLE])
            && let Some(token) = (0..QUOTED_CONTENT_COUNT).find(|&t| valid_symbols[t])
        {
            return scan_quoted_content(lexer, token);
        }

        let mut skipped_whitespace = false;
        while is_inline_whitespace(lexer.lookahead) {
            skipped_whitespace = true;
            lexer.advance(true);
        }

        // Newline, which is either tokenized as a special newline or ignored
        if is_newline(lexer.lookahead)
            && (valid_symbols[NEWLINE_BEFORE_DO]
                || valid_symbols[NEWLINE_BEFORE_BINARY_OPERATOR]
                || valid_symbols[NEWLINE_BEFORE_COMMENT])
        {
            return scan_newline(lexer, valid_symbols, &mut self.blank);
        }

        let unary = skipped_whitespace && valid_symbols[BEFORE_UNARY_OPERATOR];
        if at(lexer, b'+') && unary {
            lexer.mark_end();
            lexer.advance(false);
            if at(lexer, b'+') || at(lexer, b':') || at(lexer, b'/') {
                return false;
            }
            if is_whitespace(lexer.lookahead) {
                return false;
            }
            lexer.result_symbol = BEFORE_UNARY_OPERATOR as u16;
            return true;
        } else if at(lexer, b'-') && unary {
            lexer.mark_end();
            lexer.result_symbol = BEFORE_UNARY_OPERATOR as u16;
            lexer.advance(false);
            if at(lexer, b'-') || at(lexer, b'>') || at(lexer, b':') || at(lexer, b'/') {
                return false;
            }
            return !is_whitespace(lexer.lookahead);
        } else if at(lexer, b'n') && valid_symbols[NOT_IN] {
            lexer.result_symbol = NOT_IN as u16;
            lexer.advance(false);
            if eat(lexer, b'o') && eat(lexer, b't') {
                while is_inline_whitespace(lexer.lookahead) {
                    lexer.advance(false);
                }
                return eat(lexer, b'i') && eat(lexer, b'n') && is_token_end(lexer.lookahead);
            }
        } else if at(lexer, b':') && valid_symbols[QUOTED_ATOM_START] {
            lexer.advance(false);
            lexer.mark_end();
            lexer.result_symbol = QUOTED_ATOM_START as u16;
            return at(lexer, b'"') || at(lexer, b'\'');
        }

        false
    }

    fn serialize(&self, _buf: &mut [u8; SERIALIZATION_BUFFER_SIZE]) -> usize {
        0
    }

    fn deserialize(&mut self, _buf: &[u8]) {}

    fn reset(&mut self) -> bool {
        // The next parse can have another source.
        self.blank = Walk::default();
        true
    }
}

pub(crate) fn new() -> Box<dyn ExternalScanner> {
    Box::new(Scanner::default())
}
