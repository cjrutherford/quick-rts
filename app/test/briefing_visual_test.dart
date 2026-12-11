import 'package:app/src/data/project_store.dart';
import 'package:app/src/data/authoring_models.dart';
import 'package:app/src/engine/game_engine.dart';
import 'package:app/src/state/studio_controller.dart';
import 'package:app/src/ui/game/briefing.dart';
import 'package:app/src/ui/shared.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

class _MemoryProject extends ProjectStore {
  _MemoryProject(super.engine);
  @override
  bool get isSupported => false;
}

class _Controller extends StudioController {
  _Controller() : super(engine: _Campaign(), isWeb: true);
  @override
  ProjectStore get project => _project;
  late final _project = _MemoryProject(engine);
}

class _Campaign extends GameEngine {
  @override
  Future<String> activeCampaignMetaJson() async => '';

  @override
  Future<List<MissionBrief>> missionList() async => [
    for (var i = 0; i < 10; i++)
      MissionBrief(
        index: i,
        id: 'm$i',
        name: 'Mission ${i + 1}: Pass $i',
        summary: 'Hold the pass',
        briefing: 'Briefing $i',
        objectives: const ['Defend'],
        seconds: 60,
        requires: i == 0 ? const [] : const ['m0'],
      ),
  ];
}

void main() {
  for (final size in [
    const Size(1280, 720),
    const Size(720, 620),
    const Size(390, 740),
  ]) {
    testWidgets('Mission previews preserve locks at $size', (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = size;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);
      final c = _Controller();
      await tester.pumpWidget(
        MaterialApp(
          theme: buildStudioTheme(),
          home: BriefingScreen(controller: c),
        ),
      );
      await tester.pumpAndSettle();
      expect(find.text('Guided Basic Training'), findsOneWidget);
      if (size.width == 1280) expect(find.text('Pass 9').hitTestable(), findsOneWidget);
      await tester.ensureVisible(find.text('Pass 1'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Pass 1'));
      await tester.pumpAndSettle();
      expect(find.text('Briefing 1'), findsOneWidget);
      expect(
        tester
            .widget<FilledButton>(find.widgetWithText(FilledButton, 'Locked'))
            .onPressed,
        isNull,
      );
    });
  }

  testWidgets('Alerts replace the unit radio styling', (tester) async {
    final c = StudioController(isWeb: true)
      ..unitDefinitions = [
        UnitDefModel.fromJson({
          'id': 'scout',
          'name': 'Scout',
          'barks': {
            'move': ['On it.'],
          },
        }),
      ];
    c.showBark('order_move', 'scout');
    Future<void> render() => tester.pumpWidget(
      MaterialApp(
        home: Scaffold(body: ObjectivePanel(controller: c)),
      ),
    );
    await render();
    expect(find.byIcon(Icons.graphic_eq), findsOneWidget);
    expect(find.text('Scout: On it.'), findsOneWidget);
    c.missionMessage = 'Incoming wave';
    await render();
    expect(find.byIcon(Icons.campaign_outlined), findsOneWidget);
    expect(find.byIcon(Icons.graphic_eq), findsNothing);
  });
}
