import 'package:app/src/rust/bridge.dart/api.dart';
import 'package:app/src/state/studio_controller.dart';
import 'package:app/src/ui/editor/production_panel.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

import 'studio_controller_test.dart' show CountingEngine;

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
  testWidgets('selected producer leads recruitment and Train queues its unit', (
    tester,
  ) async {
    final engine = CountingEngine();
    final controller = _ProductionController(engine);
    addTearDown(controller.dispose);
    controller
      ..playerGold = 50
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
    await tester.tap(find.text('Train Harvester · 50g'));
    await tester.pump();
    expect(engine.queuedUnits, ['vanguard_worker']);
  });
}
