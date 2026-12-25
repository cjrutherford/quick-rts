import 'dart:js_interop';
import 'dart:js_interop_unsafe';
import 'dart:convert';
import 'dart:typed_data';
import 'dart:ui_web' as ui_web;

import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart';
import 'package:web/web.dart' as web;

import '../rust/bridge.dart/api.dart';
import '../rust/bridge.dart/frb_generated.dart';
import 'webgpu_support.dart';

/// Global that receives the engine exports, and the global carrying the
/// bootstrap promise that resolves once they exist.
const String _exportsGlobal = '__quickRtsEngine';

/// Browser-side engine binding.
///
/// Implements the same [RustLibApi] contract as the FFI bridge, so
/// `main.dart` needs no target-specific branching and the simulation has
/// exactly one implementation. Backed by `native/src/web_api.rs`.
///
/// This is wired in through `RustLib.initMock`, which despite the name is
/// simply FRB's dependency-injection point for supplying an API
/// implementation without its external library. No FRB transport is involved on
/// this path.
class WebEngineApi implements RustLibApi {
  WebEngineApi(this._exports);

  final JSObject _exports;

  /// Loads the engine module and returns a ready binding.
  ///
  /// Polls for the exports the bootstrap script publishes, so a missing or
  /// broken module surfaces as a specific diagnosis rather than a blank page.
  static Future<WebEngineApi> load({
    String prefix = 'pkg/',
    Duration timeout = const Duration(seconds: 30),
  }) async {
    final exports = await _waitForExports(prefix, timeout);

    final api = WebEngineApi(exports);
    // Installs the Rust panic hook so a trap in the browser produces a readable
    // message instead of an anonymous "Error".
    api._call<JSAny?>('initApp');
    return api;
  }

  static Future<JSObject> _waitForExports(String prefix, Duration timeout) async {
    // Relative specifiers do not resolve reliably inside an inline module
    // script, so the module URL is resolved against the document base here.
    final moduleUrl = Uri.parse(
      web.document.baseURI,
    ).resolve('$prefix$moduleStem.js').toString();

    final bootstrap = web.HTMLScriptElement()
      ..type = 'module'
      // wasm-bindgen's `--target web` output exports an async init function as
      // the module default; the wasm instance does not exist until it has been
      // awaited. Spreading into a plain object afterwards, because module
      // namespace objects are exotic and are not reliably property-accessible
      // across engines.
      ..text =
          "import('$moduleUrl').then(async (m) => {"
          ' if (typeof m.default === "function") await m.default();'
          ' window.$_exportsGlobal = { ...m }; });';
    web.document.head!.append(bootstrap);

    final deadline = DateTime.now().add(timeout);
    while (DateTime.now().isBefore(deadline)) {
      final exports = web.window.getProperty<JSAny?>(_exportsGlobal.toJS);
      if (exports.isA<JSObject>()) {
        return exports as JSObject;
      }
      await Future<void>.delayed(const Duration(milliseconds: 25));
    }

    throw StateError(
      'Engine module $moduleUrl did not publish $_exportsGlobal '
      'within ${timeout.inSeconds}s. The web build requires '
      '`wasm-pack build --target web --release --no-default-features`, with '
      'pkg/native.js and pkg/native_bg.wasm deployed and the wasm served with '
      'an application/wasm MIME type.',
    );
  }

  /// Stem of the generated wasm module. Must match `native/pkg`.
  static const String moduleStem = 'native';

  /// Calls an engine export, converting the result to a Dart value.
  ///
  /// `JSAny` has no callable interface in the current interop, so calls go
  /// through `callMethodVarArgs` on the exports object.
  /// Calls a wasm export that returns a Promise.
  ///
  /// The rest of this facade is synchronous, which is why the Rust renderer was
  /// unreachable from the browser at all: constructing it awaits the adapter
  /// request, and the readback resolves from a GPU callback. Both are inherently
  /// asynchronous, so this is the plumbing the one-renderer migration needs --
  /// see docs/plans/one-renderer-plan.md.
  Future<T> _callAsync<T>(String name, [List<Object?> args = const []]) async {
    final jsArgs = args.map((a) => a.jsify()).toList();
    final raw = _exports.callMethodVarArgs<JSAny?>(name.toJS, jsArgs);
    final value = raw.dartify();
    return await (value as Future<T>);
  }

