import 'dart:math' as math;

import 'package:flutter/services.dart';
import 'package:app/src/coords.dart';
import 'dart:typed_data';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:app/main.dart';
import 'package:app/src/engine/game_engine.dart';
import 'package:app/src/rust/bridge.dart/api.dart';
import 'package:app/src/rust/bridge.dart/frb_generated.dart';

class MockRustLibApi extends Fake implements RustLibApi {
  String loadedScenarioName = "";
  bool lastLoadSucceeded = false;

  // --- economy (Slice 4) ------------------------------------------------
  //
  // Without these the frame loop logs an UnimplementedError on every status
  // tick, which is noise that hides real failures.

  @override
  SupplyState crateApiGetSupplyState() =>
      const SupplyState(cap: 10, used: 3, remaining: 7);

  @override
  List<BuildingState> crateApiGetBuildings() => const [];

  @override
  List<ProductionOption> crateApiGetBuildableStructures() => const [];

  @override
  List<ProductionOption> crateApiGetProductionOptions({required BigInt buildingBits}) =>
      const [];

  @override
  String crateApiQueueProduction({required BigInt buildingBits, required String defId}) =>
      '';

  @override
  bool crateApiCancelProduction({required BigInt buildingBits}) => true;

  @override
  bool crateApiSetRallyPoint({
    required BigInt buildingBits,
    required double x,
    required double y,
  }) => true;

  @override
  Placeability crateApiCheckStructurePlacement({
    required String defId,
    required double x,
    required double y,
  }) => const Placeability(allowed: true, reason: '', costGold: 0, costAether: 0);

  @override
  String crateApiPlaceStructure({
    required String defId,
    required double x,
    required double y,
  }) => '';

  @override
  bool crateApiDemolishBuilding({required BigInt buildingBits}) => true;

  @override
  bool crateApiAssignWorkerToNode({
    required BigInt workerBits,
    required BigInt nodeBits,
  }) => true;

  // --- camera, orders, selection (Slice 5) -----------------------------
  //
  // The camera is echoed back so tests can assert the clamp the engine would
  // have applied; the mock is deliberately not cleverer than that.
  CameraState mockCamera = const CameraState(x: 0, y: 0, zoom: 1, halfExtent: 1);
  int orderStopCalls = 0;
  int orderHoldCalls = 0;
  int attackMoveCalls = 0;

  CameraState _camera(double x, double y, double zoom) {
    final half = 1.0 / zoom;
    final limit = (1.0 - half).clamp(0.0, 1.0);
    mockCamera = CameraState(
      x: x.clamp(-limit, limit),
      y: y.clamp(-limit, limit),
      zoom: zoom.clamp(1.0, 12.0),
      halfExtent: half,
    );
    return mockCamera;
  }

  @override
  CameraState crateApiGetCamera() => mockCamera;

  @override
  CameraState crateApiSetCamera({
    required double x,
    required double y,
    required double zoom,
  }) => _camera(x, y, zoom);

  @override
  CameraState crateApiPanCamera({required double dx, required double dy}) =>
      _camera(mockCamera.x + dx, mockCamera.y + dy, mockCamera.zoom);

  @override
  CameraState crateApiZoomCamera({
    required double factor,
    required double focusX,
    required double focusY,
  }) => _camera(mockCamera.x, mockCamera.y, mockCamera.zoom * factor);

  @override
  CameraState crateApiFocusCamera({
    required double x,
    required double y,
    required double zoom,
  }) => _camera(x, y, zoom);

  @override
  BigInt crateApiOrderStop() {
    orderStopCalls++;
    return BigInt.zero;
  }

  @override
  BigInt crateApiOrderHold() {
    orderHoldCalls++;
    return BigInt.zero;
  }

  @override
  BigInt crateApiOrderAttackMove({required double x, required double y}) {
    attackMoveCalls++;
    return BigInt.zero;
  }

  @override
  Future<void> crateApiSelectAddAt({required double x, required double y}) async {}

  @override
  Future<void> crateApiSelectRemoveAt({required double x, required double y}) async {}

  @override
  Future<void> crateApiSelectAddArea({
    required double x1,
    required double y1,
    required double x2,
    required double y2,
  }) async {}

  @override
  Future<void> crateApiSelectSameTypeAt({required double x, required double y}) async {}

  @override
  Future<void> crateApiClearSelection() async {}

  @override
  String crateApiSelectedStancesJson() => '[]';

  @override
  Future<void> crateApiCreateRenderer({required int width, required int height}) async {}

  @override
  bool crateApiResizeRenderer({required int width, required int height}) => true;

  @override
  Future<void> crateApiInitApp() async {}

