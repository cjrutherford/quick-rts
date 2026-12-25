/// Browser engine bootstrap: loads the wasm-bindgen facade and hands it to FRB
/// as the API implementation.
library;

import 'dart:typed_data';

import 'package:flutter/foundation.dart' show debugPrint, kIsWeb;

import '../rust/bridge.dart/frb_generated.dart';
import 'web_engine_web.dart';
import '../rust/bridge.dart/api.dart' show UnitBridge;
import 'webgpu_support.dart';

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
  _api = api;
  debugPrint('Browser engine initialised via the wasm-bindgen facade.');
}

/// The loaded facade, kept so the WebGPU probe can reach the wasm-bindgen
/// exports.
///
/// The probe has to go through this rather than the generated FRB bindings:
/// `web_api.rs` is the hand-written facade, not the FRB surface, so codegen
/// never sees it. `web_engine_web.dart` reaches the same exports by dynamic
/// call, and `rendererStatus` has always been read that way.
WebEngineApi? _api;

/// Ask the browser whether it can give us a GPU, and wait for the answer.
///
/// Polls the stored result rather than awaiting the engine's promise: the probe
/// runs in Rust, and one synchronous read per tick is less JS interop than
/// awaiting across the boundary. Bounded, because a browser that never answers
/// must not hang startup -- an unanswered probe leaves the support unknown and
/// the UI keeps waiting rather than accusing the browser.
Future<WebgpuSupport> probeWebgpuSupport({
  Duration timeout = const Duration(seconds: 5),
}) async {
  final api = _api;
  if (api == null) return WebgpuSupport.unknown;
  api.startWebgpuProbe();
  final deadline = DateTime.now().add(timeout);
  while (DateTime.now().isBefore(deadline)) {
    final support = api.webgpuSupport;
    if (support.probed) return support;
    await Future<void>.delayed(const Duration(milliseconds: 100));
  }
  return WebgpuSupport.unknown;
}

/// Browser-only visual sampling, outside the generated native bridge.
Future<Uint8List>? renderWebFrame(double phase, int margin) =>
    _api?.renderAtPhase(phase, margin: margin);

bool get hasGameSurface => _api?.directSurface ?? false;
List<UnitBridge> presentGameFrame(double phase) => _api!.present(phase);
