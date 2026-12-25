/// Non-browser stub. `dart:js_interop` and `package:web` do not exist on the
/// Dart VM, so the browser binding is compiled out for desktop builds.
///
/// This is only reached if the browser bootstrap is called on a non-browser
/// target, which `main.dart` guards against with `kIsWeb`.
library;

import 'dart:typed_data';

import '../rust/bridge.dart/api.dart' show UnitBridge;
import 'webgpu_support.dart';

Future<void> initWebEngine() {
  throw UnsupportedError(
    'The browser engine is only available on web. On other targets the engine '
    'is loaded through flutter_rust_bridge over FFI.',
  );
}

/// Nothing to probe off the browser: the desktop build goes straight to wgpu on
/// Vulkan, so there is no `navigator.gpu` in the picture and no walkthrough to
/// offer.
Future<WebgpuSupport> probeWebgpuSupport({
  Duration timeout = const Duration(seconds: 5),
}) async => WebgpuSupport.notApplicable;

/// Browser-only visual sampling, outside the generated native bridge.
Future<Uint8List>? renderWebFrame(double phase, int margin) => null;

bool get hasGameSurface => false;
List<UnitBridge> presentGameFrame(double phase) => throw UnsupportedError('Browser only');
