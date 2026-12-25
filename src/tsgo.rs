use crate::config::TsgoConfig;
use dashmap::DashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Mutex, OnceLock};
use tsgo_wasm::{ApiSession, TypeScript, TypeScriptConfig};

static TSGO_CWASM: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/tsgo.cwasm.zst"));

pub fn typescript(config: &TsgoConfig) -> anyhow::Result<TypeScript> {
    let engine = TypeScriptConfig {
        memory_limit: Some(config.memory_bytes),
        ..Default::default()
    };

    unsafe { engine.from_cwasm(TSGO_CWASM) }
}

const PROBE: &str = "__zen_probe.ts";

const TSCONFIG: &str = r#"{
  "compilerOptions": {
    "noEmit": true,
    "strict": true,
    "noImplicitAny": false,
    "noErrorTruncation": true,
    "target": "esnext",
    "module": "esnext",
    "moduleResolution": "bundler",
    "lib": ["esnext"],
    "skipLibCheck": true
  }
}"#;

/// Walks unions, objects and arrays so the probe prints a structural type
/// instead of whatever alias the source happened to name.
const TYPE_EXPANDER: &str = r#"type __grNul<T> = Extract<T, null | undefined>;
type __grVal<T> = Exclude<T, null | undefined>;
type __grExpand<T> = [__grVal<T>] extends [string] ? { [K in __grVal<T>]: `${K}` }[__grVal<T>] | __grNul<T>
  : [__grVal<T>] extends [number] ? { [K in __grVal<T>]: K }[__grVal<T>] | __grNul<T>
  : T extends Date ? Date
  : T extends Array<infer U> ? Array<__grExpand<U>>
  : T extends object ? (T extends infer O ? { [K in keyof O]: __grExpand<O[K]> } : never)
  : T;"#;

struct Probe {
    text: String,
    line: usize,
}

/// Assigning the handler's return type to a `never` binding makes tsc report
/// TS2322 with the fully expanded type as its message — that message is the
/// only channel tsgo offers for reading an inferred type back out.
fn build_probe(source: &str, input_ts: &str) -> Probe {
    let source = source.replace("\r\n", "\n");

    let mut text = format!("type FunctionInput = {input_ts};\n");
    text.push_str(&source);
    if !source.ends_with('\n') {
        text.push('\n');
    }
    text.push_str("export {};\n");
    text.push_str(TYPE_EXPANDER);
    text.push('\n');
    text.push_str("declare const __fnResult: __grExpand<Awaited<ReturnType<typeof handler>>>;\n");

    let line = text.lines().count() + 1;
    text.push_str("const __zenExtract: never = __fnResult;\n");

    Probe { text, line }
}

fn extract_probe_type(message: &str) -> Option<String> {
    let rest = message.strip_prefix("Type '")?;
    let end = rest.find("' is not assignable to type 'never'")?;
    let extracted = &rest[..end];

    if extracted.is_empty() || extracted == "any" || extracted.contains("...") {
        return None;
    }

    Some(extracted.to_string())
}

fn cache_key(source: &str, input_ts: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    source.hash(&mut hasher);
    input_ts.hash(&mut hasher);
    hasher.finish()
}

pub struct TsgoAnalyzer {
    typescript: TypeScript,
    session: Mutex<Option<ApiSession>>,
    resolved: DashMap<u64, Option<Arc<str>>>,
    config: TsgoConfig,
}

impl TsgoAnalyzer {
    pub fn new(config: TsgoConfig) -> anyhow::Result<Self> {
        Ok(Self {
            typescript: typescript(&config)?,
            session: Mutex::new(None),
            resolved: DashMap::new(),
            config,
        })
    }

    /// Resolves the TypeScript return type of `handler` in `source` when
    /// called with `input_ts`. `None` means the type is unusable (`any`,
    /// truncated) or tsgo could not produce one — both are cached, so a
    /// pathological function is probed once per process, not once per rule.
    pub fn resolve(&self, source: &str, input_ts: &str) -> Option<Arc<str>> {
        let key = cache_key(source, input_ts);
        if let Some(hit) = self.resolved.get(&key) {
            return hit.clone();
        }

        let resolved = match self.probe(source, input_ts) {
            Ok(resolved) => resolved,
            Err(error) => {
                tracing::warn!(error = %error, "tsgo probe failed; function type stays unresolved");
                None
            }
        };

        if self.resolved.len() >= self.config.cache_capacity {
            self.resolved.clear();
        }
        self.resolved.insert(key, resolved.clone());
        resolved
    }

    fn probe(&self, source: &str, input_ts: &str) -> anyhow::Result<Option<Arc<str>>> {
        let probe = build_probe(source, input_ts);

        let diagnostics = self.with_session(|session| {
            session.update_file(PROBE, &probe.text)?;
            session.diagnostics_for(PROBE)
        })?;

        let extracted = diagnostics.iter().find_map(|diagnostic| {
            let on_probe_line = diagnostic
                .range
                .is_some_and(|range| range.start.line as usize == probe.line);

            (diagnostic.code == 2322 && on_probe_line)
                .then(|| extract_probe_type(&diagnostic.text))
                .flatten()
        });

        if extracted.is_none()
            && let Some(first) = diagnostics.iter().find(|d| d.is_error())
        {
            tracing::debug!(code = first.code, message = %first.text, "tsgo function diagnostic");
        }

        Ok(extracted.map(Arc::from))
    }

    /// A trapped or timed-out guest leaves the session unusable, so a failed
    /// call drops it and the next one boots a fresh guest rather than
    /// returning the same error forever.
    fn with_session<T>(
        &self,
        run: impl FnOnce(&mut ApiSession) -> anyhow::Result<T>,
    ) -> anyhow::Result<T> {
        let mut slot = self
            .session
            .lock()
            .map_err(|_| anyhow::anyhow!("tsgo session mutex poisoned"))?;

        if slot.is_none() {
            *slot = Some(self.typescript.api_session(
                &[("tsconfig.json", TSCONFIG), (PROBE, "export {};\n")],
                self.config.timeout,
            )?);
        }

        let session = slot.as_mut().expect("session created above");
        match run(session) {
            Ok(value) => Ok(value),
            Err(error) => {
                *slot = None;
                Err(error)
            }
        }
    }
}

static ANALYZER: OnceLock<Option<Arc<TsgoAnalyzer>>> = OnceLock::new();

/// Installs the process-wide analyzer. Deserializing the precompiled module
/// costs ~1s, so this runs at startup rather than on the first request.
pub fn init(config: &TsgoConfig) {
    ANALYZER.get_or_init(|| {
        if !config.enabled {
            tracing::info!("tsgo disabled; function node types stay unresolved");
            return None;
        }

        match TsgoAnalyzer::new(config.clone()) {
            Ok(analyzer) => {
                tracing::info!("Loaded precompiled tsgo module");
                Some(Arc::new(analyzer))
            }
            Err(error) => {
                tracing::error!(error = ?error, "Failed to load tsgo; schemas fall back to declared");
                None
            }
        }
    });
}

pub fn analyzer() -> Option<Arc<TsgoAnalyzer>> {
    ANALYZER.get().cloned().flatten()
}

#[cfg(test)]
mod tests;
