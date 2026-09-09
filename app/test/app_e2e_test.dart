import 'package:flutter/services.dart';
import 'package:app/src/coords.dart';
import 'dart:typed_data';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:app/main.dart';
import 'package:app/src/rust/bridge.dart/api.dart';
import 'package:app/src/rust/bridge.dart/frb_generated.dart';

class MockRustLibApi extends Fake implements RustLibApi {
  int loadedMissionIndex = -1;
  String loadedScenarioName = "";

  @override
    @override
  Future<void> crateApiCreateRenderer({required int width, required int height}) async {}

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
  Future<void> crateApiLoadScenario({required String scenarioName}) async {
    loadedScenarioName = scenarioName;
  }

  @override
  bool crateApiLoadCampaignMission({required int missionIndex}) {
    loadedMissionIndex = missionIndex;
    return true;
  }

  @override
  String crateApiSaveScene() => '{"version":1,"player_gold":500,"player_aether":150}';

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
      );
      expect(w.dx, closeTo(0.2, 0.001));
      expect(w.dy, closeTo(-0.1, 0.001));
    });

    test('canvas corners map to canonical orthographic [-1.0, 1.0] bounds', () {
      final topLeft = WorldCoords.pixelToWorld(
        const Offset(0, 0),
        const Size(768, 576),
        Offset.zero,
      );
      expect(topLeft.dx, closeTo(-1.0, 0.001));
      expect(topLeft.dy, closeTo(1.0, 0.001));

      final bottomRight = WorldCoords.pixelToWorld(
        const Offset(768, 576),
        const Size(768, 576),
        Offset.zero,
      );
      expect(bottomRight.dx, closeTo(1.0, 0.001));
      expect(bottomRight.dy, closeTo(-1.0, 0.001));
    });

    test('round trip pixel -> world -> pixel', () {
      const canvas = Size(768, 576);
      const camera = Offset(0.15, -0.25);
      const pixel = Offset(150, 420);

      final world = WorldCoords.pixelToWorld(pixel, canvas, camera);
      final backToPixel = WorldCoords.worldToPixel(world, canvas, camera);

      expect(backToPixel.dx, closeTo(pixel.dx, 0.001));
      expect(backToPixel.dy, closeTo(pixel.dy, 0.001));
    });
  });

  late MockRustLibApi mockApi;

  setUpAll(() {
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
        .setMockMethodCallHandler(const MethodChannel('com.example.rts/texture_bridge'), (MethodCall methodCall) async {
      return 1;
    });
    mockApi = MockRustLibApi();
    RustLib.initMock(api: mockApi);
  });

  testWidgets('E2E Test: Quick-RTS Studio renders header and title', (WidgetTester tester) async {
    tester.view.physicalSize = const Size(1280, 800);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(() async {
      tester.view.resetPhysicalSize();
    });

    await tester.pumpWidget(const MyApp());
    for (int i = 0; i < 5; i++) {
      await tester.pump(const Duration(milliseconds: 50));
    }

    // Verify Title
    expect(find.text('QUICK-RTS STUDIO'), findsOneWidget);

    await tester.pumpWidget(const SizedBox());
    await tester.pump(const Duration(milliseconds: 50));
  });

  testWidgets('E2E Test: Multi-resource indicators Gold and Aether are displayed in status bar', (WidgetTester tester) async {
    tester.view.physicalSize = const Size(1280, 800);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(() async {
      tester.view.resetPhysicalSize();
    });

    await tester.pumpWidget(const MyApp());
    for (int i = 0; i < 5; i++) {
      await tester.pump(const Duration(milliseconds: 50));
    }

    expect(find.text('Gold: 500'), findsOneWidget);
    expect(find.text('Aether: 150'), findsOneWidget);

    await tester.pumpWidget(const SizedBox());
    await tester.pump(const Duration(milliseconds: 50));
  });

  testWidgets('E2E Test: Toolbar contains Save Scene and Load Scene buttons', (WidgetTester tester) async {
    tester.view.physicalSize = const Size(1280, 800);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(() async {
      tester.view.resetPhysicalSize();
    });

    await tester.pumpWidget(const MyApp());
    for (int i = 0; i < 5; i++) {
      await tester.pump(const Duration(milliseconds: 50));
    }

    expect(find.text('SAVE SCENE'), findsOneWidget);
    expect(find.text('LOAD SCENE'), findsOneWidget);

    await tester.pumpWidget(const SizedBox());
    await tester.pump(const Duration(milliseconds: 50));
  });

  testWidgets('E2E Test: Inspector reflects multi-faction details for selected unit', (WidgetTester tester) async {
    tester.view.physicalSize = const Size(1280, 800);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(() async {
      tester.view.resetPhysicalSize();
    });

    await tester.pumpWidget(const MyApp());
    for (int i = 0; i < 5; i++) {
      await tester.pump(const Duration(milliseconds: 50));
    }

    // Selected unit has alliance 0 (Vanguard)
    expect(find.text('Faction: Iron Vanguard (Player)'), findsOneWidget);

    await tester.pumpWidget(const SizedBox());
    await tester.pump(const Duration(milliseconds: 50));
  });
  testWidgets('E2E Test: Campaign Mission switching invokes native campaign loader', (WidgetTester tester) async {
    tester.view.physicalSize = const Size(1280, 800);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(() async {
      tester.view.resetPhysicalSize();
    });

    await tester.pumpWidget(const MyApp());
    for (int i = 0; i < 5; i++) {
      await tester.pump(const Duration(milliseconds: 50));
    }

    // Find DropdownButton and select Mission 2
    final dropdownFinder = find.byType(DropdownButton<String>);
    expect(dropdownFinder, findsOneWidget);

    await tester.tap(dropdownFinder);
    await tester.pumpAndSettle();

    final mission2Item = find.text('Mission 2: The Obsidian Spires').last;
    await tester.tap(mission2Item);
    await tester.pumpAndSettle();

    expect(mockApi.loadedMissionIndex, equals(1));

    await tester.pumpWidget(const SizedBox());
    await tester.pump(const Duration(milliseconds: 50));
  });
}