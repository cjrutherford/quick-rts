/// Browser engine bootstrap: loads the wasm-bindgen facade and hands it to FRB
/// as the API implementation.
library;

import 'package:flutter/foundation.dart' show debugPrint, kIsWeb;

import '../rust/bridge.dart/frb_generated.dart';
import 'web_engine_web.dart';

/// Loads the browser engine and injects it as the [RustLib] API implementation.
///
/// This uses `RustLib.initMock`, which despite the name is simply FRB's
/// dependency-injection point for supplying an API implementation without its
/// external library. No FRB transport is involved on this path: the engine is the
/// same Rust code the desktop build links, reached through wasm-bindgen exports
/// instead of FFI.
///
/// Safe to call on any target; it is a no-op outside the browser.
Future<void> initWebEngine() async {
  if (!kIsWeb) return;

  final api = await WebEngineApi.load();
  RustLib.initMock(api: api);
  debugPrint('Browser engine initialised via the wasm-bindgen facade.');
}
