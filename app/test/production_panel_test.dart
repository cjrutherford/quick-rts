import 'dart:math' as math;

import 'package:app/src/rust/bridge.dart/api.dart';
import 'package:app/src/state/studio_controller.dart';
import 'package:app/src/ui/editor/production_panel.dart';
import 'package:app/src/ui/canvas/canvas_view.dart';
import 'package:app/src/coords.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

import 'studio_controller_test.dart' show CountingEngine;

class _Orders extends CountingEngine {
  (BigInt, double, double)? rally;
  (String, double, double)? order;

  @override
  Future<bool> setRallyPoint(BigInt building, double x, double y) async {
    rally = (building, x, y);
    return true;
  }

  @override
  Future<void> handleInput(String type, double x, double y) async {
    order = (type, x, y);
  }
}

class _ProductionController extends StudioController {
  _ProductionController(CountingEngine engine) : super(engine: engine, isWeb: true);

  @override
  List<ProductionOption> productionOptionsForDef(String defId) => [
    ProductionOption(
      defId: defId == 'hq' ? 'vanguard_worker' : 'infantry',
      name: defId == 'hq' ? 'Harvester' : 'Infantry',
      costGold: 50,
      costAether: 0,
      supply: 1,
      buildTime: 6,
    ),
  ];
}

void main() {
  testWidgets('switching producers updates recruits and preserves map selection', (
    tester,
  ) async {
    final engine = _Orders();
    final c = _ProductionController(engine)
      ..isGameMode = true
      ..playerGold = 500
      ..supply = engine.supplyStateValue
      ..buildings = [
        for (final id in [1, 2])
          BuildingState(
            entityBits: BigInt.from(id),
            defId: id == 1 ? 'hq' : 'barracks',
            name: id == 1 ? 'Headquarters' : 'Barracks',
            queued: const [],
            progress: 0,
            hp: 100,
            maxHp: 100,
          ),
      ];
    addTearDown(c.dispose);
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: SizedBox(height: 203, child: ProductionPanel(controller: c)),
        ),
      ),
    );
    expect(find.text('Train Harvester'), findsOneWidget);
    await tester.tap(find.byType(DropdownButton<BigInt>));
    await tester.pumpAndSettle();
    await tester.tap(find.textContaining('Barracks').last);
    await tester.pumpAndSettle();
    expect(find.text('Train Infantry'), findsOneWidget);
    expect(find.text('Train Harvester'), findsNothing);
    expect(c.selectedUnits, isEmpty);
  });

  testWidgets('training controls stay fixed as the queue fills', (tester) async {
    final c = _ProductionController(_Orders())..isGameMode = true;
    addTearDown(c.dispose);
    Future<void> draw(int count) async {
      c.buildings = [
        BuildingState(
          entityBits: BigInt.one,
          defId: 'barracks',
          name: 'Barracks',
          queued: List.filled(
            count,
            const QueueEntry(
              defId: 'infantry',
              name: 'Infantry',
              remaining: 3,
              buildTime: 5,
            ),
          ),
          progress: 0,
          hp: 500,
          maxHp: 500,
        ),
      ];
      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: SizedBox(height: 203, child: ProductionPanel(controller: c)),
          ),
        ),
      );
    }

    await draw(0);
    final train = find.textContaining('Train Infantry');
    final before = tester.getRect(train);
    await draw(12);
    expect(tester.getRect(train), before);
    expect(find.text('×12  '), findsOneWidget);
    expect(tester.takeException(), isNull);
  });

  testWidgets('selected producer leads recruitment and Train queues its unit', (
    tester,
  ) async {
    final engine = _Orders();
    final controller = _ProductionController(engine);
    addTearDown(controller.dispose);
    controller
      ..playerGold = 500
      ..buildableStructures = const [
        ProductionOption(
          defId: 'vanguard_supply_depot',
          name: 'Supply Depot',
          costGold: 100,
          costAether: 0,
          supply: 10,
          buildTime: 15,
        ),
        ProductionOption(
          defId: 'vanguard_refinery',
          name: 'Refinery',
          costGold: 200,
          costAether: 0,
          supply: 0,
          buildTime: 18,
        ),
      ]
      ..supply = engine.supplyStateValue
      ..buildings = [
        for (final id in [1, 2])
          BuildingState(
            entityBits: BigInt.from(id),
            defId: id == 2 ? 'hq' : 'barracks',
            name: id == 2 ? 'Headquarters' : 'Barracks',
            queued: const [],
            progress: 0,
            hp: 100,
            maxHp: 100,
          ),
      ]
      ..units = [
        UnitBridge(
          id: BigInt.two,
          defId: 'hq',
          isSelected: true,
          alliance: 0,
          x: 0,
          y: 0,
          colorR: 0,
          colorG: 0,
          colorB: 0,
          speed: 0,
          hp: 100,
          maxHp: 100,
          goldRemaining: 0,
          resourceType: 0,
          resourceRemaining: 0,
        ),
      ];
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: SizedBox(width: 260, child: ProductionPanel(controller: controller)),
        ),
      ),
    );
    expect(
      tester.getTopLeft(find.text('Headquarters')).dy,
      lessThan(tester.getTopLeft(find.text('Barracks')).dy),
    );
    expect(find.text('Build Supply Depot +10 supply · 100g'), findsOneWidget);
    expect(find.text('Build Refinery · 200g'), findsOneWidget);
    expect(find.textContaining('set a rally flag'), findsOneWidget);
    await tester.tap(find.text('Train Harvester · 50g · 1 supply'));
    await tester.pump();
    expect(engine.queuedUnits, ['vanguard_worker']);
    controller.initialized = true;
    engine.buildingsValue = controller.buildings;
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(body: CanvasView(controller: controller)),
      ),
    );
    await tester.tapAt(
      const Offset(400, 300),
      kind: PointerDeviceKind.mouse,
      buttons: kSecondaryMouseButton,
    );
    await tester.pump();
    expect(engine.rally, (BigInt.two, 0.0, 0.0));
    expect(engine.order, isNull);
    controller.beginPlacingStructure(controller.buildableStructures.first);
    await tester.tapAt(
      const Offset(350, 300),
      kind: PointerDeviceKind.mouse,
      buttons: kSecondaryMouseButton,
    );
    expect(controller.pendingStructure, isNull);
    expect(engine.placementAttempts, 0);
    controller.units = [];
    await tester.tapAt(
      const Offset(500, 300),
      kind: PointerDeviceKind.mouse,
      buttons: kSecondaryMouseButton,
    );
    await tester.pump();
    // An 800x600 canvas keeps the view's area, so it is √(4/3) wider.
    expect(engine.order!.$1, 'move');
    expect(engine.order!.$2, closeTo(0.25 * math.sqrt(4 / 3), 1e-6));
    expect(engine.order!.$3, closeTo(0, 1e-6));
    await tester.pumpWidget(const SizedBox());
  });

  test('clicking elevated terrain inverts the same projection as the labels', () {
    final heights = List.filled(MapGrid.cellCount, 0.45);
    const size = Size(900, 500);
    const camera = Offset(-0.5, -0.6);
    const rift = Offset(-0.76, -0.80);
    final pixel = WorldCoords.worldToPixel(
      rift,
      size,
      camera,
      0.4,
      z: 0.45 * WorldCoords.terrainScale,
    );
    final flat = WorldCoords.pixelToWorld(pixel, size, camera, 0.4);
    expect((WorldCoords.terrainPoint(flat, heights) - rift).distance, lessThan(1e-6));
  });
}