  /// Starts the one-renderer spike: kicks off renderer construction.
  ///
  /// Returns whether one was *already* present. Construction is async, so this is
  /// not a readiness signal -- poll [spikeIsReady].
  /// Bumps the engine's count of frames the app has pulled. Called from
  /// [crateApiRenderFrameToBytes] so it needs no separate plumbing.
  void noteFrameDrawn() => _invoke('noteFrameDrawn');

  bool spikeCreate(int width, int height) =>
      _call<bool>('createRenderer', [width, height]);

  /// Whether the browser renderer has finished constructing.
  bool get spikeIsReady => _call<bool>('spikeIsReady');

  /// Ask the browser what it will give us, and read the answer.
  ///
  /// The engine awaits `requestAdapter()` and stores the result; Dart starts the
  /// probe and then polls [webgpuSupport] until it reports `probed`. Polling a
  /// stored value rather than awaiting the promise keeps the JS interop to a
  /// single synchronous read.
  void startWebgpuProbe() => _invoke('probeWebgpu');

  WebgpuSupport get webgpuSupport {
    final raw = _call<String>('webgpuSupportResultJson');
    try {
      return WebgpuSupport.fromJson(jsonDecode(raw) as Map<String, Object?>);
    } on FormatException {
      return WebgpuSupport.unknown;
    }
  }

  /// Why the renderer is unavailable: 'pending', 'ready', or the failure reason.
  String spikeStatus() => _call<String>('spikeStatus');

  /// Renders one frame and returns its pixels.
  Future<Uint8List> spikeFrame() => _callAsync<Uint8List>('spikeFrame');

  /// Calls an export that resolves to a byte array.
  ///
  /// `_callAsync<Uint8List>` cannot be used for this. It ends in
  /// `dartify() as Uint8List`, and `dartify` on a JS typed array yields the
  /// interop `JSUint8Array`, not a `Uint8List` -- so the cast throws. Nothing
  /// noticed because the only byte-array call in the app was a spike nothing
  /// invoked; the app's own frame pull is the first code to go through it, and it
  /// failed on the first frame, every frame, silently inside the controller's
  /// error throttle.
  Future<Uint8List> _bytesCall(String name, double phase, int margin) async {
    final raw = _exports.callMethodVarArgs<JSAny?>(name.toJS, [phase.toJS, margin.toJS]);
    final resolved = await (raw.dartify() as Future<JSAny?>);
    return (resolved as JSUint8Array).toDart;
  }

  T _call<T>(String name, [List<Object?> args = const []]) {
    if (!_exports.has(name)) {
      throw StateError(
        'Engine export "$name" is missing. The wasm module is out of step with '
        'app/lib/src/engine/web_engine.dart.',
      );
    }
    final jsArgs = args.map((a) => a.jsify()).toList();
    final raw = _exports.callMethodVarArgs<JSAny?>(name.toJS, jsArgs);
    return raw.dartify() as T;
  }

  void _invoke(String name, [List<Object?> args = const []]) {
    _call<JSAny?>(name, args);
  }

  @override
  Future<void> crateApiInitApp() async {}

  @override
  Future<String> crateApiPingBridge() async => _call<String>('pingBridge');

