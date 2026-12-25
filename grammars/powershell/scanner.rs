//! Port of tree-sitter-powershell 0.26.4 `src/scanner.c` (copyright Microsoft Corporation, MIT
//! License): one zero-width external token, the statement terminator. No state.

use crate::cctype::iswspace;
use arborist::{ExternalScanner, Lexer, SERIALIZATION_BUFFER_SIZE};

const STATEMENT_TERMINATOR: u16 = 0;

struct Scanner;

impl ExternalScanner for Scanner {
    fn scan(&mut self, lexer: &mut Lexer<'_>, valid_symbols: &[bool]) -> bool {
        if !valid_symbols[STATEMENT_TERMINATOR as usize] {
            return false;
        }
        lexer.result_symbol = STATEMENT_TERMINATOR;
        // The token is empty: all of the input below is lookahead only.
        lexer.mark_end();
        loop {
            let c = lexer.lookahead;
            if c == 0 || matches!(u8::try_from(c), Ok(b'}' | b';' | b')' | b'\n')) {
                return true;
            }
            if !iswspace(c) {
                return false;
            }
            lexer.advance(true);
        }
    }

    fn serialize(&self, _buf: &mut [u8; SERIALIZATION_BUFFER_SIZE]) -> usize {
        0
    }

    fn deserialize(&mut self, _buf: &[u8]) {}

    fn reset(&mut self) -> bool {
        true
    }
}

pub(crate) fn new() -> Box<dyn ExternalScanner> {
    Box::new(Scanner)
}
