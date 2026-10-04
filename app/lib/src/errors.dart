/// Typed failures for engine and filesystem work.
///
/// Slice 7 (D13) replaced the pattern where IO problems came back as `String?`
/// and `bool`. A nullable error string is easy to ignore: add one call site
/// that forgets the null check and the failure becomes a no-op that still
/// reports success.
///
/// These types make the failure part of the signature, so dropping it on the
/// floor is a compile error instead of a silent data loss.
library;

/// The engine produced a payload that cannot be a valid document.
///
/// This is what a serialisation failure looks like crossing the bridge. The
/// Rust side records the real reason in its diagnostics log and returns an
/// empty payload; this type stops that empty payload from being written to
/// disk as if it were a scene.
///
/// The distinction matters: "the write failed" and "the thing to write was
/// never produced" need different fixes, and a player who sees only "save
/// failed" will retry forever.
class EnginePayloadException implements Exception {
  /// Creates an exception describing an unusable engine payload.
  EnginePayloadException(this.what, {this.reason});

  /// What was being produced, e.g. `scene` or `snapshot`.
  final String what;

  /// Why it was empty, when the engine could say.
  final String? reason;

  @override
  String toString() => reason == null
      ? 'The engine produced no $what. Nothing was written.'
      : 'The engine produced no $what ($reason). Nothing was written.';
}

/// A filesystem operation failed.
class StudioIoException implements Exception {
  /// Creates an exception for a failed filesystem operation.
  StudioIoException(this.path, this.cause);

  /// The path the operation was working on.
  final String path;

  /// The underlying error, rendered as text.
  final String cause;

  @override
  String toString() => 'Could not complete IO on $path: $cause';
}

/// An operation that only makes sense on desktop failed.
///
/// The web build has no filesystem to talk to, so publishing a project there
/// fails at the capability rather than at the IO. Callers that catch this
/// should offer the desktop path instead of retrying.
class UnsupportedPlatformException implements Exception {
  /// Creates an exception for an operation the current platform cannot do.
  UnsupportedPlatformException(this.operation, this.explanation);

  /// The operation that was attempted.
  final String operation;

  /// Why it cannot work here.
  final String explanation;

  @override
  String toString() => explanation;
}