  @override
  Future<void> crateApiCreateRenderer({required int width, required int height}) async {
    if (const String.fromEnvironment('MODE') == 'game' &&
        _exports.has('initGameSurface') &&
        _exports.has('presentGameFrame')) {
      final canvas = web.HTMLCanvasElement()
        ..id = 'rts-battlefield'
        ..width = width
        ..height = height;
      canvas.style
        ..pointerEvents = 'none'
        ..width = '100%'
        ..height = '100%';
      try {
        await _exports
            .callMethod<JSPromise<JSAny?>>('initGameSurface'.toJS, canvas)
            .toDart;
        ui_web.platformViewRegistry.registerViewFactory(
          'rts-battlefield',
          (int id) => canvas,
        );
        directSurface = true;
        return;
      } catch (error) {
        web.console.warn('Direct rendering unavailable: $error'.toJS);
      }
    }
    _invoke('createRenderer', [width, height]);

    // Construction is asynchronous in a browser -- it awaits the adapter request,
    // which only resolves on the JS event loop -- so `createRenderer` returns long
    // before there is anything to draw with. Waiting here rather than letting the
    // first frame discover it means the app reports a real failure at startup
    // instead of silently rendering nothing forever.
    const deadline = Duration(seconds: 20);
    final started = DateTime.now();
    String lastDetail = '';
    var polls = 0;
    while (DateTime.now().difference(started) < deadline) {
      final status = _call<String>('rendererStatus');
      // Diagnostic: this is the only place the app can see renderer readiness, and
      // a blank battlefield with no explanation is not a debuggable state. Goes to
      // the browser console, which `tools/verify_web.mjs` captures.
      if (polls < 3 || polls % 20 == 0) {
        // ignore: avoid_print
        print(
          '[renderer] poll $polls after '
          '${DateTime.now().difference(started).inMilliseconds}ms: $status',
        );
      }
      polls++;
      if (status.contains('"ready":true')) return;
      // Treat anything that is not an outright failure as "still starting".
      //
      // The first version threw on any detail it did not recognise, which threw on
      // the very first poll: construction had begun but not finished, so the
      // status described a renderer mid-build as a failed one. Only an explicit
      // failure ends the wait early; everything else runs out the clock, and the
      // clock's message includes the last status seen.
      final detail = RegExp(r'"detail":"([^"]*)"').firstMatch(status)?.group(1) ?? '';
      if (detail.isNotEmpty) lastDetail = detail;
      final failed =
          detail.contains('failed') ||
          detail.contains('no suitable') ||
          detail.contains('error');
      if (failed) {
        throw StateError('Browser renderer failed to start: $status');
      }
      await Future<void>.delayed(const Duration(milliseconds: 50));
    }
    // ignore: avoid_print
    print('[renderer] gave up after $polls polls, last detail: $lastDetail');
    throw StateError(
      'Browser renderer did not become ready within ${deadline.inSeconds}s'
      '${lastDetail.isEmpty ? '' : ' (last status: $lastDetail)'}. '
      'This build needs WebGPU; check chrome://gpu.',
    );
  }

  @override
  bool crateApiResizeRenderer({required int width, required int height}) =>
      _call<bool>('resizeRenderer', [width, height]);

  @override
  Future<void> crateApiUpdateGame() async {
    _invoke('updateGame');
  }

  @override
  Future<void> crateApiHandleInput({
    required String inputType,
    required double x,
    required double y,
  }) async {
    _invoke('handleInput', [inputType, x, y]);
  }

  @override
  Future<void> crateApiSpawnUnitAligned({
    required double x,
    required double y,
    required int alliance,
  }) async {
    _invoke('spawnUnitAligned', [x, y, alliance]);
  }

  @override
  Future<int> crateApiGetPlayerGold() async => _call<int>('getPlayerGold');

  @override
  Future<void> crateApiSetPlayerGold({required int gold}) async {
    _invoke('setPlayerGold', [gold]);
  }

  @override
  Future<int> crateApiGetPlayerAether() async => _call<int>('getPlayerAether');

  @override
  Future<void> crateApiSetPlayerAether({required int aether}) async {
    _invoke('setPlayerAether', [aether]);
  }

  @override
  Future<void> crateApiSelectArea({
    required double x1,
    required double y1,
    required double x2,
    required double y2,
  }) async {
    _invoke('selectArea', [x1, y1, x2, y2]);
  }

  @override
  Future<void> crateApiClearUnits() async {
    _invoke('clearUnits');
  }

  @override
  Future<void> crateApiDespawnSelected() async {
    _invoke('despawnSelected');
  }

  @override
  Future<void> crateApiSetUnitProperties({
    required BigInt idBits,
    required double speed,
    required double r,
    required double g,
    required double b,
  }) async {
    // 64-bit ids do not survive a JS double, so they cross as two 32-bit halves.
    final lo = idBits.toUnsigned(32).toInt();
    final hi = (idBits >> 32).toUnsigned(32).toInt();
    _invoke('setUnitProperties', [lo, hi, speed, r, g, b]);
  }

