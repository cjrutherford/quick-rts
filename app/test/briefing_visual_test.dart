import 'package:app/src/data/project_store.dart';
import 'package:app/src/engine/game_engine.dart';
import 'package:app/src/state/studio_controller.dart';
import 'package:app/src/ui/game/briefing.dart';
import 'package:app/src/ui/game/outcome_overlay.dart';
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
        briefing: 'Briefing $i\n\nHold the crossing.',
        debriefing: 'Dispatch $i',
        recon: 'Recon $i',
        objectives: const ['Defend'],
        seconds: 60,
        requires: i == 0 ? const [] : const ['m0'],
      ),
  ];
}

void main() {
  testWidgets('base loss explains why surviving troops cannot continue', (tester) async {
    final c = _Controller()
      ..missionId = 'm0'
      ..briefingVisible = false
      ..gameStatus = 'DEFEAT'
      ..objectives = const [
        ObjectiveView(
          label: 'Hold the pass',
          complete: true,
          fraction: 1,
          detail: '',
          headquartersLost: true,
        ),
      ];
    await c.refreshCampaign();
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: Stack(children: [OutcomeOverlay(controller: c)]),
        ),
      ),
    );
    expect(find.text('Headquarters destroyed'), findsOneWidget);
    expect(find.textContaining('repair the headquarters'), findsOneWidget);
    expect(find.text('Campaign list'), findsOneWidget);
    expect(find.text('Victory'), findsNothing);
  });

  testWidgets('truck loss gives repair advice and a way back on compact screens', (
    tester,
  ) async {
    await tester.binding.setSurfaceSize(const Size(340, 280));
    addTearDown(() => tester.binding.setSurfaceSize(null));
    final c = _Controller()
      ..missionId = 'm0'
      ..briefingVisible = false
      ..gameStatus = 'DEFEAT'
      ..objectives = const [
        ObjectiveView(
          label: 'Cover the truck',
          complete: false,
          fraction: 0,
          detail: 'Convoy destroyed · 0/65s',
        ),
      ];
    await c.refreshCampaign();
    await tester.pumpWidget(
      MaterialApp(
        theme: buildStudioTheme(),
        home: Scaffold(
          body: Stack(children: [OutcomeOverlay(controller: c)]),
        ),
      ),
    );
    expect(find.text('Convoy lost'), findsOneWidget);
    expect(find.textContaining('repair it'), findsOneWidget);
    await tester.ensureVisible(find.text('Campaign list'));
    await tester.tap(find.text('Campaign list'));
    expect(c.briefingVisible, isTrue);
  });

  testWidgets('Next opens the requested briefing before the clock starts', (
    tester,
  ) async {
    final c = _Controller();
    await c.refreshCampaign();
    c.missionId = 'm1';
    c.project.campaignCompleted = ['m0', 'm1', 'm2'];
    c.isPlaying = false;
    await c.advanceCampaign();
    expect(c.briefingVisible, isTrue);
    expect(c.isPlaying, isFalse);
    await tester.pumpWidget(MaterialApp(home: BriefingScreen(controller: c)));
    await tester.pumpAndSettle();
    expect(find.text('Briefing 2'), findsOneWidget);
    expect(find.text('Recon 2'), findsOneWidget);
    expect(find.text('Replay briefing'), findsOneWidget);
    expect(find.byTooltip('Stop briefing'), findsOneWidget);
  });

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
      expect(c.veteranWaves, isFalse);
      await tester.tap(find.text('Veteran waves'));
      await tester.pumpAndSettle();
      expect(c.veteranWaves, isTrue);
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

  testWidgets('resume opens the next unfinished briefing and shows its field orders', (
    tester,
  ) async {
    final c = _Controller();
    c.project.campaignCompleted = ['m0'];
    await tester.pumpWidget(MaterialApp(home: BriefingScreen(controller: c)));
    await tester.pumpAndSettle();
    expect(find.text('Briefing 1'), findsOneWidget);
    expect(find.text('FIELD ORDERS'), findsOneWidget);
    expect(find.text('Hold the crossing.'), findsOneWidget);
  });

  testWidgets('a draft victory shows its own dispatch without unlocking chapters', (
    tester,
  ) async {
    final c = _Controller();
    await c.refreshCampaign();
    c.missionId = 'm0';
    c.isPlaytestingCustomMission = true;
    c.missionDraft.debriefing = 'Draft dispatch';
    c.onMissionVictory();
    expect(c.project.campaignCompleted, isEmpty);
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: Stack(children: [MissionCompleteScreen(controller: c)]),
        ),
      ),
    );
    expect(find.text('Draft dispatch'), findsOneWidget);
    expect(find.text('Return to Studio'), findsOneWidget);
    expect(find.text('Dispatch 0'), findsNothing);
  });
}
