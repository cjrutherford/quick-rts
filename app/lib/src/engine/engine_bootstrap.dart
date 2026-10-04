/// Browser engine bootstrap, selected at compile time.
///
/// `package:web` and `dart:js_interop` cannot be compiled for the Dart VM, so
/// the browser binding must not be reachable from the desktop build. `main.dart`
/// imports only this file; the concrete implementation is chosen by
/// `engine_bootstrap.dart`.
library;

export 'engine_bootstrap_stub.dart'
    if (dart.library.js_interop) 'engine_bootstrap_web.dart';
