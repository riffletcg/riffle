//! The service's traces, metrics, and logs, as OpenTelemetry (ADR 0050).
//!
//! The service always writes its log as JSON lines to standard error. When
//! `OTEL_EXPORTER_OTLP_ENDPOINT` is set, it also sends its traces, metrics, and logs over OTLP
//! (HTTP with protobuf) to the collector at that address, which on Riffle's hosts is the
//! collector on the same machine; the rest of the standard `OTEL_*` variables are honoured.
//! `RUST_LOG` chooses what is written and sent, `info` unless it says otherwise.
//!
//! One request is one trace, and the trace's id is the request's id, so that its log lines,
//! its problem documents, and its trace are all found by the id in `X-Request-Id`. The trace
//! names every area whose database the request used.
//!
//! Telemetry carries ids, never what a person wrote, their name, or their address: spans and
//! measures name routes by their template, and only spans this service names under the
//! `riffle::` target are sent, so a library's span never carries a value out.

#![forbid(unsafe_code)]

mod areas;
mod http;
mod readings;
#[cfg(feature = "testing")]
pub mod testing;

use opentelemetry::global;
use opentelemetry::trace::{SpanId, TraceId, TracerProvider};
use opentelemetry_appender_tracing::layer::OpenTelemetryTracingBridge;
use opentelemetry_otlp::{LogExporter, MetricExporter, SpanExporter};
use opentelemetry_sdk::Resource;
use opentelemetry_sdk::logs::SdkLoggerProvider;
use opentelemetry_sdk::metrics::SdkMeterProvider;
use opentelemetry_sdk::metrics::exporter::PushMetricExporter;
use opentelemetry_sdk::trace::{IdGenerator, RandomIdGenerator, Sampler, SdkTracerProvider};
use riffle_service_kernel::edge::RequestId;
use tracing::Subscriber;
use tracing::level_filters::LevelFilter;
use tracing_subscriber::filter::{EnvFilter, FilterExt, filter_fn};
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::layer::{Layer, SubscriberExt};

pub use areas::traced;
pub use http::{Requests, trace};
pub use readings::Readings;

/// The name the service's telemetry is sent under, and the scope its measures are taken in.
const SERVICE: &str = "riffle-service";

/// The variable that names the collector.
const ENDPOINT: &str = "OTEL_EXPORTER_OTLP_ENDPOINT";

/// What every span this service sends names as its target, or starts it with.
const TARGET: &str = "riffle::";

/// Libraries whose own log lines would only describe the sending of telemetry, which are never
/// sent as telemetry themselves.
const SENDERS: &[&str] = &[
    "h2",
    "hyper",
    "hyper_util",
    "opentelemetry",
    "reqwest",
    "tower",
];

/// Where the service's telemetry goes.
pub struct Telemetry {
    sent: Option<Providers>,
}

/// What collects each signal and hands it to its exporter.
struct Providers {
    traces: SdkTracerProvider,
    metrics: SdkMeterProvider,
    logs: SdkLoggerProvider,
}

impl Telemetry {
    /// Telemetry as the environment configures it: sent to the collector that
    /// `OTEL_EXPORTER_OTLP_ENDPOINT` names, or the JSON log alone when it is not set.
    pub fn from_env() -> Result<Self, String> {
        if std::env::var_os(ENDPOINT).is_none() {
            return Ok(Self::log_only());
        }
        let unbuilt = |error: opentelemetry_otlp::ExporterBuildError| {
            format!("the exporter to the collector cannot be built: {error}")
        };
        Ok(Self::exporting(
            SpanExporter::builder()
                .with_http()
                .build()
                .map_err(unbuilt)?,
            MetricExporter::builder()
                .with_http()
                .build()
                .map_err(unbuilt)?,
            LogExporter::builder()
                .with_http()
                .build()
                .map_err(unbuilt)?,
        ))
    }

    /// The JSON log, and nothing sent anywhere.
    pub fn log_only() -> Self {
        Self { sent: None }
    }

    /// Telemetry handed to the given exporters: spans and log lines in batches, and measures
    /// every minute, or as often as `OTEL_METRIC_EXPORT_INTERVAL` says.
    pub fn exporting(
        spans: impl opentelemetry_sdk::trace::SpanExporter + 'static,
        metrics: impl PushMetricExporter,
        logs: impl opentelemetry_sdk::logs::LogExporter + 'static,
    ) -> Self {
        let resource = Resource::builder()
            .with_service_name(SERVICE)
            .with_attribute(opentelemetry::KeyValue::new(
                "service.version",
                env!("CARGO_PKG_VERSION"),
            ))
            .build();
        Self {
            sent: Some(Providers {
                // Every request is traced, whatever a caller's `traceparent` says of sampling:
                // the trace is the record of a request the service answered (ADR 0050).
                traces: SdkTracerProvider::builder()
                    .with_resource(resource.clone())
                    .with_sampler(Sampler::AlwaysOn)
                    .with_id_generator(RequestIds::default())
                    .with_batch_exporter(spans)
                    .build(),
                metrics: SdkMeterProvider::builder()
                    .with_resource(resource.clone())
                    .with_periodic_exporter(metrics)
                    .build(),
                logs: SdkLoggerProvider::builder()
                    .with_resource(resource)
                    .with_batch_exporter(logs)
                    .build(),
            }),
        }
    }