  @override
  Future<void> crateApiPaintObstacle({
    required double x,
    required double y,
    required bool isObstacle,
  }) async {
    _invoke('paintObstacle', [x, y, isObstacle]);
  }

  @override
  Future<void> crateApiPaintWater({
    required double x,
    required double y,
    required double radius,
    required bool isWater,
  }) async {
    _invoke('paintWater', [x, y, radius, isWater]);
  }

  /// 0/1 bytes from wasm, decoded to bools. wasm-bindgen cannot return a
  /// `Vec<bool>`, so the engine sends bytes and the conversion happens here.
  @override
  Future<List<bool>> crateApiGetMapWater() async {
    final bytes = _call<Uint8List>('getMapWater');
    return [for (final b in bytes) b != 0];
  }

  @override
  Future<void> crateApiPaintElevation({
    required double x,
    required double y,
    required double radius,
    required double amount,
  }) async {
    _invoke('paintElevation', [x, y, radius, amount]);
  }

  @override
  Future<String> crateApiSaveMap() async => _call<String>('saveMap');

  @override
  Future<bool> crateApiLoadMap({required String data}) async =>
      _call<bool>('loadMap', [data]);

  @override
  Future<List<bool>> crateApiGetMapGrid() async {
    final bytes = _call<Uint8List>('getMapGrid');
    return bytes.map((b) => b != 0).toList(growable: false);
  }

  @override
  Future<Float32List> crateApiGetMapElevation() async =>
      _call<Float32List>('getMapElevation');

  @override
  Future<List<UnitBridge>> crateApiGetUnitList() async {
    return _decodeUnits(_call<String>('getUnitListJson'));
  }

  bool directSurface = false;

  List<UnitBridge> present(double phase) =>
      _decodeUnits(_call<String>('presentGameFrame', [phase]));

  List<UnitBridge> _decodeUnits(String json) {
    if (json == '[]') return const [];
    final decoded = jsonDecode(json) as List<dynamic>;
    return decoded
        .map((raw) {
          final m = raw as Map<String, dynamic>;
          return UnitBridge(
            id: BigInt.from(m['id'] as num),
            x: (m['x'] as num).toDouble(),
            y: (m['y'] as num).toDouble(),
            colorR: (m['color_r'] as num).toDouble(),
            colorG: (m['color_g'] as num).toDouble(),
            colorB: (m['color_b'] as num).toDouble(),
            speed: (m['speed'] as num).toDouble(),
            isSelected: m['is_selected'] as bool,
            hp: (m['hp'] as num).toDouble(),
            maxHp: (m['max_hp'] as num).toDouble(),
            alliance: (m['alliance'] as num).toInt(),
            goldRemaining: (m['gold_remaining'] as num).toInt(),
            resourceType: (m['resource_type'] as num).toInt(),
            resourceRemaining: (m['resource_remaining'] as num).toInt(),
            defId: m['def_id'] as String? ?? '',
          );
        })
        .toList(growable: false);
  }

  @override
  String crateApiGetGameStatus() => _call<String>('getGameStatus');

  /// Returned as hex so the 64-bit value stays exact; JavaScript cannot hold a
  /// u64 in a double.
  @override
  BigInt crateApiGetSimulationChecksum() =>
      BigInt.parse(_call<String>('getSimulationChecksumHex'), radix: 16);

  @override
  int crateApiGetTextureId() => 0;

  @override
  Future<void> crateApiRenderFrame() async {}

  /// Asynchronous pixel fallback for Studio and browsers without a direct surface.
  @override
  Future<Uint8List> crateApiRenderFrameToBytes() => renderAtPhase(1);

  Future<Uint8List> renderAtPhase(double phase, {int margin = 0}) async {
    final bytes = await _bytesCall('renderFrameToBytesAsync', phase, margin);
    // Counted from here, in the app's own call, so the number means "the app asked
    // for a frame and got one" rather than "the renderer can make frames". Those
    // are different claims, and only the second one is interesting.
    if (bytes.isNotEmpty) _invoke('noteFrameDrawn');
    return bytes;
  }

  @override
  Future<bool> crateApiLoadScenario({required String scenarioName}) async =>
      _call<bool>('loadScenario', [scenarioName]);

