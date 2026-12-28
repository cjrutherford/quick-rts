import 'dart:convert';
import 'dart:io';

import 'package:app/src/audio/voice_clips.dart';
import 'package:app/src/data/authoring_models.dart';
import 'package:app/src/data/project_store.dart';
import 'package:app/src/engine/game_engine.dart';
import 'package:app/src/state/studio_controller.dart';
import 'package:app/src/ui/editor/mission_campaign_tab.dart';
import 'package:app/src/ui/shared.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

class _Catalogue extends GameEngine {
  int? missing;

  @override
  Future<List<MissionBrief>> missionList() async {
    final chapters = <MissionBrief>[];
    for (var i = 0; i < 10; i++) {
      final doc = jsonDecode(await missionDocumentJson(i));
      chapters.add(
        MissionBrief(
          index: i,
          id: doc['id'],
          name: doc['name'],
          summary: doc['summary'],
          briefing: doc['briefing'],
          objectives: const [],
          seconds: 0,
          requires: const [],
        ),
      );
    }
    return chapters;
  }

  @override
  Future<String> missionDocumentJson(int index) async => index == missing
      ? ''
      : File('../native/content/missions/mission_${index + 1}.json').readAsStringSync();
}

class _Memory extends ProjectStore {
  _Memory(super.engine);
  @override
  bool get isSupported => false;
}

class _Studio extends StudioController {
  _Studio(_Catalogue engine) : super(engine: engine, isWeb: true);
  @override
  ProjectStore get project => _project;
  late final _project = _Memory(engine);
}

