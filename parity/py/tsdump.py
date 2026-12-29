"""The C-runtime oracle for the grammars gositter v0.2.0 does not have at the locked version
(scala v0.26.15, swift 0.7.4,
powershell 0.26.4, sql 0.3.11, elixir 0.3.5, erlang and r of tree-sitter-language-pack 0.11.0, objc 3.0.2, ocaml 0.26.0,
blood 0.1.4, commonlisp 0.4.1, dm 0.25.4, fortran 0.6.0, solidity 1.2.13, vb-dotnet 0.3.0): the C runtime through py-tree-sitter, with the grammar wheels
graphifyy installs. The dump format is `treedump/src/lib.rs` (gositter `internal/treedump`),
line for line, so its output is compared byte for byte with the Rust `gsdump dump`.

usage: python -I tsdump.py <dir> <in> <out>
    <out>/<file>.dump for each regular file in <in> whose name does not end in .dump or .dump.gz,
    in byte order of the names, as `gsdump dump`.
"""

import os
import sys
import threading

import tree_sitter as ts

# Regress dir -> grammar module. A grammar is listed only where it is checked against goldens
# (json, python, go: this tool against the C goldens) or against the Rust tool (the others).
# "module:function" where the function is not `language`.
MODULES = {
    "blood": "tree_sitter_blood",
    "commonlisp": "tree_sitter_commonlisp",
    "dm": "tree_sitter_dm",
    "elixir": "tree_sitter_elixir",
    # graphifyy loads erlang from the language pack.
    "erlang": "tree_sitter_language_pack.bindings.erlang",
    "fortran": "tree_sitter_fortran",
    "go": "tree_sitter_go",
    "json": "tree_sitter_json",
    "objc": "tree_sitter_objc",
    "ocaml": "tree_sitter_ocaml:language_ocaml",
    "ocaml_interface": "tree_sitter_ocaml:language_ocaml_interface",
    "powershell": "tree_sitter_powershell",
    "python": "tree_sitter_python",
    "r": "tree_sitter_language_pack.bindings.r",
    "scala": "tree_sitter_scala",
    "solidity": "tree_sitter_solidity",
    "sql": "tree_sitter_sql",
    "swift": "tree_sitter_swift",
    "vbnet": "tree_sitter_vb_dotnet",
}

SEXP_MAX_DEPTH = 100

# treedump NOT_PRINT: assigned code points from U+0080 that Go unicode.IsPrint rejects.
NOT_PRINT = [
    (0x0080, 0x00A0), (0x00AD, 0x00AD), (0x0600, 0x0605), (0x061C, 0x061C), (0x06DD, 0x06DD),
    (0x070F, 0x070F), (0x0890, 0x0891), (0x08E2, 0x08E2), (0x1680, 0x1680), (0x180E, 0x180E),
    (0x2000, 0x200F), (0x2028, 0x202F), (0x205F, 0x2064), (0x2066, 0x206F), (0x3000, 0x3000),
    (0xE000, 0xF8FF), (0xFDD0, 0xFDEF), (0xFEFF, 0xFEFF), (0xFFF9, 0xFFFB), (0x110BD, 0x110BD),
    (0x110CD, 0x110CD), (0x13430, 0x1343F), (0x1BCA0, 0x1BCA3), (0x1D173, 0x1D17A),
    (0xE0001, 0xE0001), (0xE0020, 0xE007F), (0xF0000, 0x10FFFF),
]


def go_is_print(c):
    if c < 0x80:
        return 0x20 <= c < 0x7F
    if c & 0xFFFE == 0xFFFE:
        return False
    return not any(lo <= c <= hi for lo, hi in NOT_PRINT)


def go_quote(s):
    esc = {'"': '\\"', "\\": "\\\\", "\a": "\\a", "\b": "\\b", "\f": "\\f", "\n": "\\n",
           "\r": "\\r", "\t": "\\t", "\v": "\\v"}
    out = ['"']
    for ch in s:
        c = ord(ch)
        if ch in esc:
            out.append(esc[ch])
        elif go_is_print(c):
            out.append(ch)
        elif c < 0x20 or c == 0x7F:
            out.append("\\x%02x" % c)
        elif c < 0x10000:
            out.append("\\u%04x" % c)
        else:
            out.append("\\U%08x" % c)
    out.append('"')
    return "".join(out)


def sampled(i, n):
    return n <= 256 or i < 128 or i >= n - 64 or i % 257 == 0


def past_end(get, i):
    """C returns NULL for an index past the end; py-tree-sitter raises IndexError."""
    try:
        return get(i)
    except IndexError:
        return None


def ident(n):
    if n is None:
        return "nil"
    return "%d:%d:%s" % (n.start_byte, n.end_byte, go_quote(n.type))


def index_from(kids, n, start):
    for i in range(start, len(kids)):
        if kids[i] == n:
            return i
    return None


