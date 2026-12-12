#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use std::path::Path;

use vg_verify::{AstGrepReader, CodeReader};

#[test]
fn the_same_text_read_twice_gives_the_same_facts_and_another_text_gives_its_own() {
    let reader = AstGrepReader::load().expect("the outline rules load");
    let first = reader
        .read_facts(Path::new("src/a.rs"), "pub fn order() {}\n")
        .unwrap();
    let again = reader
        .read_facts(Path::new("src/b.rs"), "pub fn order() {}\n")
        .unwrap();
    let other = reader
        .read_facts(Path::new("src/a.rs"), "pub fn refund() {}\n")
        .unwrap();
    assert_eq!(first, again);
    assert_ne!(first, other);
    assert_eq!(other.definitions[0].name, "refund");
}

#[test]
fn the_same_text_in_another_language_is_read_by_that_language() {
    let reader = AstGrepReader::load().expect("the outline rules load");
    let text = "def order():\n    pass\n";
    let python = reader.read_facts(Path::new("a.py"), text).unwrap();
    let rust = reader.read_facts(Path::new("a.rs"), text).unwrap();
    assert_eq!(python.definitions[0].name, "order");
    assert_ne!(python, rust);
}
