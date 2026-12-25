use super::*;
use config::{Config, Environment};

/// The README documents these names, so they are worth pinning: the
/// `config` crate maps `TSGO__TIMEOUT` onto `tsgo.timeout` through the
/// `__` separator, and a missing section still has to default cleanly.
fn parse(vars: &[(&str, &str)]) -> EnvironmentConfig {
    let source = Environment::default()
        .separator("__")
        .try_parsing(true)
        .source(Some(
            vars.iter()
                .map(|(key, value)| (key.to_string(), value.to_string()))
                .collect(),
        ));

    Config::builder()
        .add_source(source)
        .set_default("provider.type", "Zip")
        .unwrap()
        .build()
        .unwrap()
        .try_deserialize()
        .unwrap()
}

#[test]
fn tsgo_defaults_when_unset() {
    let config = parse(&[]);

    assert!(config.tsgo.enabled);
    assert_eq!(config.tsgo.memory_bytes, 2 << 30);
    assert_eq!(config.tsgo.timeout, Duration::from_secs(30));
    assert_eq!(config.tsgo.cache_capacity, 4_096);
}

#[test]
fn batch_evaluation_limit_defaults_and_reads_the_documented_setting() {
    assert_eq!(parse(&[]).batch_evaluation.max_inputs, 100);
    assert_eq!(
        parse(&[("BATCH_EVALUATION__MAX_INPUTS", "25")])
            .batch_evaluation
            .max_inputs,
        25
    );
}

#[test]
fn tsgo_reads_the_documented_env_vars() {
    let config = parse(&[
        ("TSGO__ENABLED", "false"),
        ("TSGO__MEMORY_BYTES", "1073741824"),
        ("TSGO__TIMEOUT", "5000"),
        ("TSGO__CACHE_CAPACITY", "16"),
    ]);

    assert!(!config.tsgo.enabled);
    assert_eq!(config.tsgo.memory_bytes, 1024 * 1024 * 1024);
    assert_eq!(config.tsgo.timeout, Duration::from_millis(5_000));
    assert_eq!(config.tsgo.cache_capacity, 16);
}

#[test]
fn a_partial_tsgo_section_keeps_the_other_defaults() {
    let config = parse(&[("TSGO__ENABLED", "false")]);

    assert!(!config.tsgo.enabled);
    assert_eq!(config.tsgo.timeout, Duration::from_secs(30));
}

#[test]
fn decision_log_is_off_by_default() {
    let config = parse(&[]);

    assert!(config.decision_log.url.is_none());
    assert!(config.decision_log.token.is_none());
    assert_eq!(config.decision_log.batch_size, 100);
}

#[test]
fn decision_log_reads_the_documented_env_vars() {
    let config = parse(&[
        (
            "DECISION_LOG__URL",
            "https://studio.example/api/v1/decision-log/records",
        ),
        ("DECISION_LOG__TOKEN", "dnk_log_secret"),
        ("DECISION_LOG__BATCH_SIZE", "20"),
        ("DECISION_LOG__FLUSH_INTERVAL", "250"),
        ("DECISION_LOG__QUEUE_CAPACITY", "500"),
    ]);

    let log = config.decision_log;
    assert_eq!(
        log.url.as_deref(),
        Some("https://studio.example/api/v1/decision-log/records")
    );
    assert_eq!(log.token.as_deref(), Some("dnk_log_secret"));
    assert_eq!(log.batch_size, 20);
    assert_eq!(log.flush_interval, Duration::from_millis(250));
    assert_eq!(log.queue_capacity, 500);
    assert!(!format!("{log:?}").contains("dnk_log_secret"));
}