void main() {
  test('every spoken Vanguard order has a recorded clip', () {
    final data = jsonDecode(File('../native/content/units.json').readAsStringSync());
    for (final unit in data['units']) {
      if (unit['faction'] != 'vanguard' || unit['barks'] == null) continue;
      for (final entry in (unit['barks'] as Map).entries) {
        if (entry.key == 'select') continue;
        for (final line in entry.value) {
          final key = "${unit['id']}|$line";
          final clip = voiceClips[key];
          expect(clip, isNotNull, reason: key);
          expect(File('assets/voices/$clip.mp3').lengthSync(), greaterThan(0));
        }
      }
    }
  });

  test('replacing a prerequisite preserves timers and both sets of dialogue', () async {
    final doc = jsonDecode(await _Catalogue().missionDocumentJson(0));
    final draft = MissionDraft.fromMissionDocument(doc);
    final hold = draft.objectives[1];
    final other = draft.objectives.first.label;
    final original = hold.label;
    final lines = Map.of(draft.world['reactions'] as Map);
    draft.renameObjective(hold, '');
    expect(hold.labelError, isNotNull);
    draft.renameObjective(hold, other);
    expect(hold.labelError, isNotNull);
    expect(draft.world['reactions'], lines);
    draft.renameObjective(hold, 'Hold until dawn');
    expect(hold.labelError, isNull);
    expect(draft.objectives.last.after, 'Hold until dawn');
    expect(draft.world['reactions']['Hold until dawn'], lines[original]);
    expect(draft.world['stakes']['Hold until dawn'], isNotEmpty);
    expect(draft.world['reactions'][other], lines[other]);
  });

  test(
    'all campaign paragraphs have audio and location orders have scenery or a target',
    () async {
      final engine = _Catalogue();
      for (var i = 0; i < 10; i++) {
        final doc = jsonDecode(await engine.missionDocumentJson(i));
        for (final paragraph in (doc['briefing'] as String).split(RegExp(r'\n\s*\n'))) {
          final clip = voiceClips[paragraph.trim()];
          expect(clip, isNotNull, reason: paragraph);
          expect(File('assets/voices/$clip.mp3').lengthSync(), greaterThan(0));
        }
        expect(doc['world']['recon'], isNotEmpty);
        void checkRadio(String? raw) {
          if (raw == null || raw.isEmpty) return;
          final line = raw.split('] ').last;
          final id = voiceClips[line];
          expect(id, isNotNull, reason: raw);
          expect(File('assets/voices/$id.mp3').lengthSync(), greaterThan(0));
        }

        for (final event in doc['triggers']) {
          checkRadio(event['text'] ?? event['label']);
        }
        for (final o in doc['objectives']) {
          checkRadio(o['operation']?['radio']);
          checkRadio(o['operation']?['veteran_radio']);
          final reply = (doc['world']['reactions'][o['label']] as String)
              .split('] ')
              .last;
          final clip = voiceClips[reply];
          expect(clip, isNotNull, reason: reply);
          expect(File('assets/voices/$clip.mp3').lengthSync(), greaterThan(0));
          final reason = doc['world']['stakes'][o['label']] as String;
          expect(reason.trim(), isNotEmpty);
          final audio = voiceClips[reason];
          expect(audio, isNotNull, reason: reason);
          expect(File('assets/voices/$audio.mp3').lengthSync(), greaterThan(0));
          if (!const {'reach', 'hold_zone', 'escort'}.contains(o['type'])) continue;
          expect(
            o['landmark'] ?? o['operation']?['destroy'],
            isNotEmpty,
            reason: o['label'],
          );
        }
      }
    },
  );

  test('all ten chapters preserve story, objectives and every wave group', () async {
    final engine = _Catalogue()..missing = 5;
    final studio = _Studio(engine);
    expect(await studio.copyCampaignChapters(), isNotNull);
    expect(studio.campaignDraft.missions, isEmpty);
    engine.missing = null;
    expect(await studio.copyCampaignChapters(), isNull);
    expect(studio.campaignDraft.missions, hasLength(10));
    expect(await studio.copyCampaignChapters(), isNotNull);
    for (final doc in studio.campaignDraft.missions) {
      final draft = MissionDraft.fromMissionDocument(doc);
      final meta = jsonDecode(draft.toMetaJson());
      for (final event in doc['triggers']) {
        for (final spawn in event['wave']?['spawns'] ?? []) {
          spawn['count'] ??= 1;
          spawn['spread'] ??= 0;
        }
      }
      expect(meta['field_scale'], doc['field_scale'] ?? 1.0);
      expect(draft.debriefing, isNotEmpty);
      for (final key in [
        'id',
        'name',
        'summary',
        'briefing',
        'debriefing',
        'objectives',
        'world',
        'escort',
        'triggers',
        'requires',
      ]) {
        expect(meta[key], doc[key], reason: '${doc["id"]} $key');
      }
    }
  });

  testWidgets('Studio lists the finale and copies all chapters into an empty draft', (
    tester,
  ) async {
    final studio = _Studio(_Catalogue());
    await tester.pumpWidget(
      MaterialApp(
        theme: buildStudioTheme(),
        home: Scaffold(
          body: SizedBox(width: 304, child: MissionCampaignTab(controller: studio)),
        ),
      ),
    );
    await tester.tap(find.text('Remix existing mission'));
    await tester.pumpAndSettle();
    expect(find.text('Mission 10: Crown of Ashvale'), findsOneWidget);
    await tester.tapAt(const Offset(5, 5));
    await tester.pumpAndSettle();
    await tester.tap(find.text('CAMPAIGN & RELEASE'));
    await tester.pumpAndSettle();
    final copy = find.textContaining('Copy 10 chapters');
    await tester.ensureVisible(copy);
    await tester.pumpAndSettle();
    await tester.tap(copy);
    await tester.pumpAndSettle();
    expect(studio.campaignDraft.missions, hasLength(10));
    expect(find.text('Siege of Iron Pass'), findsOneWidget);
    expect(copy, findsNothing);
  });

  testWidgets('Studio edits a multi-group assault without replacing its first group', (
    tester,
  ) async {
    await tester.binding.setSurfaceSize(const Size(304, 2200));
    addTearDown(() => tester.binding.setSurfaceSize(null));
    final studio = _Studio(_Catalogue());
    final wave = MissionTriggerDraft(action: 'spawn_wave', atSecond: 15);
    studio.missionDraft.triggers = [wave];
    await tester.pumpWidget(
      MaterialApp(
        theme: buildStudioTheme(),
        home: Scaffold(
          body: SizedBox(
            width: 320,
            child: ListenableBuilder(
              listenable: studio,
              builder: (_, _) => MissionCampaignTab(controller: studio),
            ),
          ),
        ),
      ),
    );
    final add = find.text('Add group to wave');
    await tester.tap(add);
    await tester.pumpAndSettle();
    expect(wave.groups, hasLength(2));
    final counts = find.widgetWithText(TextFormField, 'Count');
    await tester.enterText(counts.last, '7');
    expect(wave.groups.map((g) => g.count), [4, 7]);
    await tester.tap(find.byTooltip('Remove group').first);
    await tester.pumpAndSettle();
    expect(wave.groups.single.count, 7);
    expect(find.text('7'), findsOneWidget);
  });

  testWidgets('Studio authors terrain and patrols on a narrow panel', (tester) async {
    await tester.binding.setSurfaceSize(const Size(304, 2600));
    addTearDown(() => tester.binding.setSurfaceSize(null));
    final studio = _Studio(_Catalogue());
    await tester.pumpWidget(
      MaterialApp(
        theme: buildStudioTheme(),
        home: Scaffold(
          body: ListenableBuilder(
            listenable: studio,
            builder: (_, _) => MissionCampaignTab(controller: studio),
          ),
        ),
      ),
    );
    for (final action in [
      'Terrain & opponents',
      'Add enemy camp',
      'Camp 1 · Swarm',
      'Append patrol stop',
      'Add terrain feature',
      '1 · road',
    ]) {
      final button = find.text(action);
      await tester.ensureVisible(button);
      await tester.tap(button);
      await tester.pumpAndSettle();
    }
    await tester.enterText(
      find.widgetWithText(TextFormField, 'Recon • field notes'),
      'Watch the ford.',
    );
    final plan = jsonDecode(studio.missionDraft.toMetaJson())['world'];
    expect(plan['recon'], 'Watch the ford.');
    expect(plan['bases'].single['patrol'], hasLength(2));
    expect(plan['features'].single['kind'], 'road');
  });
}
