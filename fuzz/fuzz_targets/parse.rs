//! Byte 0 picks a grammar, the rest is the source. The dump of a parse that finishes must not
//! change when the parser parsed another input in between, and must carry none of treedump's
//! failed checks but `OOB=`; the indexes past the counts are checked on the tree instead.
#![no_main]

#[path = "../common.rs"]
mod fuzz_common;

use arborist::Node;
use fuzz_common::{dump_tree, languages, on_big_stack, parser};
use libfuzzer_sys::fuzz_target;

const OTHER: &[u8] = b"{\"a\": [1, 2.5, true, null, \"x\"]}\nx = f(y)\n";

/// `child` and `field_name_for_child` end at `child_count`. `named_child` ends at
/// `named_child_count` unless a visible anonymous child has named children: tree-sitter's
/// named_child descends into it, its named_child_count does not count them (#62).
fn check_counts(n: Node<'_>) -> bool {
    let (cc, ncc) = (n.child_count(), n.named_child_count());
    let at = (n.kind(), n.start_byte(), n.end_byte());
    assert!(n.child(cc).is_none(), "child(child_count) at {at:?}");
    assert!(
        n.field_name_for_child(cc).is_none(),
        "field_name_for_child(child_count) at {at:?}"
    );
    if n.named_child(ncc).is_some() {
        let mut kids = Vec::new();
        n.children(&mut kids);
        assert!(
            kids.iter()
                .any(|k| !k.is_named() && k.named_child_count() > 0),
            "named_child(named_child_count) at {at:?}"
        );
    }
    true
}

fn run(data: &[u8]) {
    let Some((&g, src)) = data.split_first() else {
        return;
    };
    let l = languages()[usize::from(g) % languages().len()];
    let mut p = parser(l);
    // The default work cap stops some inputs; where it stops depends only on the input.
    let Some(first) = p.parse(src).map(|t| dump_tree(t, l, src)) else {
        return;
    };
    p.parse(OTHER).unwrap();
    let tree = p.parse(src).unwrap();
    let again = dump_tree(tree, l, src);
    assert!(first == again, "the dump changed after another parse");
    for bad in [&b" T!"[..], b"CURSORKIDS="] {
        assert!(
            !first.windows(bad.len()).any(|w| w == bad),
            "dump has {:?}",
            String::from_utf8_lossy(bad)
        );
    }
    tree.root_node().preorder(check_counts);
}

fuzz_target!(|data: &[u8]| on_big_stack(data, run));
