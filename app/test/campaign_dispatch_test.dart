import 'dart:convert';
import 'dart:io';

import 'package:app/src/data/authoring_models.dart';
import 'package:app/src/engine/game_engine.dart';
import 'package:app/src/state/studio_controller.dart';
import 'package:app/src/ui/game/mission_overlay.dart';
import 'package:app/src/ui/game/portraits.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

import 'studio_controller_test.dart' show CountingEngine;

void main() {
  testWidgets('Causeway directs crews to the deck while the convoy waits', (
    tester,
  ) async {
    await tester.binding.setSurfaceSize(const Size(800, 320));
    addTearDown(() => tester.binding.setSurfaceSize(null));
    final doc = jsonDecode(
      File('../native/content/missions/mission_7.json').readAsStringSync(),
    );
    final goals = doc['objectives'] as List;
    final c = StudioController(engine: CountingEngine(), isWeb: true)
      ..isGameMode = true
      ..gameStatus = 'PLAYING'
      ..missionId = doc['id']
      ..missionMarkers = [
        for (final o in goals)
          if (o['x'] != null)
            MissionMarker.fromJson({...o as Map<String, dynamic>, 'kind': o['type']}),
      ]
      ..objectives = [
        for (final o in goals)
          ObjectiveView(
            label: o['label'],
            complete: false,
            fraction: 0,
            detail: o['after'] == null ? '' : 'waiting',
          ),
      ];
    addTearDown(c.dispose);
    c.radio.receive(
      '[Brood-Seer] We are one traveler. Your king copied our call home. His pumps tear our young away. Stop them, little committee.',
    );
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(body: MissionOverlay(controller: c)),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.byType(ChapterArt), findsOneWidget);
    final locator = find.byIcon(Icons.my_location).first;
    expect(
      tester.getCenter(locator).dx,
      lessThan(tester.getTopLeft(find.byType(RadioCard)).dx),
    );
    await tester.tap(locator);
    await tester.pump();
    expect(c.camX, closeTo(goals[3]['x'], .001));
  });
}
