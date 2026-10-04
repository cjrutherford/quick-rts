//! Engine diagnostics: a structured, drained event log.
//!
//! Slice 7 asked for failures to be *typed and logged, not swallowed*. The
//! problem with `eprintln!` for that is that the Dart side never sees it: the
//! log lands on a terminal the player does not have, so from inside the app a
//! swallowed failure and a crash are the same event.
//!
//! So events are recorded here, kept in a bounded ring, and drained as JSON by
//! whichever frontend is driving the engine. Dart routes them into the studio
//! log, which is the one log surface a player can actually open.
//!
//! Two things this deliberately does not do:
//!
//! * It does not allocate on the hot path when nothing is wrong. Recording is
//!   a lock, a push, and a pop. A frame that succeeds costs one uncontended
//!   mutex and nothing else.
//! * It does not keep unbounded history. A ring that grows forever turns a
//!   diagnostics tool into the leak it was meant to catch.

use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock};

/// How serious an event is. Ordered so callers can filter with `>=`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Info,
    Warn,
    Error,
}

impl Severity {
    fn as_str(self) -> &'static str {
        match self {
            Severity::Info => "info",
            Severity::Warn => "warn",
            Severity::Error => "error",
        }
    }
}

/// A single recorded event.
///
/// `kind` is a stable machine-readable slug (`"frame"`, `"io"`, `"mission"`)
/// so a frontend can filter or colour by category, and `message` stays
/// human-readable.
#[derive(Clone, Debug)]
pub struct EngineEvent {
    pub kind: &'static str,
    pub severity: Severity,
    pub message: String,
    /// Monotonic count of frames processed when this was recorded.
    ///
    /// Worth carrying rather than a wall-clock time: it orders events against
    /// the simulation, so a log line can be lined up with a replay even when
    /// the two run at different speeds.
    pub frame: u64,
}

/// Events retained before the oldest is dropped.
///
/// Small on purpose. This is a "what just happened" buffer, not a journal.
const CAPACITY: usize = 256;

fn buffer() -> &'static Mutex<VecDeque<EngineEvent>> {
    static BUFFER: OnceLock<Mutex<VecDeque<EngineEvent>>> = OnceLock::new();
    BUFFER.get_or_init(|| Mutex::new(VecDeque::with_capacity(CAPACITY)))
}

fn frame_counter() -> &'static std::sync::atomic::AtomicU64 {
    static COUNTER: OnceLock<std::sync::atomic::AtomicU64> = OnceLock::new();
    COUNTER.get_or_init(|| std::sync::atomic::AtomicU64::new(0))
}

/// Records the frame the engine is currently on.
///
/// Cheap enough to call once per tick; the whole point is that events carry a
/// simulation position rather than a timestamp.
pub fn set_frame(frame: u64) {
    frame_counter().store(frame, std::sync::atomic::Ordering::Relaxed);
}

/// Records an event.
///
/// Never panics. A poisoned or contended lock must not be able to turn a
/// recoverable warning into a crash, which is the opposite of what a
/// diagnostics path is for.
pub fn record(kind: &'static str, severity: Severity, message: impl Into<String>) {
    let event = EngineEvent {
        kind,
        severity,
        message: message.into(),
        frame: frame_counter().load(std::sync::atomic::Ordering::Relaxed),
    };

    if let Ok(mut buffer) = buffer().lock() {
        if buffer.len() == CAPACITY {
            buffer.pop_front();
        }
        buffer.push_back(event);
    }
}

/// Convenience wrappers, so call sites read as prose.
pub fn info(kind: &'static str, message: impl Into<String>) {
    record(kind, Severity::Info, message);
}

pub fn warn(kind: &'static str, message: impl Into<String>) {
    record(kind, Severity::Warn, message);
}

pub fn error(kind: &'static str, message: impl Into<String>) {
    record(kind, Severity::Error, message);
}

/// Returns and clears the pending events, oldest first.
///
/// Draining rather than snapshotting means the frontend cannot poll the same
/// warning forever, and means an event that nobody collected does not sit in
/// the buffer waiting to be read by a later, unrelated session.
pub fn drain() -> Vec<EngineEvent> {
    match buffer().lock() {
        Ok(mut buffer) => buffer.drain(..).collect(),
        Err(_) => Vec::new(),
    }
}

