import 'dart:typed_data';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:app/main.dart';
import 'package:app/src/rust/bridge.dart/api.dart';
import 'package:app/src/rust/bridge.dart/frb_generated.dart';

class MockRustLibApi extends Fake implements RustLibApi {
  @override
  Future<void> crateApiInitApp() async {}

  @override
  int crateApiGetTextureId() => 0;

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
        ),
      ];

  @override
  Future<List<bool>> crateApiGetMapGrid() async => List.filled(400, true);

  @override
  Future<Float32List> crateApiGetMapElevation() async => Float32List(400);

  @override
  Future<int> crateApiGetPlayerGold() async => 500;

  @override
  Future<Uint8List> crateApiRenderFrameToBytes() async => Uint8List(0);

  @override
  Future<void> crateApiUpdateGame() async {}

  @override
  Future<void> crateApiLoadScenario({required String scenarioName}) async {}
}

void main() {
  setUpAll(() {
    RustLib.initMock(api: MockRustLibApi());
  });

  testWidgets('E2E Test: Quick-RTS Studio renders header and title', (WidgetTester tester) async {
    tester.view.physicalSize = const Size(1280, 800);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(tester.view.resetPhysicalSize);

    await tester.pumpWidget(const MyApp());
    await tester.pump(const Duration(milliseconds: 100));

    // Verify Title
    expect(find.text('QUICK-RTS STUDIO'), findsOneWidget);
  });
}