  @override
  String crateApiMigratePayload({required String jsonStr, required String path}) =>
      _call<String>('migratePayload', [jsonStr, path]);

  @override
  String crateApiAppearanceGridJson() => _call<String>('appearanceGridJson');

  @override
  String crateApiDrainDiagnostics() => _call<String>('drainDiagnostics');

  @override
  String crateApiSaveScene() => _call<String>('saveScene');

  @override
  bool crateApiLoadScene({required String jsonStr}) =>
      _call<bool>('loadScene', [jsonStr]);

  @override
  bool crateApiLoadCampaignMission({required int missionIndex}) =>
      _call<bool>('loadCampaignMission', [missionIndex]);

  @override
  Uint8List crateApiSaveSnapshot() => _call<Uint8List>('saveSnapshot');

  @override
  bool crateApiRestoreSnapshot({required List<int> data}) =>
      _call<bool>('restoreSnapshot', [data]);

  // --- Slice 4 economy ---------------------------------------------------
  //
  // The facade builds these in Rust and returns JSON rather than typed records,
  // because marshalling a list of records field by field through JS interop is
  // markedly slower. The shapes mirror the generated FFI types exactly, so the
  // Dart wrapper has no target-specific branches.
  //
  // Entity handles arrive as hex strings: a u64 does not survive a JS double.

  @override
  SupplyState crateApiGetSupplyState() {
    final m = jsonDecode(_call<String>('getSupplyStateJson')) as Map<String, dynamic>;
    return SupplyState(
      cap: (m['cap'] as num).toInt(),
      used: (m['used'] as num).toInt(),
      remaining: (m['remaining'] as num).toInt(),
    );
  }

  @override
  List<BuildingState> crateApiGetBuildings() {
    final json = _call<String>('getBuildingsJson');
    if (json == '[]') return const [];
    final decoded = jsonDecode(json) as List<dynamic>;
    return decoded.map((raw) {
      final m = raw as Map<String, dynamic>;
      return BuildingState(
        entityBits: BigInt.parse(m['entityBits'] as String, radix: 16),
        defId: m['defId'] as String,
        name: m['name'] as String,
        queued: (m['queued'] as List<dynamic>).map((q) {
          final e = q as Map<String, dynamic>;
          return QueueEntry(
            defId: e['defId'] as String,
            name: e['name'] as String,
            remaining: (e['remaining'] as num).toDouble(),
            buildTime: (e['buildTime'] as num).toDouble(),
          );
        }).toList(),
        progress: (m['progress'] as num).toDouble(),
        rallyX: (m['rallyX'] as num?)?.toDouble(),
        rallyY: (m['rallyY'] as num?)?.toDouble(),
        hp: (m['hp'] as num).toDouble(),
        maxHp: (m['maxHp'] as num).toDouble(),
      );
    }).toList();
  }

  @override
  List<ProductionOption> crateApiGetProductionOptions({required BigInt buildingBits}) {
    final json = _call<String>('getProductionOptionsJson', [
      buildingBits.toRadixString(16),
    ]);
    if (json == '[]') return const [];
    final decoded = jsonDecode(json) as List<dynamic>;
    return decoded.map((raw) {
      final m = raw as Map<String, dynamic>;
      return ProductionOption(
        defId: m['defId'] as String,
        name: m['name'] as String,
        costGold: (m['costGold'] as num).toInt(),
        costAether: (m['costAether'] as num).toInt(),
        supply: (m['supply'] as num).toInt(),
        buildTime: (m['buildTime'] as num).toDouble(),
      );
    }).toList();
  }

  @override
  String crateApiQueueProduction({required BigInt buildingBits, required String defId}) =>
      _call<String>('queueProduction', [buildingBits.toRadixString(16), defId]);

  @override
  bool crateApiCancelProduction({required BigInt buildingBits}) =>
      _call<bool>('cancelProduction', [buildingBits.toRadixString(16)]);

  @override
  bool crateApiSetRallyPoint({
    required BigInt buildingBits,
    required double x,
    required double y,
  }) => _call<bool>('setRallyPoint', [buildingBits.toRadixString(16), x, y]);

