import 'dart:convert';
import 'dart:io';

import 'package:app/src/data/authoring_models.dart';
import 'package:app/src/engine/game_engine.dart';
import 'package:app/src/state/studio_controller.dart';
import 'package:app/src/rust/bridge.dart/api.dart' show UnitBridge;
import 'package:app/src/ui/game/iron_pass.dart';
import 'package:app/src/ui/game/mission_overlay.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

import 'studio_controller_test.dart' show CountingEngine;

void main() {
  final doc = jsonDecode(
    File('../native/content/missions/mission_1.json').readAsStringSync(),
  );
  final objectives = doc['objectives'] as List;
  final labels = [for (final o in objectives) o['label'] as String];
  final kael = (doc['triggers'] as List).firstWhere(
    (e) => (e['text'] ?? '').startsWith('[Archon Kael]'),
  );
  test('Kael diverts the Swarm before the first actual attack', () {
    final wave = (doc['triggers'] as List).firstWhere((e) => e['action'] == 'spawn_wave');
    expect(kael['at_second'], lessThan(wave['at_second']));
    expect(wave['label'], startsWith('[Scout Lyric]'));
    expect(objectives[0]['operation']['squad'], 'vanguard_howitzer');
    expect(objectives[3]['after'], labels[1]);
    expect(objectives[3]['landmark'], 'truck');
  });

  for (final size in [
    const Size(1400, 501),
    const Size(800, 320),
    const Size(390, 520),
  ]) {
    testWidgets(
      'Iron Pass dispatch survives mute and independent objective order at $size',
      (tester) async {
        await tester.binding.setSurfaceSize(size);
        addTearDown(() => tester.binding.setSurfaceSize(null));
        final c = StudioController(engine: CountingEngine(), isWeb: true)
          ..isGameMode = true
          ..fieldScale = doc['field_scale']
          ..gameStatus = 'PLAYING'
          ..missionId = doc['id']
          ..missionMarkers = [
            for (final o in objectives)
              MissionMarker.fromJson({...o as Map<String, dynamic>, 'kind': o['type']}),
          ];
        addTearDown(c.dispose);
        Future<void> render(Set<int> done, {String status = ''}) async {
          c.objectives = [
            for (final (i, label) in labels.indexed)
              ObjectiveView(
                label: label,
                complete: done.contains(i),
                fraction: done.contains(i) ? 1 : 0,
                detail: i == 3 ? status : '',
              ),
          ];
          await tester.pumpWidget(
            MaterialApp(
              home: Scaffold(body: MissionOverlay(controller: c)),
            ),
          );
          await tester.pumpAndSettle();
          expect(tester.takeException(), isNull);
        }

        await render({}, status: 'waiting');
        expect(find.textContaining('3 to the outpost'), findsOneWidget);
        await tester.tap(find.byType(GateBoard));
        await tester.pump();
        expect(c.camX, closeTo(-.2, .001));
        c.missionVoice.enabled = false;
        c.missionVoice.start(c.objectives);
        c.missionVoice.update(c.objectives, kael['text'], 'PLAYING');
        await render({0});
        expect(find.text('Archon Kael'), findsOneWidget);
        expect(find.text('Kael diverted the Swarm here.'), findsOneWidget);
        expect(
          tester.getBottomLeft(find.byType(GateBoard)).dy,
          lessThanOrEqualTo(tester.getTopLeft(find.byType(ObjectiveTracker)).dy),
        );
        await tester.tap(find.textContaining('Send 2 west'));
        await tester.pump();
        expect(c.camX, closeTo(-.73, .001));
        c.dismissRadio();
        await render({0, 2});
        expect(find.textContaining('Pine Patrol guards'), findsOneWidget);
        c.units = [
          UnitBridge(
            id: BigInt.one,
            x: -.06,
            y: .48,
            colorR: 0,
            colorG: 1,
            colorB: 1,
            speed: 0,
            isSelected: false,
            hp: 540,
            maxHp: 540,
            alliance: 0,
            goldRemaining: 0,
            resourceType: 0,
            resourceRemaining: 0,
            defId: 'vanguard_supply_truck',
          ),
        ];
        await render({
          0,
          1,
        }, status: 'Truck 540/540 HP · Needs cover · 2 / 3 escorts · 10/65s');
        expect(find.textContaining('right-click Six'), findsOneWidget);
        expect(c.pendingMarkers.firstWhere((m) => m.kind == 'escort').x, -.06);
        await render({
          0,
          1,
        }, status: 'Truck 540/540 HP · Rolling · 3 / 3 escorts · 10/65s');
        expect(find.text('Watch the east road'), findsOneWidget);
        await tester.tap(find.byType(GateBoard));
        await tester.pump();
        expect(c.camX, closeTo(-.06, .001));
        expect(c.camZoom, closeTo(4.2, .001));
        await render({1}, status: 'Truck 80/540 HP · Send a gatherer · 10/65s');
        expect(find.textContaining('repair Six'), findsOneWidget);
        await render({1, 3});
        expect(find.textContaining('Six is safe'), findsOneWidget);
        c.isPlaytestingCustomMission = true;
        await render({1, 3});
        expect(find.byType(GateBoard), findsNothing);
      },
    );
  }
}
