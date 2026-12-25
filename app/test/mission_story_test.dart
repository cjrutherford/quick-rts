import 'dart:convert';

import 'package:app/src/data/authoring_models.dart';
import 'package:app/src/data/project_store.dart';
import 'package:app/src/engine/game_engine.dart';
import 'package:app/src/state/liveries.dart';
import 'package:app/src/state/radio.dart';
import 'package:app/src/state/studio_controller.dart';
import 'package:app/src/ui/game/livery_picker.dart';
import 'package:app/src/ui/game/mission_overlay.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

Map<String, dynamic> _skin(String id, int side, String primary) => {
  'id': id,
  'name': 'Skin $id',
  'side': side,
  'story': 'Story of $id',
  'primary': primary,
  'hull': '#c0c0c0',
  'trim': '#806040',
  'pattern': 'camo',
  'finish': 'matte',
};

class _Engine extends GameEngine {
  @override
  Future<CameraMirror> focusCamera(double x, double y, double zoom) async =>
      CameraMirror(x, y, zoom, 1 / zoom);

  final sent = <(int, String)>[];
  final book = [
    _skin('blue', 0, '#1a73ff'),
    _skin('gold', 0, '#ffd23d'),
    _skin('red', 1, '#ff1a1f'),
    _skin('violet', 2, '#9a4dff'),
  ];

  @override
  String liveriesJson() => jsonEncode({
    'book': book,
    'worn': [book[0], book[2], book[3]],
  });

  @override
  String setLivery(int side, String json) {
    sent.add((side, (jsonDecode(json) as Map)['id'] as String));
    return '';
  }
}

class _MemoryProject extends ProjectStore {
  _MemoryProject(super.engine);
  int saves = 0;
  @override
  bool get isSupported => false;
  @override
  Future<void> persistSettings() async => saves++;
}

ObjectiveView _objective(String label, {bool done = false, String detail = ''}) =>
    ObjectiveView(
      label: label,
      complete: done,
      fraction: 0,
      detail: detail,
      stakes: 'Because of $label.',
      reaction: '[Scout Lyric] $label is done.',
    );

