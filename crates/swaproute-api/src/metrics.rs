//! In-process counters and Prometheus text exposition.
//!
//! Holds the runtime metrics for the api crate in a single
//! [`Metrics`] struct whose fields are `AtomicU64`s.  Interior
//! mutability via atomics lets every handler bump counters through
//! a shared `&'static AppContext` without introducing `mut`, `Arc`,
//! or `Mutex` anywhere in the call graph.
//!
//! The rendered output conforms to the Prometheus text exposition
//! format v0.0.4, which `/metrics` scrapers accept directly.  We
//! intentionally do not pull in the `metrics` or `prometheus`
//! crates: both rely on `dyn` global recorders and thread-local
//! glue that conflict with the workspace's no-`dyn`, no-`Arc`
//! style.  A handful of counters is cheap to render by hand.

use std::sync::atomic::{AtomicU64, Ordering};

/// Runtime metrics shared across handlers.
///
/// All fields are private; mutation happens only through the
/// `record_*` methods and reads through [`Metrics::render`].
pub struct Metrics {
    quote_requests: AtomicU64,
    quote_errors: AtomicU64,
    ws_sessions: AtomicU64,
    ws_frames: AtomicU64,
}

impl Metrics {
    /// Constructs a fresh metrics block with every counter at zero.
    #[must_use]
    pub fn new() -> Self {
        Self {
            quote_requests: AtomicU64::new(0),
            quote_errors: AtomicU64::new(0),
            ws_sessions: AtomicU64::new(0),
            ws_frames: AtomicU64::new(0),
        }
    }

    /// Records a successful `POST /quote` invocation.
    pub fn record_quote_success(&self) {
        self.quote_requests.fetch_add(1, Ordering::Relaxed);
    }

    /// Records a `POST /quote` invocation that failed to resolve.
    ///
    /// Errors also count toward `quote_requests` so a scraper
    /// can compute an error rate as `errors / requests`.
    pub fn record_quote_error(&self) {
        self.quote_requests.fetch_add(1, Ordering::Relaxed);
        self.quote_errors.fetch_add(1, Ordering::Relaxed);
    }

    /// Records the start of a WebSocket quote session.
    pub fn record_ws_session(&self) {
        self.ws_sessions.fetch_add(1, Ordering::Relaxed);
    }

    /// Records one quote frame written to a WebSocket client.
    pub fn record_ws_frame(&self) {
        self.ws_frames.fetch_add(1, Ordering::Relaxed);
    }

    /// Renders the metrics block as a Prometheus text exposition.
    ///
    /// The output is deterministic across calls for the same state
    /// and ends with a trailing newline, which many scrapers
    /// implicitly expect.
    #[must_use]
    pub fn render(&self) -> String {
        let lines = [
            Line::counter(
                "swaproute_quote_requests_total",
                "Total number of POST /quote invocations (success or error).",
                self.quote_requests.load(Ordering::Relaxed),
            ),
            Line::counter(
                "swaproute_quote_errors_total",
                "POST /quote invocations that failed to resolve a route.",
                self.quote_errors.load(Ordering::Relaxed),
            ),
            Line::counter(
                "swaproute_ws_sessions_total",
                "WebSocket quote sessions that progressed past the handshake.",
                self.ws_sessions.load(Ordering::Relaxed),
            ),
            Line::counter(
                "swaproute_ws_frames_total",
                "Quote frames successfully sent over the WebSocket stream.",
                self.ws_frames.load(Ordering::Relaxed),
            ),
        ];
        lines.iter().map(Line::format).collect::<String>()
    }
}

impl Default for Metrics {
    fn default() -> Self {
        Self::new()
    }
}

/// A single `HELP`/`TYPE`/value triple in the exposition format.
struct Line {
    name: &'static str,
    help: &'static str,
    kind: &'static str,
    value: u64,
}

impl Line {
    fn counter(name: &'static str, help: &'static str, value: u64) -> Self {
        Self { name, help, kind: "counter", value }
    }

    fn format(&self) -> String {
        format!(
            "# HELP {name} {help}\n# TYPE {name} {kind}\n{name} {value}\n",
            name = self.name,
            help = self.help,
            kind = self.kind,
            value = self.value,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_metrics_report_zeroes() {
        let rendered = Metrics::new().render();
        assert!(rendered.contains("swaproute_quote_requests_total 0"));
        assert!(rendered.contains("swaproute_quote_errors_total 0"));
        assert!(rendered.contains("swaproute_ws_sessions_total 0"));
        assert!(rendered.contains("swaproute_ws_frames_total 0"));
    }

    #[test]
    fn quote_error_counts_both_request_and_error() {
        let metrics = Metrics::new();
        metrics.record_quote_error();
        let rendered = metrics.render();
        assert!(rendered.contains("swaproute_quote_requests_total 1"));
        assert!(rendered.contains("swaproute_quote_errors_total 1"));
    }

    #[test]
    fn quote_success_does_not_touch_error_counter() {
        let metrics = Metrics::new();
        metrics.record_quote_success();
        metrics.record_quote_success();
        metrics.record_quote_success();
        let rendered = metrics.render();
        assert!(rendered.contains("swaproute_quote_requests_total 3"));
        assert!(rendered.contains("swaproute_quote_errors_total 0"));
    }

    #[test]
    fn ws_counters_are_independent() {
        let metrics = Metrics::new();
        metrics.record_ws_session();
        (0..5).for_each(|_| metrics.record_ws_frame());
        let rendered = metrics.render();
        assert!(rendered.contains("swaproute_ws_sessions_total 1"));
        assert!(rendered.contains("swaproute_ws_frames_total 5"));
    }

    #[test]
    fn rendered_output_has_help_and_type_lines() {
        let rendered = Metrics::new().render();
        assert!(rendered.contains("# HELP swaproute_quote_requests_total"));
        assert!(rendered.contains("# TYPE swaproute_quote_requests_total counter"));
    }

    #[test]
    fn rendered_output_ends_with_newline() {
        let rendered = Metrics::new().render();
        assert!(rendered.ends_with('\n'));
    }
}
