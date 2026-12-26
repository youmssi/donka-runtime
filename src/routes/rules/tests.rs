use super::*;

#[test]
fn sanitize_filename_collapses_disallowed_runs() {
    // '(' is disallowed right after a replacement dash for the preceding
    // space, so it's swallowed (consecutive-dash suppression). ')' then
    // becomes its own replacement dash. The literal '-' that follows is
    // an *allowed* character, not a replacement dash, so it is pushed
    // even though the previous char was a (replacement) dash — hence
    // the double dash before "openapi".
    assert_eq!(
        sanitize_filename("my project (v2)-openapi.json"),
        "my-project-v2--openapi.json"
    );

    // A run of disallowed characters collapses to a single dash.
    assert_eq!(sanitize_filename("a !?b"), "a-b");
}