void main() {
  group('radio desk', () {
    test('two lines in the same second are both heard, in order', () {
      var now = DateTime(2030);
      final desk = RadioDesk(clock: () => now)
        ..receive('[Commander Vance] Hold the line.')
        ..receive('Wave two incoming');
      expect(desk.current!.speaker, 'Commander Vance');
      expect(desk.current!.text, 'Hold the line.');
      now = now.add(const Duration(seconds: 5));
      desk.tick();
      expect(desk.current!.text, 'Wave two incoming');
      expect(desk.current!.alert, isTrue);
      now = now.add(const Duration(seconds: 15));
      desk.tick();
      expect(desk.current, isNull);
      expect(desk.log, hasLength(2));
    });

    test('dismissing moves on to the next line', () {
      final desk = RadioDesk()
        ..receive('[Chief Rowan] One.')
        ..receive('[Chief Rowan] Two.')
        ..dismiss();
      expect(desk.current!.text, 'Two.');
    });
  });

  group('army skins', () {
    late _Engine engine;
    late _MemoryProject project;
    late LiveryRack rack;
    setUp(() {
      engine = _Engine();
      project = _MemoryProject(engine);
      rack = LiveryRack(engine, () => project)..restore();
    });

    test('a painted skin survives a restart', () async {
      rack.customise(0);
      rack.edit(0, rack.worn[0].copyWith(primary: const Color(0xff00ff00)));
      await rack.save();
      final settings = jsonDecode(jsonEncode(project.save.settings)) as Map;
      project.save.settings.addAll(settings.cast<String, dynamic>());
      final again = LiveryRack(engine, () => project)..restore();
      expect(again.worn[0].id, 'custom-1');
      expect(again.worn[0].primary, const Color(0xff00ff00));
      expect(engine.sent.where((s) => s.$1 == 0).last.$2, 'custom-1');
    });

    test('damaged settings cost the skin and nothing else', () {
      project.save.settings['liveries'] = ['no-such-skin', 7, null];
      project.save.settings['customLiveries'] = [
        {'id': 'custom-1', 'primary': 'mauve'},
        'junk',
      ];
      rack.restore();
      expect(rack.worn.map((l) => l.id), ['blue', 'red', 'violet']);
    });

    test('warns when a skin would hide a side among its enemies', () {
      expect(rack.clash(0), isNull);
      rack.customise(0);
      rack.edit(0, rack.worn[0].copyWith(primary: const Color(0xfff02020)));
      expect(rack.clash(0), 'Swarm');
    });

    testWidgets('picking, customising and closing', (tester) async {
      final c = StudioController(engine: engine, isWeb: true);
      c.liveries.restore();
      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(body: LiveryPicker(rack: c.liveries)),
        ),
      );
      await tester.tap(find.text('Skin gold'));
      await tester.pump();
      expect(c.liveries.worn[0].id, 'gold');
      expect(find.text('Story of gold'), findsOneWidget);
      await tester.tap(find.text('Customise this skin'));
      await tester.pump();
      expect(find.text('Team colour'), findsOneWidget);
      await tester.tap(find.text('Swarm'));
      await tester.pumpAndSettle();
      expect(find.text('Skin red'), findsOneWidget);
      expect(tester.takeException(), isNull);
    });
  });

  testWidgets('unit replies and story lines do not displace each other', (tester) async {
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
    c.radio.receive('[Scout Lyric] Tracks, heading south.');
    c.showBark('order_move', 'scout');
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(body: MissionOverlay(controller: c)),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.text('Scout: On it.'), findsOneWidget);
    expect(find.text('Tracks, heading south.'), findsOneWidget);
    await tester.tap(find.text('Tracks, heading south.'));
    await tester.pump();
    c.dismissRadio();
    expect(c.radio.current, isNull);
  });

  testWidgets('long orders page above the radio on a short battlefield', (tester) async {
    await tester.binding.setSurfaceSize(const Size(800, 380));
    addTearDown(() => tester.binding.setSurfaceSize(null));
    final c = StudioController(isWeb: true)
      ..objectiveDetail = ObjectiveDetail.reasons
      ..objectives = List.generate(
        6,
        (i) => _objective('Secure crossing $i', detail: '3 / 3 · 15/15s'),
      );
    c.radio.receive('[Convoy Lead] Keep the crossing clear.');
    c.radio.announce(const StoryMoment(kicker: 'MISSION 1', title: 'Crossing'));
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(body: MissionOverlay(controller: c)),
      ),
    );
    await tester.pumpAndSettle();
    expect(
      tester
          .getRect(find.byType(ObjectiveTracker))
          .overlaps(tester.getRect(find.byType(RadioCard))),
      isFalse,
    );
    expect(
      tester
          .getRect(find.byType(ObjectiveTracker))
          .overlaps(tester.getRect(find.byType(MomentCard))),
      isFalse,
    );
    await tester.tap(find.byTooltip('Next objectives'));
    await tester.pump();
    expect(find.text('Secure crossing 1'), findsOneWidget);
    expect(find.text('Secure crossing 0'), findsNothing);
  });

  testWidgets('the tracker stays small and lets clicks reach the map', (tester) async {
    await tester.binding.setSurfaceSize(const Size(1280, 640));
    addTearDown(() => tester.binding.setSurfaceSize(null));
    var mapClicks = 0;
    final c = StudioController(engine: _Engine(), isWeb: true)
      ..isGameMode = true
      ..missionMarkers = const [
        MissionMarker(
          kind: 'hold_zone',
          label: 'Hold the pass',
          x0: .2,
          x1: .6,
          y0: -.5,
          y1: -.1,
        ),
        MissionMarker(kind: 'reach', label: 'Later', x: .3, y: .2),
      ]
      ..objectives = [
        _objective('Hold the pass', detail: '12s'),
        _objective('Save the patrol'),
        _objective('Later', detail: 'waiting'),
        _objective('Already done', done: true),
      ];
    Future<void> render() => tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: Stack(
            fit: StackFit.expand,
            children: [
              GestureDetector(behavior: HitTestBehavior.opaque, onTap: () => mapClicks++),
              MissionOverlay(controller: c),
            ],
          ),
        ),
      ),
    );
    await render();
    expect(find.text('Objectives 1/4'), findsOneWidget);
    expect(find.text('Hold the pass'), findsNothing);
    await tester.tap(find.byTooltip('Show objectives (O)'));
    await render();
    expect(find.text('Later'), findsNothing);
    expect(find.text('Because of Hold the pass.'), findsNothing);
    final size = tester.getSize(find.byType(ObjectiveTracker));
    expect(size.width * size.height, lessThan(1280 * 640 * .05));
    await tester.tap(find.text('Hold the pass'), warnIfMissed: false);
    expect(mapClicks, 1);
    expect(find.byTooltip('Locate Later'), findsNothing);
    await tester.tap(find.byTooltip('Locate Hold the pass'));
    await tester.pump();
    expect(c.camX, closeTo(.4, .001));
    expect(c.camY, closeTo(-.3, .001));
    await render();
    expect(find.text('Hold the pass'), findsNothing);
    c.cycleObjectives();
    expect(mapClicks, 1);

    c.cycleObjectives();
    await render();
    expect(find.text('Because of Hold the pass.'), findsOneWidget);
    c.cycleObjectives();
    await render();
    expect(find.text('Hold the pass'), findsNothing);
    expect(find.text('Objectives 1/4'), findsOneWidget);
  });
}
