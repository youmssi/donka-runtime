use anyhow::Context;
use opentelemetry::global;
use opentelemetry::trace::TracerProvider;
use opentelemetry_appender_tracing::layer::OpenTelemetryTracingBridge;
use opentelemetry_otlp::{LogExporter, MetricExporter};
use opentelemetry_sdk::Resource;
use opentelemetry_sdk::logs::SdkLoggerProvider;
use opentelemetry_sdk::metrics::SdkMeterProvider;
use opentelemetry_sdk::trace::SdkTracerProvider;
use std::sync::OnceLock;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{EnvFilter, Layer};

fn get_resource() -> Resource {
    static RESOURCE: OnceLock<Resource> = OnceLock::new();
    RESOURCE
        .get_or_init(|| {
            Resource::builder()
                .with_service_name(env!("CARGO_PKG_NAME"))
                .build()
        })
        .clone()
}

fn tracer() -> anyhow::Result<SdkTracerProvider> {
    let exporter = opentelemetry_otlp::SpanExporter::builder()
        .with_tonic()
        .build()
        .context("Failed to create span exporter")?;

    Ok(SdkTracerProvider::builder()
        .with_resource(get_resource())
        .with_batch_exporter(exporter)
        .build())
}

fn logger() -> anyhow::Result<SdkLoggerProvider> {
    let exporter = LogExporter::builder()
        .with_tonic()
        .build()
        .context("Failed to create log exporter")?;

    Ok(SdkLoggerProvider::builder()
        .with_resource(get_resource())
        .with_batch_exporter(exporter)
        .build())
}

fn metrics() -> anyhow::Result<SdkMeterProvider> {
    let exporter = MetricExporter::builder()
        .with_tonic()
        .build()
        .expect("Failed to create metric exporter");

    Ok(SdkMeterProvider::builder()
        .with_periodic_exporter(exporter)
        .with_resource(get_resource())
        .build())
}

fn default_filter() -> EnvFilter {
    EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"))
}

/// The log lines (DNK-116): one JSON object per line, with `timestamp`, `level` and the event's
/// fields at the top level, and the request's span (its `requestId`) under `span` when
/// `with_span`. Written to `writer`: standard output in the service, a buffer in tests.
pub fn json_layer<S, W>(writer: W, with_span: bool) -> impl Layer<S>
where
    S: tracing::Subscriber + for<'a> tracing_subscriber::registry::LookupSpan<'a>,
    W: for<'w> tracing_subscriber::fmt::MakeWriter<'w> + Send + Sync + 'static,
{
    tracing_subscriber::fmt::layer()
        .json()
        .flatten_event(true)
        .with_timer(tracing_subscriber::fmt::time::UtcTime::rfc_3339())
        .fmt_fields(tracing_subscriber::fmt::format::JsonFields::new())
        .with_file(true)
        .with_line_number(true)
        .with_level(true)
        .with_current_span(with_span)
        .with_span_list(false)
        .with_target(false)
        .with_writer(writer)
}

/// Keeps the log writer's thread alive: dropping it writes out the lines still buffered, so the
/// service holds it until it stops.
#[must_use = "the buffered log lines are written out when this is dropped"]
pub struct Logs {
    _guard: tracing_appender::non_blocking::WorkerGuard,
}

/// Lines waiting to be written before new ones are dropped (and counted by the writer) rather
/// than slowing the requests that log them.
const BUFFERED_LINES: usize = 128_000;

pub fn setup(otlp_enabled: bool) -> anyhow::Result<Logs> {
    let fmt_only = !otlp_enabled;

    // Each request writes a line (DNK-116): a background thread writes them to standard output,
    // so a decision never waits on the write.
    let (writer, guard) = tracing_appender::non_blocking::NonBlockingBuilder::default()
        .lossy(true)
        .buffered_lines_limit(BUFFERED_LINES)
        .thread_name("donka-logs")
        .finish(std::io::stdout());
    let logs = Logs { _guard: guard };
    let fmt_layer = json_layer(writer, fmt_only).with_filter(default_filter());
    if !otlp_enabled {
        tracing_subscriber::registry().with(fmt_layer).init();
        return Ok(logs);
    }

    let logger_provider = logger()?;
    let metrics_provider = metrics()?;
    let tracer_provider = tracer()?;

    global::set_meter_provider(metrics_provider.clone());
    global::set_tracer_provider(tracer_provider.clone());

    let logger_layer =
        OpenTelemetryTracingBridge::new(&logger_provider).with_filter(default_filter());
    let tracer_layer =
        tracing_opentelemetry::OpenTelemetryLayer::new(tracer_provider.tracer("main"))
            .with_filter(default_filter());
    let metrics_layer =
        tracing_opentelemetry::MetricsLayer::new(metrics_provider).with_filter(default_filter());

    tracing_subscriber::registry()
        .with(fmt_layer)
        .with(logger_layer)
        .with(tracer_layer)
        .with(metrics_layer)
        .init();

    Ok(logs)
}