  @override
  int crateApiGetTextureId() => 0;

  @override
  String crateApiGetGameStatus() => "PLAYING";

  @override
  BigInt crateApiGetSimulationChecksum() => BigInt.from(0x1234ABCD);

  @override
  Future<List<UnitBridge>> crateApiGetUnitList() async => [
    UnitBridge(
      id: BigInt.from(1),
      x: -0.5,
      y: -0.5,
      colorR: 0.2,
      colorG: 0.8,
      colorB: 0.2,
      speed: 2.0,
      isSelected: true,
      hp: 100.0,
      maxHp: 100.0,
      alliance: 0,
      goldRemaining: 0,
      resourceType: 0,
      resourceRemaining: 0,
      defId: 'vanguard_infantry',
    ),
    UnitBridge(
      id: BigInt.from(2),
      x: 0.4,
      y: 0.4,
      colorR: 0.95,
      colorG: 0.75,
      colorB: 0.15,
      speed: 0.0,
      isSelected: false,
      hp: 1.0,
      maxHp: 1.0,
      alliance: 3,
      goldRemaining: 1000,
      resourceType: 1,
      resourceRemaining: 1000,
      defId: 'gold_mine',
    ),
    UnitBridge(
      id: BigInt.from(3),
      x: 0.0,
      y: 0.2,
      colorR: 0.15,
      colorG: 0.85,
      colorB: 0.95,
      speed: 0.0,
      isSelected: false,
      hp: 1.0,
      maxHp: 1.0,
      alliance: 4,
      goldRemaining: 500,
      resourceType: 2,
      resourceRemaining: 500,
      defId: 'aether_rift',
    ),
  ];

  @override
  Future<List<bool>> crateApiGetMapGrid() async => List.filled(400, true);

  @override
  Future<Float32List> crateApiGetMapElevation() async => Float32List(400);

  @override
  Future<int> crateApiGetPlayerGold() async => 500;

  @override
  Future<int> crateApiGetPlayerAether() async => 150;

  @override
  Future<Uint8List> crateApiRenderFrameToBytes() async => Uint8List(0);

  @override
  Future<void> crateApiUpdateGame() async {}

  @override
  Future<bool> crateApiLoadScenario({required String scenarioName}) async {
    loadedScenarioName = scenarioName;
    lastLoadSucceeded = true;
    return true;
  }

  @override
  bool crateApiLoadCampaignMission({required int missionIndex}) => true;

  @override
  String crateApiSaveScene() => '{"version":1,"player_gold":500,"player_aether":150}';

  @override
  String crateApiAppearanceGridJson() => '[]';

  @override
  String crateApiGetObjectivesJson() => '[]';

  @override
  String crateApiTakeMissionMessage() => '';

  @override
  String crateApiDrainDiagnostics() => '[]';

  @override
  String crateApiGetMissionListJson() => '[]';

  @override
  String crateApiLoadMission({required int index}) => '{"id":"mock","objectives":[]}';

  @override
  String crateApiSpawnUnitByDefId({
    required String defId,
    required double x,
    required double y,
  }) => '';

  @override
  void crateApiSelectAnyAt({required double x, required double y}) {}

  @override
  void crateApiSelectAnyArea({
    required double x1,
    required double y1,
    required double x2,
    required double y2,
  }) {}

  @override
  String crateApiGetContentJson() => '{"units":[],"production":[]}';

  @override
  String crateApiUpsertUnitDefinitionJson({required String unitJson}) => '';

  @override
  String crateApiDeleteUnitDefinition({required String defId}) => '';

  @override
  String crateApiSetProductionRulesJson({required String rulesJson}) => '';

  @override
  void crateApiResetContentDefaults() {}

  @override
  String crateApiExportCurrentMissionJson({required String metaJson}) =>
      '{"ok":true,"data":"{}"}';

  @override
  String crateApiPlaytestMissionJson({required String missionJson}) =>
      '{"ok":true,"id":"custom","name":"Custom","objectives":[]}';

  @override
  String crateApiInstallCampaignJson({required String campaignJson}) => '';

  @override
  void crateApiResetCampaignToDefault() {}

  @override
  String crateApiGetActiveCampaignMetaJson() =>
      '{"custom":false,"id":"vanguard_chronicles","title":"Vanguard Chronicles","author":"Quick-RTS","version":"0.1.0","description":"","missionCount":5}';

  @override
  String crateApiGetMissionMarkersJson() => '[]';

  @override
  String crateApiGetMissionDocumentJson({required int index}) => '';

  @override
  bool crateApiLoadScene({required String jsonStr}) => true;
}

