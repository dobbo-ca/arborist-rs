# Contract changes

Changes to the frozen interface in `src/api.rs` (and the public API it names), after it
merged. One dated entry per change: what changed and why.

## 2026-11-13: `ExternalScanner: Any`, and the `Parser::kept_scanner` hook

- `pub trait ExternalScanner: std::any::Any + Send` (was `Send`). A scanner owns its data, so it
  is `'static`; nothing else changes for a scanner.
- `Parser::kept_scanner(&self) -> Option<&dyn ExternalScanner>` in `src/export.rs`
  (`#[doc(hidden)]`, gositter `export_test.go` `KeptScanner`). It returns the scanner the parser
  keeps for its next parse in the same language; it works once the parser lands (plan Task 11).
- Why: gositter `reset_test.go` (`TestResetIsNew` for bash, cpp, hcl, python;
  `TestResetDropsBigBuffers` for bash, hcl) inspects the kept scanner. With the supertrait, a test
  upcasts it (`let a: &dyn Any = s;`) and calls `a.downcast_ref::<bash::Scanner>()`.
- Needed by: the grammars (bead gositter-rs-vjz.12).

## 2026-12-20: `Limits`, `Parser::parse_with`, and a work cap on `parse` (0.2.0)

- `pub struct Limits<'a> { work_per_byte: u32, max_stall: u32, cancel: Option<&'a AtomicBool> }`
  and `Parser::parse_with(&mut self, src: &[u8], limits: &Limits<'_>) -> Option<&Tree>`. A parse
  stops with `None`, and the parser is reset, after more than `work_per_byte * (src.len() + 1)`
  advance calls, after more than `max_stall` advance calls in a row that do not pass the furthest
  byte reached, or once `cancel` is set. 0 is no limit.
- `parse(src)` is `parse_with(src, &Limits::default())`: a cap of `DEFAULT_WORK_PER_BYTE`, no
  stall limit, no cancel flag. It now returns `None` on input that error recovery retries without
  end, where it ran without bound before. The default is a margin over the most work per byte of
  the regress corpus (`tests/parser.rs` `work_census`).
- `parse_budget(src, n)` has no work cap and gives the same result as before for every `n`.
- `Parser::last_work(&self) -> u64` in `src/export.rs` (`#[doc(hidden)]`): the advance calls of
  the last parse.
- Why: fuzz inputs in zig and julia made `parse` run without end and grow its memory; a stall
  limit alone does not bound the total, because progress resets it.
- Decided in review, after fuzz timeouts in the scheduled fuzz runs.
- Later (issue #83): with the error recovery of tree-sitter v0.25.10 those inputs parse. The limits
  stay: v0.25.10 still loops on some inputs (`TSX_LOOP` in `tests/parser.rs`).

## 2026-12-29: `Lexer::position`, `Lexer::skip_to` and `LexerPosition`

- `Lexer::position(&self) -> LexerPosition`, `Lexer::skip_to(&mut self, LexerPosition) -> bool`
  and `LexerPosition::byte(self) -> u32`. `skip_to` leaves the lexer as `advance(false)`
  repeated up to that position does, in constant time; it does nothing and returns false while
  a logger is set. The position must be one of the same source.
- Why (issue #90): the Erlang scanner walked a run of quotes, or the rest of the file after an
  unclosed triple-quoted string, again from every position, so 1 MB of `"` took minutes. It now
  remembers what it saw and jumps over it.

## 2026-12-29: `work_per_byte` counts the work on the stack and the trees; `parse_budget` has the cap

- `Limits::work_per_byte`, and so `parse` and `parse_with`: after the first 2^24 stack links
  walked, children copied from one ERROR node into the next and nodes compared, every 8 more
  count as one advance call. A parse that hits the cap returns `None`, as before. `last_work`
  still counts advance calls only.
- `parse_budget(src, n)` with `n > 0` now also has the work cap of `parse`
  (`DEFAULT_WORK_PER_BYTE`). `n == 0` is no limit at all, as before.
- Why (issue #92): on some broken sources that work grows with the square of the input while the
  advance calls stay at 1 to 2 per byte, so no limit stopped them, and `parse_budget` did not
  stop error recovery (80 KB of `! )` in C: minutes). C tree-sitter does the same work.
- Not counted: what a lexer or external scanner reads again (a single token), and the parse that
  finishes under the cap, which is as slow as before.

## 2027-01-01: `parse` returns `None` for a source it cannot index; skips over an error count as work

- `parse`, `parse_with` and `parse_budget` return `None` for a source longer than 2^32 - 6 bytes.
  Positions are 32 bits, and such a source parsed as its first `len % 2^32` bytes, or never
  ended.
- They also return `None`, where they panicked, when the states of the external scanner do not
  fit in 2^32 bytes. A state above 24 bytes is not added again while a table of 4096 entries, by
  the hash of the state, still has it, so that takes far longer sources.
- `Limits::work_per_byte` also counts the steps of a skip over an error, and the nodes two stack
  versions have to merge. A skip that comes to a place where an earlier one has been ends where
  that one did, so the steps do not grow with the square of a line any more.
- `Limits::cancel` is also read at every step of such a skip. One skip can go to the end of the
  source within one advance call, and a scanner that reads to the end at every step makes that
  take long. What the scanner reads there is not counted (see above).
- No stack depth depends on the source: `parse`, `Node::parent`, `Node::child_by_field_id` and
  `Node::to_sexp` ran out of stack on deep trees, which aborts the process.

## 2027-01-01: `Lexer::mark_start`

- `Lexer::mark_start(&mut self)`: the token starts here, as `advance(true)` leaves it. `skip_to` is
  `advance(false)` repeated and does not move the start of the token.
- Why: the JavaScript and TypeScript scanners jump over comments that they have seen, and a `?`
  after them can be a token.
