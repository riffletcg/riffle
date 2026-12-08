//! The areas a piece of work touched, and how busy each role's pool of connections is, both
//! read from the event the kernel's `Database` writes each time a pool is used.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, PoisonError};

use opentelemetry::KeyValue;
use opentelemetry::metrics::Histogram;
use riffle_service_kernel::db::USED;
use tracing::field::{Field, Visit};
use tracing::{Event, Instrument, Level, Span, Subscriber};
use tracing_subscriber::filter::Targets;
use tracing_subscriber::layer::{Context, Layer};

/// The field a traced span names its areas in, which it declares empty.
pub(crate) const AREAS: &str = "riffle.areas";

/// The prefix of every role's name, which is left off the area it names.
const ROLE_PREFIX: &str = "riffle_";

tokio::task_local! {
    static TOUCHED: Arc<Mutex<BTreeSet<String>>>;
}

/// Run `work` inside `span`, then name on the span, in its field `riffle.areas`, every area
/// whose database the work used, separated by commas. A role that is not an area's, such as
/// the relay's, is named as its role is.
pub async fn traced<W: Future>(span: Span, work: W) -> W::Output {
    let touched = Arc::new(Mutex::new(BTreeSet::new()));
    let output = TOUCHED
        .scope(touched.clone(), work)
        .instrument(span.clone())
        .await;
    let areas = touched.lock().unwrap_or_else(PoisonError::into_inner);
    span.record(AREAS, areas.iter().cloned().collect::<Vec<_>>().join(","));
    output
}

/// The layer that reads each use of a pool.
pub(crate) fn layer<S>() -> impl Layer<S>
where
    S: Subscriber + for<'span> tracing_subscriber::registry::LookupSpan<'span>,
{
    let meter = opentelemetry::global::meter(crate::SERVICE);
    let busy = meter
        .f64_histogram("riffle.database.pool.busy")
        .with_unit("1")
        .with_description(
            "The share of a role's connections in use when one more is asked for. A reading \
             above 0.999 means the pool was full and the caller waited.",
        )
        .with_boundaries(vec![0.25, 0.5, 0.75, 0.999])
        .build();
    let only_uses: Targets = Targets::new().with_target(USED, Level::TRACE);
    Databases { busy }.with_filter(only_uses)
}

/// Names the area of each pool used in the work being traced, and measures the pool.
struct Databases {
    busy: Histogram<f64>,
}

impl<S: Subscriber> Layer<S> for Databases {
    fn on_event(&self, event: &Event<'_>, _: Context<'_, S>) {
        let mut used = Used::default();
        event.record(&mut used);
        if let Some(role) = used.role {
            let area = role.strip_prefix(ROLE_PREFIX).unwrap_or(&role).to_owned();
            // Outside any traced work there is nothing to name the area on.
            let _ = TOUCHED.try_with(|touched| {
                touched
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(area)
            });
            if used.most > 0 {
                self.busy.record(
                    used.busy as f64 / used.most as f64,
                    &[KeyValue::new("db.client.connection.pool.name", role)],
                );
            }
        }
    }
}

/// What one use of a pool reported.
#[derive(Default)]
struct Used {
    role: Option<String>,
    busy: u64,
    most: u64,
}

impl Visit for Used {
    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "role" {
            self.role = Some(value.to_owned());
        }
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        match field.name() {
            "busy" => self.busy = value,
            "most" => self.most = value,
            _ => {}
        }
    }

    fn record_debug(&mut self, _: &Field, _: &dyn std::fmt::Debug) {}
}
