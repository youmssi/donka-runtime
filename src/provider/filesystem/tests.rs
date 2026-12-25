use super::*;
use crate::engine_ext::EngineExtension;

/// Mixed-case file names must be reachable at evaluation time (which
/// lowercases lookup keys via `ImmutableLoader::load`), while the
/// original casing is preserved for display in the rules OpenAPI spec.
#[test]
fn load_from_directory_lowercases_keys_but_keeps_display_path() {
    let dir = env::temp_dir().join(format!(
        "gorules-agent-fs-test-{}-{}",
        std::process::id(),
        "load_from_directory_lowercases_keys_but_keeps_display_path"
    ));
    fs::create_dir_all(&dir).expect("failed to create temp test dir");

    let graph_json = r#"{
        "contentType": "graph",
        "nodes": [
            { "id": "in", "name": "request", "type": "inputNode" },
            { "id": "out", "name": "response", "type": "outputNode" }
        ],
        "edges": [{ "id": "e1", "sourceId": "in", "targetId": "out" }]
    }"#;
    fs::write(dir.join("Mixed Case Rule"), graph_json).expect("failed to write graph fixture");

    let result = load_from_directory(&dir);

    // Clean up before asserting so the temp dir is never left behind on failure.
    let _ = fs::remove_dir_all(&dir);

    let project = result.expect("failed to load project from directory");

    let keys = project.engine.decision_keys();
    assert!(
        keys.contains(&"mixed case rule".to_string()),
        "expected lowercased key in decision_keys(), got {keys:?}"
    );

    let entries = project.engine.spec_entries();
    let entry = entries
        .iter()
        .find(|e| e.path.as_ref() == "Mixed Case Rule")
        .expect("expected an entry with the original-cased display path");
    assert_eq!(entry.path.as_ref(), "Mixed Case Rule");
}
