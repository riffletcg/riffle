//! The measures the service reads on a schedule, rather than counts as things happen.

use opentelemetry::KeyValue;
use opentelemetry::metrics::{Counter, Gauge};

/// How long the oldest undelivered event and the oldest text waiting for review have waited,
/// and how each sweep ended.
pub struct Readings {
    outbox: Gauge<f64>,
    queue: Gauge<f64>,
    sweeps: Counter<u64>,
}

impl Default for Readings {
    fn default() -> Self {
        let meter = opentelemetry::global::meter(crate::SERVICE);
        Self {
            outbox: meter
                .f64_gauge("riffle.outbox.oldest_age")
                .with_unit("s")
                .with_description(
                    "How long the oldest event not yet delivered has waited; 0 when none waits.",
                )
                .build(),
            queue: meter
                .f64_gauge("riffle.moderation.queue.oldest_age")
                .with_unit("s")
                .with_description(
                    "How long the oldest text waiting for a person's review has waited; 0 when \
                     none waits. Its objective is seven days.",
                )
                .build(),
            sweeps: meter
                .u64_counter("riffle.sweeps")
                .with_description("Sweeps of what has expired, by whether they succeeded.")
                .build(),
        }
    }
}

impl Readings {
    /// Read how long the oldest event not yet delivered has waited.
    pub fn outbox_waited(&self, waited: Option<time::Duration>) {
        self.outbox.record(seconds(waited), &[]);
    }

    /// Read how long the oldest text waiting for review has waited.
    pub fn queue_waited(&self, waited: Option<time::Duration>) {
        self.queue.record(seconds(waited), &[]);
    }

    /// Count a sweep.
    pub fn swept(&self, succeeded: bool) {
        let outcome = if succeeded { "succeeded" } else { "failed" };
        self.sweeps
            .add(1, &[KeyValue::new("riffle.outcome", outcome)]);
    }
}

/// A wait in seconds, nothing waiting being none.
fn seconds(waited: Option<time::Duration>) -> f64 {
    waited.map_or(0.0, |waited| waited.as_seconds_f64().max(0.0))
}
