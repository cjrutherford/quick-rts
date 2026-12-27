import 'dart:convert';
import 'dart:io';

import 'package:app/src/data/player_save.dart';
import 'package:app/src/data/project_store.dart';
import 'package:app/src/data/save_store.dart';
import 'package:app/src/data/save_store_io.dart';
import 'package:app/src/engine/game_engine.dart';
import 'package:flutter_test/flutter_test.dart';

class _UnavailableSaveStore implements SaveStore {
  @override
  String get description => 'unavailable';
  @override
  Future<PlayerSave> load() async => PlayerSave();
  @override
  Future<bool> save(PlayerSave save) async => false;
}

void main() {
  test(
    'rescues survive relaunch, are scoped to the campaign and clear on reset',
    () {
      final save = PlayerSave()..setCompleted('road', ['convoy']);
      save.rememberCrews('road', ['tank_crew', 'tank_crew']);
      final restored = PlayerSave.tryParse(save.encode());
      expect(restored.veteranFlags('road'), {'tank_crew'});
      expect(restored.veteranFlags('other'), isEmpty);
      final mission = MissionBrief(
        index: 4,
        id: 'farm',
        name: 'Farm',
        summary: '',
        briefing: '',
        objectives: const [],
        seconds: 0,
        requires: const [],
        operations: const {
          'Farm': {'veteran': 'tank_crew'},
        },
      );
      final doc = jsonDecode(
        '{"objectives":[{"operation":{"veteran":"tank_crew"}},{"operation":{"veteran":"pilots"}}]}',
      );
      final flags = restored.veteranFlags('road');
      expect(mission.hasReturningCrew(flags), isTrue);
      mission.applyVeterans(doc, flags);
      expect(doc['objectives'][0]['operation']['veteran_present'], isTrue);
      expect(doc['objectives'][1]['operation']['veteran_present'], isNull);
      restored.setCompleted('road', []);
      restored.setCompleted('road', ['convoy']);
      expect(restored.veteranFlags('road'), isEmpty);
    },
  );

  group('PlayerSave', () {
    test('JSON round trip', () {
      final s =
          PlayerSave(tutorialDone: true, settings: {'soundEnabled': false})
            ..setCompleted('vanguard_chronicles', ['m1', 'm2'])
            ..setCompleted('custom_a', ['x']);
      final back = PlayerSave.parseStrict(s.encode())!;
      expect(back.profileId, s.profileId);
      expect(back.tutorialDone, isTrue);
      expect(back.completed('vanguard_chronicles'), ['m1', 'm2']);
      expect(back.completed('custom_a'), ['x']);
      expect(back.settings['soundEnabled'], false);
      expect(s.toJson()['format'], 'RTSSAVE1');
      expect(s.toJson()['version'], 1);
    });

    test('unknown fields are preserved', () {
      final m = PlayerSave().toJson()..['futureThing'] = {'a': 1};
      final back = PlayerSave.parseStrict(jsonEncode(m))!;
      expect(back.toJson()['futureThing'], {'a': 1});
    });

    test('garbage degrades to a fresh save', () {
      for (final raw in [
        null,
        '',
        'nope',
        '[]',
        '{"format":"X"}',
        '{"format":"RTSSAVE1","version":"1"}',
      ]) {
        final s = PlayerSave.tryParse(raw);
        expect(s.campaigns, isEmpty);
        expect(s.tutorialDone, isFalse);
      }
    });

    test('tolerates malformed campaign entries', () {
      final raw = jsonEncode({
        'format': 'RTSSAVE1',
        'version': 1,
        'campaigns': {
          'ok': {
            'completed': ['a', 3, 'a'],
          },
          'bad': 'x',
          'worse': {'completed': 'no'},
        },
        'updatedAt': 'not a date',
      });
      final s = PlayerSave.parseStrict(raw)!;
      expect(s.completed('ok'), ['a']);
      expect(s.campaigns.keys, ['ok']);
    });

    test('strict parse rejects wrong format and newer versions', () {
      String? err;
      expect(
        PlayerSave.parseStrict(
          '{"format":"OTHER","version":1}',
          onError: (m) => err = m,
        ),
        isNull,
      );
      expect(err, contains('format'));
      expect(
        PlayerSave.parseStrict(
          '{"format":"RTSSAVE1","version":99}',
          onError: (m) => err = m,
        ),
        isNull,
      );
      expect(err, contains('newer'));
      expect(PlayerSave.parseStrict('{"format":"RTSSAVE1"}'), isNull);
    });
  });

  group('MemorySaveStore', () {
    test('persists across load', () async {
      final store = MemorySaveStore();
      expect((await store.load()).campaigns, isEmpty);
      await store.save(PlayerSave()..setCompleted('c', ['m']));
      expect((await store.load()).completed('c'), ['m']);
    });
  });

  group('FileSaveStore', () {
    test(
      'atomic write round trip in a temp dir; corrupt file loads fresh',
      () async {
        final dir = await Directory.systemTemp.createTemp('rts_save_test');
        addTearDown(() => dir.delete(recursive: true));
        final store = FileSaveStore('${dir.path}/sub/save.json');
        expect(await store.save(PlayerSave(tutorialDone: true)), isTrue);
        expect((await store.load()).tutorialDone, isTrue);
        expect(File('${dir.path}/sub/save.json.tmp').existsSync(), isFalse);
        await File('${dir.path}/sub/save.json').writeAsString('{{{');
        expect((await store.load()).tutorialDone, isFalse);
      },
    );

    test('default path per platform', () {
      expect(
        defaultSavePath(
          env: {'HOME': '/h', 'XDG_DATA_HOME': '/x'},
          os: 'linux',
        ),
        '/x/quick-rts/save.json',
      );
      expect(
        defaultSavePath(env: {'HOME': '/h'}, os: 'linux'),
        '/h/.local/share/quick-rts/save.json',
      );
      expect(
        defaultSavePath(env: {'HOME': '/h'}, os: 'macos'),
        '/h/Library/Application Support/quick-rts/save.json',
      );
      expect(
        defaultSavePath(env: {'APPDATA': r'C:\A'}, os: 'windows'),
        r'C:\A\quick-rts\save.json',
      );
    });
  });

  group('ProjectStore progress', () {
    test(
      'reset reports storage failure instead of claiming persistence',
      () async {
        final p = ProjectStore(
          GameEngine(),
          saveStore: _UnavailableSaveStore(),
        );
        await p.loadSave();
        p.campaignCompleted = ['m1'];
        expect(await p.resetCampaignProgress(p.activeCampaignId), isFalse);
        expect(p.campaignCompleted, isEmpty);
        expect(p.lastSavePersisted, isFalse);
      },
    );
    test(
      'reset clears only the chosen campaign and persists returning crews',
      () async {
        final mem = MemorySaveStore();
        final p = ProjectStore(GameEngine(), saveStore: mem);
        await p.loadSave();
        p.save.setCompleted('vanguard_chronicles', ['m1']);
        p.save.rememberCrews('vanguard_chronicles', ['pilots']);
        p.save.setCompleted('custom', ['c1']);
        p.save.rememberCrews('custom', ['veterans']);
        p.save.settings['soundEnabled'] = false;
        p.tutorialDone = true;
        expect(await p.resetCampaignProgress('vanguard_chronicles'), isTrue);
        final restored = PlayerSave.tryParse(mem.raw);
        expect(restored.completed('vanguard_chronicles'), isEmpty);
        expect(restored.veteranFlags('vanguard_chronicles'), isEmpty);
        expect(restored.completed('custom'), ['c1']);
        expect(restored.veteranFlags('custom'), {'veterans'});
        expect(restored.settings['soundEnabled'], false);
        expect(restored.tutorialDone, isTrue);
      },
    );

    test('per-campaign progress and persistence', () async {
      final mem = MemorySaveStore();
      final p = ProjectStore(GameEngine(), saveStore: mem);
      await p.loadSave();
      p.campaignCompleted = ['m1'];
      p.activeCampaignId = 'custom';
      expect(p.campaignCompleted, isEmpty);
      p.campaignCompleted = ['c1'];
      await p.persistCampaign();
      final back = PlayerSave.tryParse(mem.raw);
      expect(back.completed('custom'), ['c1']);
      expect(back.completed('vanguard_chronicles'), ['m1']);
    });

    test(
      'legacy project.json progress is merged, then dropped from project.json',
      () async {
        final dir = await Directory.systemTemp.createTemp('rts_proj_test');
        addTearDown(() => dir.delete(recursive: true));
        await File('${dir.path}/project.json').writeAsString(
          jsonEncode({
            'projectName': 'p',
            'scenes': [],
            'assets': [],
            'campaignCompleted': ['m1', 'm2'],
            'tutorialDone': true,
          }),
        );
        final mem = MemorySaveStore(
          (PlayerSave()..setCompleted('vanguard_chronicles', ['m2', 'm3']))
              .encode(),
        );
        final p = ProjectStore(GameEngine(), saveStore: mem);
        expect(await p.load(dir.path), isTrue);
        expect(p.campaignCompleted.toSet(), {'m1', 'm2', 'm3'});
        expect(p.tutorialDone, isTrue);
        expect(
          PlayerSave.tryParse(mem.raw).completed('vanguard_chronicles').toSet(),
          {'m1', 'm2', 'm3'},
        );
        await p.registerAsset(
          name: 'a',
          path: 'a.png',
          type: 't',
          description: 'd',
        );
        final json =
            jsonDecode(await File('${dir.path}/project.json').readAsString())
                as Map;
        expect(json.containsKey('campaignCompleted'), isFalse);
        expect(json.containsKey('tutorialDone'), isFalse);
      },
    );

    test('export/import round trip and rejection', () async {
      final a = ProjectStore(GameEngine(), saveStore: MemorySaveStore());
      await a.loadSave();
      a.campaignCompleted = ['m1'];
      a.tutorialDone = true;
      final json = await a.exportSave();

      final mem = MemorySaveStore();
      final b = ProjectStore(GameEngine(), saveStore: mem);
      expect(await b.importSave(json), isNull);
      expect(b.campaignCompleted, ['m1']);
      expect(b.tutorialDone, isTrue);
      expect(PlayerSave.tryParse(mem.raw).completed('vanguard_chronicles'), [
        'm1',
      ]);

      expect(await b.importSave('{"format":"nope","version":1}'), isNotNull);
      expect(b.campaignCompleted, ['m1']);
    });
  });
}