/// Serialises pending events as a JSON array.
///
/// The frontend cannot take a Rust enum across the bridge, and both
/// frontends already parse one JSON blob per call, so this keeps the binding
/// surface identical on desktop and web. Escaping is done by hand: these are
/// error strings that routinely contain quotes and backslashes from paths and
/// OS messages, and a malformed log line is worse than no log line.
pub fn drain_json() -> String {
    let mut out = String::from("[");
    for (i, event) in drain().into_iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str("{\"kind\":\"");
        out.push_str(event.kind);
        out.push_str("\",\"severity\":\"");
        out.push_str(event.severity.as_str());
        out.push_str("\",\"frame\":");
        out.push_str(&event.frame.to_string());
        out.push_str(",\"message\":\"");
        escape_into(&event.message, &mut out);
        out.push_str("\"}");
    }
    out.push(']');
    out
}

fn escape_into(value: &str, out: &mut String) {
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            // Control characters would make the JSON unparseable; escaping
            // them keeps one bad log line from discarding the whole batch.
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
}

/// Number of events currently buffered. Used by tests to prove the ring drops
/// the oldest entries instead of growing without bound.
pub fn buffered() -> usize {
    buffer().lock().map(|b| b.len()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Mutex as StdMutex, MutexGuard, OnceLock};

    fn serial() -> MutexGuard<'static, ()> {
        static LOCK: OnceLock<StdMutex<()>> = OnceLock::new();
        LOCK.get_or_init(|| StdMutex::new(()))
            .lock()
            // A test that panicked while holding this must not cascade into
            // every other test in the module.
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The buffer is process-global, so these tests take a lock and drain it
    /// rather than assuming a clean slate.
    ///
    /// The lock is not optional. Rust runs tests on parallel threads inside one
    /// process, so without it two tests interleave their `record` and `drain`
    /// calls and both fail -- intermittently, and only under load. A flaky test
    /// in a diagnostics module is worse than no test, because the next person
    /// to see it red learns to ignore it.
    fn reset() -> MutexGuard<'static, ()> {
        let guard = serial();
        let _ = drain();
        set_frame(0);
        guard
    }

    #[test]
    fn events_are_drained_in_order_and_only_once() {
        let _guard = reset();
        info("frame", "first");
        warn("io", "second");
        error("frame", "third");

        let json = drain_json();
        assert_eq!(
            json,
            r#"[{"kind":"frame","severity":"info","frame":0,"message":"first"},{"kind":"io","severity":"warn","frame":0,"message":"second"},{"kind":"frame","severity":"error","frame":0,"message":"third"}]"#
        );

        // Draining twice must not replay: an uncollected event should not
        // surface in a later session.
        assert_eq!(drain_json(), "[]");
    }

    #[test]
    fn awkward_messages_stay_valid_json() {
        let _guard = reset();
        // Real error strings contain quotes, paths and newlines. A log line
        // that fails to parse takes the whole batch with it.
        error("io", r#"could not write "C:\maps\a.rtsmap": disk full"#);
        error("io", "line one\nline two\ttabbed");

        let json = drain_json();
        assert!(json.contains(r#"could not write \"C:\\maps\\a.rtsmap\": disk full"#));
        assert!(json.contains(r"line one\nline two\ttabbed"));
    }

    #[test]
    fn the_ring_drops_the_oldest_instead_of_growing() {
        let _guard = reset();
        for i in 0..(CAPACITY + 40) {
            info("frame", format!("event {i}"));
        }
        assert_eq!(buffered(), CAPACITY);

        let json = drain_json();
        // The oldest are gone, the newest survived.
        assert!(!json.contains("event 0"));
        assert!(json.contains(&format!("event {}", CAPACITY + 39)));
    }

    #[test]
    fn events_carry_the_simulation_frame() {
        let _guard = reset();
        set_frame(4242);
        info("frame", "positioned in the simulation");
        assert!(drain_json().contains("\"frame\":4242"));
    }

    #[test]
    fn severity_orders_info_below_warn_below_error() {
        assert!(Severity::Info < Severity::Warn);
        assert!(Severity::Warn < Severity::Error);
    }
}