  @override
  Placeability crateApiCheckStructurePlacement({
    required String defId,
    required double x,
    required double y,
  }) {
    final m =
        jsonDecode(_call<String>('checkStructurePlacementJson', [defId, x, y]))
            as Map<String, dynamic>;
    return Placeability(
      allowed: m['allowed'] as bool? ?? false,
      reason: m['reason'] as String? ?? '',
      costGold: (m['costGold'] as num?)?.toInt() ?? 0,
      costAether: (m['costAether'] as num?)?.toInt() ?? 0,
    );
  }

  @override
  String crateApiPlaceStructure({
    required String defId,
    required double x,
    required double y,
  }) => _call<String>('placeStructure', [defId, x, y]);

  @override
  bool crateApiDemolishBuilding({required BigInt buildingBits}) =>
      _call<bool>('demolishBuilding', [buildingBits.toRadixString(16)]);

  @override
  List<ProductionOption> crateApiGetBuildableStructures() {
    final json = _call<String>('getBuildableStructuresJson');
    if (json == '[]') return const [];
    final decoded = jsonDecode(json) as List<dynamic>;
    return decoded.map((raw) {
      final m = raw as Map<String, dynamic>;
      return ProductionOption(
        defId: m['defId'] as String,
        name: m['name'] as String,
        costGold: (m['costGold'] as num).toInt(),
        costAether: (m['costAether'] as num).toInt(),
        supply: (m['supply'] as num).toInt(),
        buildTime: (m['buildTime'] as num).toDouble(),
      );
    }).toList();
  }

  @override
  bool crateApiAssignWorkerToNode({
    required BigInt workerBits,
    required BigInt nodeBits,
  }) => _call<bool>('assignWorkerToNode', [
    workerBits.toRadixString(16),
    nodeBits.toRadixString(16),
  ]);

  // --- Slice 5 camera, orders, selection ---------------------------------
  //
  // The facade returns the camera as a JSON object rather than a record, for
  // the same reason as the unit list: one payload instead of four interop
  // round trips on a value that changes every frame the player scrolls.

  Map<String, double> _cameraFrom(String json) {
    final m = jsonDecode(json) as Map<String, dynamic>;
    return {
      'x': (m['x'] as num).toDouble(),
      'y': (m['y'] as num).toDouble(),
      'zoom': (m['zoom'] as num).toDouble(),
      'halfExtent': (m['halfExtent'] as num).toDouble(),
    };
  }

  @override
  CameraState crateApiGetCamera() =>
      _cameraRecord(_cameraFrom(_call<String>('getCameraJson')));

  @override
  CameraState crateApiSetCamera({
    required double x,
    required double y,
    required double zoom,
  }) => _cameraRecord(_cameraFrom(_call<String>('setCamera', [x, y, zoom])));

  @override
  CameraState crateApiPanCamera({required double dx, required double dy}) =>
      _cameraRecord(_cameraFrom(_call<String>('panCamera', [dx, dy])));

  @override
  CameraState crateApiZoomCamera({
    required double factor,
    required double focusX,
    required double focusY,
  }) => _cameraRecord(_cameraFrom(_call<String>('zoomCamera', [factor, focusX, focusY])));

  @override
  CameraState crateApiFocusCamera({
    required double x,
    required double y,
    required double zoom,
  }) => _cameraRecord(_cameraFrom(_call<String>('focusCamera', [x, y, zoom])));

  @override
  BigInt crateApiOrderStop() => BigInt.from(_call<int>('orderStop'));

  @override
  BigInt crateApiOrderHold() => BigInt.from(_call<int>('orderHold'));

  @override
  BigInt crateApiOrderAttackMove({required double x, required double y}) =>
      BigInt.from(_call<int>('orderAttackMove', [x, y]));

  @override
  Future<void> crateApiSelectAddAt({required double x, required double y}) async =>
      _invoke('selectAddAt', [x, y]);

  @override
  Future<void> crateApiSelectRemoveAt({required double x, required double y}) async =>
      _invoke('selectRemoveAt', [x, y]);

  @override
  Future<void> crateApiSelectAddArea({
    required double x1,
    required double y1,
    required double x2,
    required double y2,
  }) async => _invoke('selectAddArea', [x1, y1, x2, y2]);

