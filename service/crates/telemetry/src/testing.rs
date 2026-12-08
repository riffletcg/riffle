//! Telemetry kept in memory, for a test to read what the service would have sent.

use std::collections::BTreeMap;
use std::io::Write;
use std::sync::{Arc, Mutex, PoisonError};

use opentelemetry_sdk::logs::InMemoryLogExporter;
use opentelemetry_sdk::metrics::InMemoryMetricExporter;
use opentelemetry_sdk::trace::InMemorySpanExporter;
use tracing_subscriber::fmt::MakeWriter;

use crate::Telemetry;

/// Everything telemetry handed over: spans, log lines, and measures, and the JSON log.
#[derive(Clone, Default)]
pub struct Recorded {
    spans: InMemorySpanExporter,
    metrics: InMemoryMetricExporter,
    logs: InMemoryLogExporter,
    json: Log,
}

/// A span as a test reads it, its ids as hexadecimal.
#[derive(Debug)]
pub struct Span {
    pub name: String,
    pub trace: String,
    pub parent: String,
    pub attributes: BTreeMap<String, String>,
}

impl Recorded {
    /// Telemetry that hands everything to a new record, and the record.
    pub fn start() -> (Telemetry, Self) {
        let recorded = Self::default();
        let telemetry = Telemetry::exporting(
            recorded.spans.clone(),
            recorded.metrics.clone(),
            recorded.logs.clone(),
        );
        (telemetry, recorded)
    }

    /// Where the JSON log is written.
    pub fn log(&self) -> impl for<'w> MakeWriter<'w> + Send + Sync + 'static {
        self.json.clone()
    }

    /// Every span handed over so far.
    pub fn spans(&self) -> Vec<Span> {
        self.spans
            .get_finished_spans()
            .expect("the spans can be read")
            .into_iter()
            .map(|span| Span {
                name: span.name.into_owned(),
                trace: span.span_context.trace_id().to_string(),
                parent: span.parent_span_id.to_string(),
                attributes: span
                    .attributes
                    .iter()
                    .map(|pair| (pair.key.to_string(), pair.value.to_string()))
                    .collect(),
            })
            .collect()
    }

    /// Everything handed over so far, as one text to search.
    pub fn text(&self) -> String {
        let spans = self
            .spans
            .get_finished_spans()
            .expect("the spans can be read");
        let logs = self.logs.get_emitted_logs().expect("the logs can be read");
        let metrics = self
            .metrics
            .get_finished_metrics()
            .expect("the measures can be read");
        let json = self.json.0.lock().unwrap_or_else(PoisonError::into_inner);
        format!(
            "{spans:?}\n{logs:?}\n{metrics:?}\n{}",
            String::from_utf8_lossy(&json)
        )
    }
}

/// The JSON log, in memory.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<u8>>>);

impl Write for Log {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'w> MakeWriter<'w> for Log {
    type Writer = Self;

    fn make_writer(&'w self) -> Self {
        self.clone()
    }
}
