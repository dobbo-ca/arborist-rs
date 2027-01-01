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

/// What a scanner remembers, until the next parse, of a walk over the source, so that it does
/// not take the same walk again from every later position: C does, which takes quadratic time.
/// A walk from any place in `from..=end`, but those in `except`, passes `end`.
#[derive(Clone, Debug, Default)]
pub(crate) struct Walk {
    from: u32,
    /// `None` before the first walk.
    end: Option<arborist::LexerPosition>,
    /// Ranges of bytes, both ends in, sorted and apart.
    except: Vec<(u32, u32)>,
}

impl Walk {
    /// A walk that begins here.
    pub(crate) fn start(l: &arborist::Lexer<'_>) -> Self {
        Walk {
            from: l.position().byte(),
            end: Some(l.position()),
            except: Vec::new(),
        }
    }

    /// The walk got here.
    pub(crate) fn reach(&mut self, l: &arborist::Lexer<'_>) {
        self.end = Some(l.position());
    }

    /// Where the walk began.
    pub(crate) fn from(&self) -> u32 {
        self.from
    }

    /// A walk from a byte in `first..=last` can take another way. `last` must not be before
    /// that of an earlier call.
    pub(crate) fn except(&mut self, mut first: u32, last: u32) {
        while let Some(&(f, l)) = self.except.last()
            && l + 1 >= first
        {
            first = first.min(f);
            self.except.pop();
        }
        self.except.push((first, last));
    }

    /// Goes to the end if this walk gets there from here. Never with a logger, which gets a
    /// message for each character.
    pub(crate) fn jump(&self, l: &mut arborist::Lexer<'_>) -> bool {
        let at = l.position().byte();
        let Some(end) = self.end else { return false };
        let next = self.except.partition_point(|&(_, last)| last < at);
        (self.from..=end.byte()).contains(&at)
            && self.except.get(next).is_none_or(|&(first, _)| at < first)
            && l.skip_to(end)
    }

    /// The lexer is at a place where what follows does not depend on how it got there. The
    /// first time in a scan (`seen` is false) it goes to the last such place, if this walk has
    /// been here (the result), or else the walk begins here.
    pub(crate) fn pass(&mut self, l: &mut arborist::Lexer<'_>, seen: &mut bool) -> bool {
        let first = !std::mem::replace(seen, true);
        let jumped = first && self.jump(l);
        if first && !jumped {
            *self = Walk::start(l);
        }
        self.reach(l);
        jumped
    }
}

/// `LexerPosition` has no `Eq`: one source has one position for a byte.
impl PartialEq for Walk {
    fn eq(&self, other: &Self) -> bool {
        let key = |w: &Self| (w.from, w.end.map(|p| p.byte()));
        key(self) == key(other) && self.except == other.except
    }
}

impl Eq for Walk {}

/// Walks that found no end, by what they looked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Walks<K>(Vec<(K, Walk)>);

impl<K> Default for Walks<K> {
    fn default() -> Self {
        Walks(Vec::new())
    }
}

impl<K: PartialEq> Walks<K> {
    /// `Walk::jump` of the last walk for `key`.
    pub(crate) fn jump(&self, key: &K, l: &mut arborist::Lexer<'_>) -> bool {
        self.0.iter().any(|(k, walk)| k == key && walk.jump(l))
    }

    /// `walk`, for `key`, ended here.
    pub(crate) fn keep(&mut self, key: K, mut walk: Walk, l: &arborist::Lexer<'_>) {
        walk.reach(l);
        self.0.retain(|(k, _)| *k != key);
        self.0.push((key, walk));
    }
}

/// A scan over whitespace and comments (JavaScript, TypeScript). One from any place in it that
/// is not inside a comment ends where it did, with the same result.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Comments {
    walk: Walk,
    /// Where the last comment that `scanned_comment` tells of ends.
    last: u32,
    pub(crate) result: Option<bool>,
}

impl Comments {
    /// A scan that begins here.
    pub(crate) fn start(l: &arborist::Lexer<'_>) -> Self {
        Comments {
            walk: Walk::start(l),
            ..Comments::default()
        }
    }

    /// The comment from `start` ends here. `told`: `scanned_comment` tells of it.
    pub(crate) fn comment(&mut self, start: u32, told: bool, l: &arborist::Lexer<'_>) {
        let end = l.position().byte();
        self.walk.except(start + 1, end - 1);
        if told {
            self.last = end;
        }
    }

    /// The scan ends here.
    pub(crate) fn end(mut self, l: &arborist::Lexer<'_>, result: Option<bool>) -> Self {
        self.walk.reach(l);
        self.result = result;
        self
    }

    /// Goes to the end of this scan if one from here is a part of it.
    pub(crate) fn jump(&self, l: &mut arborist::Lexer<'_>, scanned_comment: &mut bool) -> bool {
        let at = l.position().byte();
        if !self.walk.jump(l) {
            return false;
        }
        // The scan skips, and a `?` after it can be a token.
        l.mark_start();
        *scanned_comment |= self.last > at;
        true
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