  @override
  Future<void> crateApiSelectSameTypeAt({required double x, required double y}) async =>
      _invoke('selectSameTypeAt', [x, y]);

  @override
  Future<void> crateApiClearSelection() async => _invoke('clearSelection');

  @override
  String crateApiSelectedStancesJson() => _call<String>('selectedStancesJson');

  /// The JSON object the facade sends maps onto the generated record.
  static CameraState _cameraRecord(Map<String, double> m) =>
      CameraState(x: m['x']!, y: m['y']!, zoom: m['zoom']!, halfExtent: m['halfExtent']!);

  // --- Slice 6 missions --------------------------------------------------
  //
  // JSON strings for the same reason as the unit list: the briefing screen
  // pulls the whole campaign at once, and a typed record per mission across
  // interop is markedly slower than one payload.

  @override
  String crateApiGetMissionListJson() => _call<String>('getMissionListJson');

  @override
  String crateApiLoadMission({required int index}) =>
      _call<String>('loadMission', [index]);

  @override
  String crateApiGetObjectivesJson() => _call<String>('getObjectivesJson');

  @override
  String crateApiTakeMissionMessage() => _call<String>('takeMissionMessage');

  // --- Authoring & Publishing Platform API -------------------------------

  @override
  String crateApiSpawnUnitByDefId({
    required String defId,
    required double x,
    required double y,
  }) => _call<String>('spawnUnitByDefId', [defId, x, y]);

  @override
  void crateApiSelectAnyAt({required double x, required double y}) =>
      _invoke('selectAnyAt', [x, y]);

  @override
  void crateApiSelectAnyArea({
    required double x1,
    required double y1,
    required double x2,
    required double y2,
  }) => _invoke('selectAnyArea', [x1, y1, x2, y2]);

  @override
  String crateApiGetContentJson() => _call<String>('getContentJson');

  @override
  String crateApiUpsertUnitDefinitionJson({required String unitJson}) =>
      _call<String>('upsertUnitDefinitionJson', [unitJson]);

  @override
  String crateApiDeleteUnitDefinition({required String defId}) =>
      _call<String>('deleteUnitDefinition', [defId]);

  @override
  String crateApiSetProductionRulesJson({required String rulesJson}) =>
      _call<String>('setProductionRulesJson', [rulesJson]);

  @override
  void crateApiResetContentDefaults() => _invoke('resetContentDefaults');

  @override
  String crateApiExportCurrentMissionJson({required String metaJson}) =>
      _call<String>('exportCurrentMissionJson', [metaJson]);

  @override
  String crateApiPlaytestMissionJson({required String missionJson}) =>
      _call<String>('playtestMissionJson', [missionJson]);

  @override
  String crateApiInstallCampaignJson({required String campaignJson}) =>
      _call<String>('installCampaignJson', [campaignJson]);

  @override
  void crateApiResetCampaignToDefault() => _invoke('resetCampaignToDefault');

  @override
  String crateApiGetActiveCampaignMetaJson() =>
      _call<String>('getActiveCampaignMetaJson');

  @override
  String crateApiGetMissionMarkersJson() => _call<String>('getMissionMarkersJson');

  @override
  String crateApiGetMissionDocumentJson({required int index}) =>
      _call<String>('getMissionDocumentJson', [index]);

  @override
  String crateApiDrainAudioEventsJson() => _call<String>('drainAudioEventsJson');

  @override
  void crateApiSetFogOfWar({required bool enabled}) => _invoke('setFogOfWar', [enabled]);

  @override
  Uint8List crateApiGetVisibilityGrid() => _call<Uint8List>('getVisibilityGrid');

  @override
  void crateApiSetSkirmishAi({required bool enabled}) =>
      _invoke('setSkirmishAi', [enabled]);

  @override
  String crateApiGetLiveriesJson() => _call<String>('getLiveriesJson');

  @override
  String crateApiSetLivery({required int side, required String liveryJson}) =>
      _call<String>('setLivery', [side, liveryJson]);

  @override
  String crateApiGetLastAlertJson() => _call<String>('getLastAlertJson');

  @override
  int crateApiSelectEntityIdsJson({required String idsJson}) =>
      _call<int>('selectEntityIdsJson', [idsJson]);
}
