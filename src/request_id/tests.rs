use super::safe;

#[test]
fn only_short_plain_references_are_kept() {
    assert!(safe("req_01J9Z3-abc"));
    assert!(safe(&"a".repeat(64)));
    assert!(!safe(&"a".repeat(65)));
    assert!(!safe(""));
    assert!(!safe("a b"));
    assert!(!safe("a\nb"));
    assert!(!safe("<script>"));
}
