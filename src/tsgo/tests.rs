use super::*;

fn analyzer() -> TsgoAnalyzer {
    TsgoAnalyzer::new(TsgoConfig::default()).unwrap()
}

#[test]
fn precompiled_module_loads() {
    let ts = typescript(&TsgoConfig::default()).unwrap();
    assert!(ts.version().unwrap().starts_with("Version"));
}

#[test]
fn probe_line_points_at_the_extraction_assignment() {
    let probe = build_probe(
        "export const handler = async (input: FunctionInput) => input;",
        "{ a: number }",
    );

    let lines: Vec<&str> = probe.text.lines().collect();
    assert_eq!(
        lines[probe.line - 1],
        "const __zenExtract: never = __fnResult;"
    );
}

#[test]
fn probe_types_are_extracted_and_rejected_when_useless() {
    assert_eq!(
        extract_probe_type("Type '{ a: number; }' is not assignable to type 'never'."),
        Some("{ a: number; }".to_string())
    );
    assert_eq!(
        extract_probe_type("Type 'any' is not assignable to type 'never'."),
        None
    );
    assert_eq!(extract_probe_type("something else"), None);
}

#[test]
fn resolves_a_return_type() {
    let resolved = analyzer().resolve(
        "export const handler = (input: FunctionInput) => ({ doubled: input.a * 2 });",
        "{ a: number }",
    );

    assert_eq!(resolved.as_deref(), Some("{ doubled: number; }"));
}

#[test]
fn resolves_through_an_awaited_promise() {
    let resolved = analyzer().resolve(
        "export const handler = async (input: FunctionInput) => ({ name: input.name, ok: true });",
        "{ name: string }",
    );

    assert_eq!(resolved.as_deref(), Some("{ name: string; ok: boolean; }"));
}

#[test]
fn unresolvable_functions_are_cached_as_none() {
    let analyzer = analyzer();
    let source = "export const handler = (input: FunctionInput): any => input;";

    assert_eq!(analyzer.resolve(source, "{ a: number }"), None);
    assert_eq!(analyzer.resolve(source, "{ a: number }"), None);
    assert_eq!(analyzer.resolved.len(), 1);
}

#[test]
fn repeated_sources_hit_the_cache() {
    let analyzer = analyzer();
    let source = "export const handler = (input: FunctionInput) => ({ v: input.a });";

    let first = analyzer.resolve(source, "{ a: string }");
    let second = analyzer.resolve(source, "{ a: string }");

    assert_eq!(first, second);
    assert_eq!(
        analyzer.resolved.len(),
        1,
        "one entry for one (source, input)"
    );

    analyzer.resolve(source, "{ a: number }");
    assert_eq!(analyzer.resolved.len(), 2, "input type is part of the key");
}

/// A guest that traps must not wedge the analyzer: the session is dropped
/// and rebuilt, so later probes still resolve.
#[test]
fn survives_a_pathological_source() {
    let analyzer = analyzer();

    analyzer.resolve("this is not typescript at all ((((", "{ a: number }");

    let resolved = analyzer.resolve(
        "export const handler = (input: FunctionInput) => ({ ok: input.a });",
        "{ a: number }",
    );
    assert_eq!(resolved.as_deref(), Some("{ ok: number; }"));
}

/// The containment promise: a guest that cannot even start — here because
/// its memory ceiling is far below what the compiler needs — surfaces as
/// an unresolved type, not as a panic out of `resolve`.
#[test]
fn a_guest_that_cannot_run_resolves_to_none() {
    let analyzer = TsgoAnalyzer::new(TsgoConfig {
        memory_bytes: 1 << 16,
        ..Default::default()
    })
    .expect("loading the module is independent of the store limit");

    let resolved = analyzer.resolve(
        "export const handler = (input: FunctionInput) => ({ ok: input.a });",
        "{ a: number }",
    );

    assert_eq!(resolved, None);
}
