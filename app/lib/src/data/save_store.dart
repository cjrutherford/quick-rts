import 'save_store_base.dart';
import 'save_store_stub.dart'
    if (dart.library.js_interop) 'save_store_web.dart'
    if (dart.library.io) 'save_store_io.dart'
    as backend;

export 'save_store_base.dart';

/// The platform's default save store (localStorage on web, per-user file on
/// desktop, memory elsewhere).
SaveStore createSaveStore() => backend.createPlatformSaveStore();

/// Hands [json] to the user as a file: a browser download on web, a file in the
/// Downloads folder on desktop. Returns where it went, or null on failure.
Future<String?> exportSaveFile(String json) => backend.exportSaveFile(json);
