//! What a generated `lex.rs` calls. `LexOps` is the lexer interface of `lex` and `lex_keywords`,
//! so the runtime `Lexer` and the oracle's `MockLexer` both drive the same generated code.

/// The lexer methods a generated lex function uses (gositter `lexer.go`).
pub trait LexOps {
    fn lookahead(&self) -> i32;
    fn eof(&self) -> bool;
    fn advance(&mut self, skip: bool);
    /// `advance(skip)` while the lookahead is an ASCII character in `set`.
    fn advance_run(&mut self, set: &'static [bool; 256], skip: bool);
    fn mark_end(&mut self);
    fn set_result_symbol(&mut self, sym: u16);
}

impl LexOps for arborist::Lexer<'_> {
    #[inline]
    fn lookahead(&self) -> i32 {
        self.lookahead
    }
    #[inline]
    fn eof(&self) -> bool {
        arborist::Lexer::eof(self)
    }
    #[inline]
    fn advance(&mut self, skip: bool) {
        arborist::Lexer::advance(self, skip)
    }
    #[inline]
    fn advance_run(&mut self, set: &'static [bool; 256], skip: bool) {
        arborist::Lexer::advance_run(self, set, skip)
    }
    #[inline]
    fn mark_end(&mut self) {
        arborist::Lexer::mark_end(self)
    }
    #[inline]
    fn set_result_symbol(&mut self, sym: u16) {
        self.result_symbol = sym;
    }
}

/// C `set_contains`: binary search over `(start, end)` ranges, as `gengrammar/src/cond.rs`.
pub fn set_contains(ranges: &[(i32, i32)], lookahead: i32) -> bool {
    let (mut index, mut size) = (0, ranges.len());
    if size == 0 {
        return false;
    }
    while size > 1 {
        let half = size / 2;
        let mid = index + half;
        let (start, end) = ranges[mid];
        if (start..=end).contains(&lookahead) {
            return true;
        } else if lookahead > end {
            index = mid;
        }
        size -= half;
    }
    (ranges[index].0..=ranges[index].1).contains(&lookahead)
}

/// `set_contains` with the answers for code points below 128 precomputed:
/// `ascii[c] == set_contains(ranges, c)`.
#[inline]
pub fn set_contains_ascii(ascii: &[bool; 128], ranges: &[(i32, i32)], lookahead: i32) -> bool {
    if (0..128).contains(&lookahead) {
        ascii[lookahead as usize]
    } else {
        set_contains(ranges, lookahead)
    }
}

/// An `advance_run` set for a scanner: every ASCII character but NUL and those in `stop`.
pub(crate) const fn ascii_except(stop: &[u8]) -> [bool; 256] {
    let mut set = [false; 256];
    let mut c = 1;
    while c < 128 {
        set[c] = true;
        c += 1;
    }
    let mut i = 0;
    while i < stop.len() {
        set[stop[i] as usize] = false;
        i += 1;
    }
    set
}

/// Consumes `lookahead` and, when it is in `set`, the run of `set` characters after it: what
/// one `advance` per character does.
#[inline]
pub(crate) fn advance_in(l: &mut arborist::Lexer<'_>, set: &'static [bool; 256], skip: bool) {
    if set.get(l.lookahead as usize) == Some(&true) {
        l.advance_run(set, skip);
    } else {
        l.advance(skip);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn ascii_except() {
        let set = super::ascii_except(b"*/");
        for (c, &inside) in set.iter().enumerate() {
            let want = (1..128).contains(&c) && c != usize::from(b'*') && c != usize::from(b'/');
            assert_eq!(inside, want, "{c}");
        }
    }
}