class Dumper:
    def __init__(self, lang, root, fields, src):
        self.lang = lang
        self.src = src
        self.fields = fields + ["nonexistent_zz"]
        self.tc = root.walk()
        self.out = []
        self.ordinal = 0
        self.max_depth = 0

    def children_by_field(self, n, name):
        # Rust children_by_field_name: no children for a name the language does not have.
        if self.lang.field_id_for_name(name) is None:
            return []
        return n.children_by_field_name(name)

    def visit(self, depth, parent, index_in_parent):
        self.max_depth = max(self.max_depth, depth)
        tc = self.tc
        n = tc.node
        ordinal = self.ordinal
        self.ordinal += 1

        kids, kfield = [], []
        cursor_field = tc.field_name
        if tc.goto_first_child():
            while True:
                kids.append(tc.node)
                kfield.append(tc.field_name)
                if not tc.goto_next_sibling():
                    break
            tc.goto_parent()

        flags = "".join(ch if on else "-" for ch, on in zip(
            "nxmeh", (n.is_named, n.is_extra, n.is_missing, n.is_error, n.has_error)))
        sr, sc = n.start_point
        er, ec = n.end_point
        cc, ncc = n.child_count, n.named_child_count
        w = ["%d %s %d %s %s %d-%d %d:%d-%d:%d %d %d" % (
            depth, go_quote(n.type), n.kind_id, flags, cursor_field or "-",
            n.start_byte, n.end_byte, sr, sc, er, ec, cc, ncc)]
        if cc != len(kids):
            w.append(" CURSORKIDS=%d" % len(kids))

        if (depth <= 64 and index_in_parent <= 256) or ordinal % 101 == 0:
            p = n.parent
            if p is None and parent is None:
                pass
            elif p is not None and parent is not None and p == parent:
                w.append(" P=ok")
            else:
                w.append(" P=" + ident(p))

        for f in self.fields:
            c = n.child_by_field_name(f)
            if c is None and f not in kfield:
                continue
            w.append(" %s=" % f)
            if c is None:
                w.append("nil")
            else:
                i = index_from(kids, c, 0)
                w.append(ident(c) if i is None else str(i))
            w.append("[")
            start = 0
            for k, c in enumerate(self.children_by_field(n, f)):
                if k > 0:
                    w.append(",")
                i = index_from(kids, c, start)
                if i is None:
                    w.append(ident(c))
                else:
                    w.append(str(i))
                    start = i + 1
            w.append("]")

        for i in range(cc):
            if not sampled(i, cc):
                continue
            f = n.field_name_for_child(i)
            if f is not None:
                w.append(" F%d=%s" % (i, f))
            c = n.child(i)
            if not (c is not None and i < len(kids) and c == kids[i]):
                w.append(" C%d=%s" % (i, ident(c)))
        if ncc > 0:
            w.append(" N=")
            start = 0
            for k in range(ncc):
                if not sampled(k, ncc):
                    start = 0
                    continue
                if k > 0:
                    w.append(",")
                c = n.named_child(k)
                if c is None:
                    w.append("nil")
                else:
                    i = index_from(kids, c, start)
                    if i is None:
                        w.append(ident(c))
                    else:
                        w.append(str(i))
                        start = i + 1
        s, e = n.start_byte, n.end_byte
        if s > e or e > len(self.src) or n.text != self.src[s:e]:
            w.append(" T!")
        a, b, f = past_end(n.child, cc), past_end(n.named_child, ncc), past_end(n.field_name_for_child, cc)
        if a is not None or b is not None or f is not None:
            w.append(" OOB=%s/%s/%s" % (ident(a), ident(b), f or ""))
        w.append("\n")
        self.out.append("".join(w))

        if tc.goto_first_child():
            i = 0
            while True:
                self.visit(depth + 1, n, i)
                i += 1
                if not tc.goto_next_sibling():
                    break
            tc.goto_parent()


def dump(lang, tree, src):
    fields = [lang.field_name_for_id(i) for i in range(1, lang.field_count + 1)]
    d = Dumper(lang, tree.root_node, fields, src)
    d.visit(0, None, 0)
    out = "".join(d.out)
    if d.max_depth <= SEXP_MAX_DEPTH:
        out += "SEXP " + str(tree.root_node) + "\n"
    else:
        out += "SEXP skipped\n"
    return out.encode("utf-8")


def main():
    if len(sys.argv) != 4:
        sys.exit("usage: tsdump.py <dir> <in> <out>")
    d, inp, out = sys.argv[1:]
    # fromlist: a dotted name gives the submodule, not its top package.
    name, _, function = MODULES[d].partition(":")
    function = function or "language"
    mod = __import__(name, fromlist=[function])
    lang = ts.Language(getattr(mod, function)())
    parser = ts.Parser(lang)
    os.makedirs(out, exist_ok=True)
    names = sorted(
        (n for n in os.listdir(inp)
         if os.path.isfile(os.path.join(inp, n)) and not n.endswith((".dump", ".dump.gz"))),
        key=lambda n: n.encode("utf-8"))
    for name in names:
        with open(os.path.join(inp, name), "rb") as f:
            src = f.read()
        with open(os.path.join(out, name + ".dump"), "wb") as f:
            f.write(dump(lang, parser.parse(src), src))


if __name__ == "__main__":
    # Deep trees: one Python frame per level.
    sys.setrecursionlimit(1 << 20)
    threading.stack_size(1 << 29)
    failed = []

    def run():
        try:
            main()
        except BaseException as e:  # noqa: BLE001 - reported and turned into the exit status
            failed.append(e)
            raise

    t = threading.Thread(target=run)
    t.start()
    t.join()
    sys.exit(1 if failed else 0)