void main() {
  group('WorldCoords Canonical Mapping Tests', () {
    test('canvas center maps to camera offset', () {
      final w = WorldCoords.pixelToWorld(
        const Offset(384, 288),
        const Size(768, 576),
        const Offset(0.2, -0.1),
        1.0,
      );
      expect(w.dx, closeTo(0.2, 0.001));
      expect(w.dy, closeTo(-0.1, 0.001));
    });

    // A wide view keeps the zoom's area and spreads it sideways: sqrt(aspect)
    // wider, sqrt(aspect) shorter, and the tilt then lets 1/cos(tilt) more ground
    // into the height. Pixels stay square, so nothing is squashed.
    test('canvas corners map to the tilted orthographic bounds', () {
      final topLeft = WorldCoords.pixelToWorld(
        const Offset(0, 0),
        const Size(768, 576),
        Offset.zero,
        1.0,
      );
      final root = math.sqrt(768 / 576);
      expect(topLeft.dx, closeTo(-root, 0.001));
      expect(
        topLeft.dy,
        closeTo(1.0 / root / math.cos(WorldCoords.tiltDegrees * math.pi / 180.0), 0.001),
      );

      final bottomRight = WorldCoords.pixelToWorld(
        const Offset(768, 576),
        const Size(768, 576),
        Offset.zero,
        1.0,
      );
      expect(bottomRight.dx, closeTo(root, 0.001));
      expect(
        bottomRight.dy,
        closeTo(-1.0 / root / math.cos(WorldCoords.tiltDegrees * math.pi / 180.0), 0.001),
      );
    });

    test('round trip pixel -> world -> pixel', () {
      const canvas = Size(768, 576);
      const camera = Offset(0.15, -0.25);
      const pixel = Offset(150, 420);

      final world = WorldCoords.pixelToWorld(pixel, canvas, camera, 1.0);
      final backToPixel = WorldCoords.worldToPixel(world, canvas, camera, 1.0);

      expect(backToPixel.dx, closeTo(pixel.dx, 0.001));
      expect(backToPixel.dy, closeTo(pixel.dy, 0.001));
    });
  });

  late MockRustLibApi mockApi;

  setUpAll(() {
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
        .setMockMethodCallHandler(const MethodChannel('com.example.rts/texture_bridge'), (
          MethodCall methodCall,
        ) async {
          return 1;
        });
    mockApi = MockRustLibApi();
    RustLib.initMock(api: mockApi);
  });

  group('D16: texture registration failures are not silent', () {
    late GameEngine engine;
    late List<String> reported;
    const channel = MethodChannel('com.example.rts/texture_bridge');

    setUp(() {
      engine = GameEngine();
      reported = [];
      GameEngine.onDiagnostic = reported.add;
      // No initMock here: setUpAll has already run it, and a second call throws.
    });

    tearDown(() {
      GameEngine.onDiagnostic = null;
      // Restore what setUpAll installed rather than removing the handler. The
      // E2E tests that follow depend on it, and a missing handler would fail
      // them for a reason that has nothing to do with them.
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
          .setMockMethodCallHandler(channel, (MethodCall call) async => 1);
    });

    testWidgets('the web case is expected and stays quiet', (tester) async {
      // Thrown explicitly rather than removing the handler: passing null to
      // remove a mock does not reliably yield a MissingPluginException -- the
      // call just never returns. Throwing what the engine actually sees on web
      // is deterministic and exercises the real branch.
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
          .setMockMethodCallHandler(channel, (MethodCall call) async {
            throw MissingPluginException('no implementation for registerTexture');
          });

      await engine.registerNativeTexture();

      expect(engine.textureId, isNull);
      expect(
        reported,
        isEmpty,
        reason:
            'web is not a fault, and reporting it every frame would '
            'train a player to ignore the log',
      );
    });

    testWidgets('an unexpected failure is reported', (tester) async {
      // Stands in for a real desktop defect: the zero-copy path would silently
      // never engage and the only symptom would be an inexplicably slow
      // renderer.
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
          .setMockMethodCallHandler(channel, (MethodCall call) async {
            throw PlatformException(code: 'GPU_INIT_FAILED');
          });

      await engine.registerNativeTexture();

      expect(engine.textureId, isNull, reason: 'must fall back, not pretend');
      expect(reported, hasLength(1));
      expect(reported.single, contains('unexpectedly'));
      expect(
        reported.single,
        contains('GPU_INIT_FAILED'),
        reason: 'the reason has to survive, or the log is not actionable',
      );
    });

    testWidgets('a handler returning no id is reported', (tester) async {
      // Not an exception, so a bare catch would have swallowed this too.
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
          .setMockMethodCallHandler(channel, (MethodCall call) async => null);

      await engine.registerNativeTexture();

      expect(engine.textureId, isNull);
      expect(reported.single, contains('returned no id'));
    });
  });

  testWidgets('E2E Test: Quick-RTS Studio renders header and title', (
    WidgetTester tester,
  ) async {
    tester.view.physicalSize = const Size(1280, 800);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(() async {
      tester.view.resetPhysicalSize();
    });

    await tester.pumpWidget(const QuickRtsApp());
    for (int i = 0; i < 5; i++) {
      await tester.pump(const Duration(milliseconds: 50));
    }

    // Verify Title
    expect(find.text('QUICK-RTS STUDIO'), findsOneWidget);
    final logs = find.text('SYSTEM LOGS');
    final collapsed = tester.getTopLeft(logs).dy;
    await tester.tap(logs);
    await tester.pump();
    expect(tester.getTopLeft(logs).dy, lessThan(collapsed - 100));
    await tester.tap(logs);
    await tester.pump();
    expect(tester.getTopLeft(logs).dy, collapsed);

    await tester.pumpWidget(const SizedBox());
    await tester.pump(const Duration(milliseconds: 50));
  });

  testWidgets(
    'E2E Test: Multi-resource indicators Gold and Aether are displayed in status bar',
    (WidgetTester tester) async {
      tester.view.physicalSize = const Size(1280, 800);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(() async {
        tester.view.resetPhysicalSize();
      });

      await tester.pumpWidget(const QuickRtsApp());
      for (int i = 0; i < 5; i++) {
        await tester.pump(const Duration(milliseconds: 50));
      }

      expect(find.text('Gold: 500'), findsOneWidget);
      expect(find.text('Aether: 150'), findsOneWidget);

      await tester.pumpWidget(const SizedBox());
      await tester.pump(const Duration(milliseconds: 50));
    },
  );

  testWidgets('E2E Test: Map panel contains Save and Load Scene actions', (
    WidgetTester tester,
  ) async {
    tester.view.physicalSize = const Size(1280, 800);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(() async {
      tester.view.resetPhysicalSize();
    });

    await tester.pumpWidget(const QuickRtsApp());
    for (int i = 0; i < 5; i++) {
      await tester.pump(const Duration(milliseconds: 50));
    }

    // Scene IO moved out of the toolbar into the project panel so the toolbar
    // could fit all nine tools and the camera controls at 1280 wide.
    expect(find.text('Save Scene'), findsOneWidget);
    expect(find.text('Load Scene'), findsOneWidget);

    await tester.pumpWidget(const SizedBox());
    await tester.pump(const Duration(milliseconds: 50));
  });

  testWidgets('E2E Test: Inspector reflects multi-faction details for selected unit', (
    WidgetTester tester,
  ) async {
    tester.view.physicalSize = const Size(1280, 800);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(() async {
      tester.view.resetPhysicalSize();
    });

    await tester.pumpWidget(const QuickRtsApp());
    for (int i = 0; i < 5; i++) {
      await tester.pump(const Duration(milliseconds: 50));
    }

    // Selected unit has alliance 0 (Vanguard)
    expect(find.text('Faction: Iron Vanguard (Player)'), findsOneWidget);

    await tester.pumpWidget(const SizedBox());
    await tester.pump(const Duration(milliseconds: 50));
  });
  testWidgets('E2E Test: Campaign Mission switching invokes native campaign loader', (
    WidgetTester tester,
  ) async {
    tester.view.physicalSize = const Size(1280, 800);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(() async {
      tester.view.resetPhysicalSize();
    });

    await tester.pumpWidget(const QuickRtsApp());
    for (int i = 0; i < 5; i++) {
      await tester.pump(const Duration(milliseconds: 50));
    }

    // Find DropdownButton and select Mission 2
    final dropdownFinder = find.byType(DropdownButton<String>);
    expect(dropdownFinder, findsOneWidget);

    await tester.tap(dropdownFinder);
    await tester.pumpAndSettle();

    // The scenario list names only scenarios that exist. The old list offered
    // 'Mission 2: The Obsidian Spires', which never existed.
    final mission2Item = find.text('Skirmish').last;
    await tester.tap(mission2Item);
    await tester.pumpAndSettle();

    // Selecting a scenario must hand the full scenario name to the engine.
    // The Dart side no longer maps mission names to indices itself — that is
    // the engine's job, so there is one source of truth for mission loading.
    expect(
      mockApi.loadedScenarioName,
      equals('Skirmish'),
      reason: 'selecting a mission must load it through the engine',
    );
    expect(mockApi.lastLoadSucceeded, isTrue);

    await tester.pumpWidget(const SizedBox());
    await tester.pump(const Duration(milliseconds: 50));
  });
}
