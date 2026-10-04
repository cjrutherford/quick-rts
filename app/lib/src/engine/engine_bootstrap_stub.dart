/// Non-browser stub. `dart:js_interop` and `package:web` do not exist on the
/// Dart VM, so the browser binding is compiled out for desktop builds.
///
/// This is only reached if the browser bootstrap is called on a non-browser
/// target, which `main.dart` guards against with `kIsWeb`.
library;

Future<void> initWebEngine() {
  throw UnsupportedError(
    'The browser engine is only available on web. On other targets the engine '
    'is loaded through flutter_rust_bridge over FFI.',
  );
}