    /// Make this the program's telemetry: its measures are taken with it, and every thread's
    /// spans and log lines go through it, with the JSON log on standard error.
    pub fn install(&self) -> Result<(), String> {
        self.measure();
        tracing::subscriber::set_global_default(self.subscriber(std::io::stderr))
            .map_err(|error| format!("the telemetry cannot be installed: {error}"))
    }

    /// Take the service's measures with this telemetry's meter from now on.
    pub fn measure(&self) {
        if let Some(sent) = &self.sent {
            global::set_meter_provider(sent.metrics.clone());
        }
    }

    /// What every span and log line goes through: the JSON log written to `log`, the measure
    /// of each database pool's use, and, when telemetry is sent, the traces and log lines.
    pub fn subscriber<W>(&self, log: W) -> impl Subscriber + Send + Sync + use<W>
    where
        W: for<'w> MakeWriter<'w> + Send + Sync + 'static,
    {
        let json = tracing_subscriber::fmt::layer()
            .json()
            .with_writer(log)
            .with_filter(chosen());
        let spans = self.sent.as_ref().map(|sent| {
            let ours =
                filter_fn(|metadata| !metadata.is_span() || metadata.target().starts_with(TARGET));
            tracing_opentelemetry::layer()
                .with_tracer(sent.traces.tracer(SERVICE))
                .with_filter(sendable().and(ours))
        });
        let logs = self
            .sent
            .as_ref()
            .map(|sent| OpenTelemetryTracingBridge::new(&sent.logs).with_filter(sendable()));
        tracing_subscriber::registry()
            .with(json)
            .with(spans)
            .with(logs)
            .with(areas::layer())
    }

    /// Hand every span, log line, and measure held so far to its exporter.
    pub fn flush(&self) -> Result<(), String> {
        self.each(|sent| {
            [
                ("traces", sent.traces.force_flush()),
                ("logs", sent.logs.force_flush()),
                ("metrics", sent.metrics.force_flush()),
            ]
        })
    }

    /// Hand over what is still held, and stop: the last thing the program does.
    pub fn shutdown(&self) -> Result<(), String> {
        self.each(|sent| {
            [
                ("traces", sent.traces.shutdown()),
                ("logs", sent.logs.shutdown()),
                ("metrics", sent.metrics.shutdown()),
            ]
        })
    }

    /// Do something to each signal's provider, and say which failed.
    fn each(
        &self,
        act: impl FnOnce(&Providers) -> [(&'static str, opentelemetry_sdk::error::OTelSdkResult); 3],
    ) -> Result<(), String> {
        let Some(sent) = &self.sent else {
            return Ok(());
        };
        let failed: Vec<String> = act(sent)
            .into_iter()
            .filter_map(|(signal, done)| done.err().map(|error| format!("{signal}: {error}")))
            .collect();
        if failed.is_empty() {
            Ok(())
        } else {
            Err(format!(
                "telemetry was not handed over: {}",
                failed.join("; ")
            ))
        }
    }
}

/// What `RUST_LOG` chooses, or everything at `info` and above.
fn chosen() -> EnvFilter {
    EnvFilter::builder()
        .with_default_directive(LevelFilter::INFO.into())
        .from_env_lossy()
}

/// What is chosen, less what the sending of telemetry itself logs.
fn sendable() -> EnvFilter {
    SENDERS.iter().fold(chosen(), |filter, sender| {
        filter.add_directive(
            format!("{sender}=off")
                .parse()
                .expect("a directive that turns a target off is well formed"),
        )
    })
}

/// Gives the trace a request starts the request's own id, so its log lines, its problem
/// documents, and its trace are found by one id. Everything else is given random ids.
#[derive(Debug, Default)]
struct RequestIds(RandomIdGenerator);

impl IdGenerator for RequestIds {
    fn new_trace_id(&self) -> TraceId {
        RequestId::current()
            .and_then(|id| TraceId::from_hex(id.as_str()).ok())
            .unwrap_or_else(|| self.0.new_trace_id())
    }

    fn new_span_id(&self) -> SpanId {
        self.0.new_span_id()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use opentelemetry_sdk::error::OTelSdkResult;
    use opentelemetry_sdk::logs::InMemoryLogExporter;
    use opentelemetry_sdk::metrics::InMemoryMetricExporter;
    use opentelemetry_sdk::trace::SpanData;

    use super::*;

    /// Keeps the names of the spans it is handed, through shutdown too.
    #[derive(Clone, Debug, Default)]
    struct Kept(Arc<Mutex<Vec<String>>>);

    impl opentelemetry_sdk::trace::SpanExporter for Kept {
        async fn export(&self, batch: Vec<SpanData>) -> OTelSdkResult {
            let names = batch.into_iter().map(|span| span.name.into_owned());
            self.0.lock().unwrap().extend(names);
            Ok(())
        }
    }

    #[test]
    fn shutting_down_hands_over_what_is_still_held() {
        let kept = Kept::default();
        let telemetry = Telemetry::exporting(
            kept.clone(),
            InMemoryMetricExporter::default(),
            InMemoryLogExporter::default(),
        );
        tracing::subscriber::with_default(telemetry.subscriber(std::io::sink), || {
            tracing::info_span!(target: "riffle::test", "held").in_scope(|| {});
            tracing::info_span!(target: "a_library", "unsent").in_scope(|| {});
        });
        assert!(
            kept.0.lock().unwrap().is_empty(),
            "a batch waits to be sent"
        );

        telemetry.shutdown().unwrap();
        assert_eq!(*kept.0.lock().unwrap(), ["held"]);
    }
}
