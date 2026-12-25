import 'dart:convert';
import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

import 'package:app/main.dart';
import 'package:app/src/ui/canvas/canvas_view.dart';
import 'package:app/src/ui/editor/minimap.dart';
import 'package:app/src/ui/editor/production_panel.dart';
import 'package:app/src/data/authoring_models.dart';
import 'package:app/src/engine/game_engine.dart';
import 'package:app/src/rust/bridge.dart/api.dart';
import 'package:app/src/rust/bridge.dart/frb_generated.dart';
import 'package:app/src/state/studio_controller.dart';

class _AuthoringFakeEngine extends GameEngine {
  String _scene = '{"version":1,"units":[]}';
  int sceneLoads = 0;
  int playtestCalls = 0;
  int exports = 0;
  final launches = <String>[];
  int installCampaignCalls = 0;
  String? lastSpawnedDefId;

  final List<Map<String, dynamic>> _units = [
    {
      'id': 'vanguard_infantry',
      'name': 'Vanguard Infantry',
      'kind': 'infantry',
      'faction': 'vanguard',
      'role': 'infantry',
      'hp': 100.0,
      'armor': 1.0,
      'speed': 2.0,
      'damage': 10.0,
      'attack_range': 0.35,
      'attack_cooldown': 1.2,
      'sight': 0.5,
      'cost_gold': 75,
      'cost_aether': 0,
      'supply': 2,
      'supply_provided': 0,
      'build_time': 8.0,
      'color': [0.2, 0.8, 0.2],
      'radius': 0.05,
      'immobile': false,
    },
  ];
  final List<Map<String, dynamic>> _production = [
    {'building': 'vanguard_barracks', 'produces': 'vanguard_infantry'},
  ];

  @override
  bool get rendererReady => false;

  @override
  Future<void> createRenderer({required bool isWeb}) async {}
  @override
  Future<void> registerNativeTexture() async {}
  @override
  Future<bool> loadScenario(String name) async => true;
  @override
  Future<List<UnitBridge>> unitList() async => const [];
  @override
  Future<List<bool>> mapGrid() async => List<bool>.filled(400, true);
  @override
  Future<Float32List> mapElevation() async => Float32List(400);
  @override
  Future<int> playerGold() async => 400;
  @override
  Future<int> playerAether() async => 100;
  @override
  String gameStatus() => 'PLAYING';
  @override
  Future<BigInt> simulationChecksum() async => BigInt.one;
  @override
  Future<CameraMirror> camera() async => const CameraMirror(0, 0, 1, 1);
  @override
  Future<CameraMirror> focusCamera(double x, double y, double zoom) async =>
      CameraMirror(x, y, zoom, 1 / zoom);
  @override
  Future<SupplyState> supplyState() async =>
      const SupplyState(cap: 10, used: 2, remaining: 8);
  @override
  Future<List<BuildingState>> buildings() async => const [];
  @override
  Future<List<ProductionOption>> buildableStructures() async => const [];
  @override
  Future<List<ObjectiveView>> objectives() async => const [
    ObjectiveView(
      label: 'Defeat raiders',
      complete: false,
      fraction: 0,
      detail: '2 remaining',
    ),
  ];
  @override
  Future<String> takeMissionMessage() async => '';
  @override
  String appearanceGridJson() => '[]';
  @override
  String drainDiagnostics() => '[]';
  @override
  String saveScene() => _scene;
  @override
  bool loadScene(String json) {
    _scene = json;
    sceneLoads++;
    return true;
  }

  @override
  Future<String> spawnUnitByDefId(String defId, double x, double y) async {
    lastSpawnedDefId = defId;
    _scene = '{"version":1,"last":"$defId"}';
    return '';
  }

  @override
  Future<String> contentJson() async =>
      jsonEncode({'units': _units, 'production': _production});

  @override
  Future<String> upsertUnitDefinitionJson(String unitJson) async {
    final map = jsonDecode(unitJson) as Map<String, dynamic>;
    _units.removeWhere((u) => u['id'] == map['id']);
    _units.add(map);
    return '';
  }

  @override
  Future<String> exportCurrentMissionJson(String metaJson) async {
    exports++;
    final meta = jsonDecode(metaJson) as Map<String, dynamic>;
    final doc = {
      'format': 'RTSMISSION1',
      'id': meta['id'],
      'name': meta['name'],
      'summary': meta['summary'],
      'briefing': meta['briefing'],
      'player': {'gold': 400, 'aether': 100},
      'terrain': {'obstacles': <bool>[]},
      'spawns': <dynamic>[],
      'resources': <dynamic>[],
      'objectives': meta['objectives'],
      'triggers': meta['triggers'],
      'requires': meta['requires'],
    };
    return jsonEncode({'ok': true, 'data': jsonEncode(doc)});
  }

  @override
  Future<String> playtestMissionJson(String missionJson) async {
    playtestCalls++;
    launches.add(missionJson);
    return jsonEncode({'ok': true, 'id': 'custom', 'objectives': []});
  }

  @override
  Future<String> installCampaignJson(String campaignJson) async {
    installCampaignCalls++;
    return '';
  }

  @override
  Future<String> activeCampaignMetaJson() async => jsonEncode({
    'custom': installCampaignCalls > 0,
    'id': 'my_rts_campaign',
    'title': 'My Custom Campaign',
    'author': 'Creator',
    'version': '1.0.0',
    'description': '',
    'missionCount': 1,
  });

  @override
  Future<List<MissionBrief>> missionList() async => const [
    MissionBrief(
      index: 0,
      id: 'custom_mission_1',
      name: 'Chapter 1: Frontier Outpost',
      summary: 'Hold the valley.',
      briefing: 'Briefing text.',
      objectives: ['Defeat raiders'],
      seconds: 0,
      requires: [],
    ),
  ];

  @override
  Future<String> missionMarkersJson() async => '[]';
}

void main() {
  test('UnitDefModel, MissionDraft, and CampaignDraft serialize cleanly', () {
    final unit = UnitDefModel(
      id: 'star_knight',
      name: 'Star Knight',
      kind: 'commander',
      faction: 'vanguard',
      role: 'hero',
      hp: 220,
      armor: 3,
      speed: 2.1,
      damage: 18,
      attackRange: 0.4,
      attackCooldown: 0.9,
      sight: 0.65,
      costGold: 200,
      costAether: 50,
      supply: 3,
      supplyProvided: 0,
      buildTime: 12,
      color: [0.9, 0.8, 0.2],
      radius: 0.06,
      immobile: false,
    );
    final roundTripped = UnitDefModel.fromJson(unit.toJson());
    expect(roundTripped.id, 'star_knight');
    expect(roundTripped.hp, 220);

    final mission = MissionDraft(
      id: 'Chapter One!',
      name: 'Chapter One',
      briefing: 'Defend the outpost.',
    );
    final meta = jsonDecode(mission.toMetaJson()) as Map<String, dynamic>;
    expect(meta['id'], 'chapter_one');
    expect((meta['objectives'] as List).length, 1);

    final camp = CampaignDraft(title: 'Iron Saga', author: 'Alex');
    final pkg = camp.toPackageJson(units: [unit], production: const []);
    expect(pkg['format'], 'RTSCAMP1');
    expect(pkg['id'], 'my_rts_campaign');
  });

  test(
    'StudioController supports Unit Forge, palette placement, undo/redo, and playtest restore',
    () async {
      final engine = _AuthoringFakeEngine();
      final ctrl = StudioController(engine: engine, isWeb: true);
      await ctrl.refreshContentCatalog(notify: false);
      expect(ctrl.unitDefinitions.length, 1);

      final customErr = await ctrl.saveUnitDefinition(
        ctrl.unitDefinitions.first.copyWith(id: 'custom_paladin', name: 'Paladin'),
      );
      expect(customErr, isNull);
      expect(ctrl.unitDefinitions.any((u) => u.id == 'custom_paladin'), isTrue);

      ctrl.selectUnitToPlace('custom_paladin');
      expect(ctrl.activeTool, EditorTool.placeUnit);
      await ctrl.placeSelectedUnitAt(0.1, -0.2);
      expect(engine.lastSpawnedDefId, 'custom_paladin');
      expect(ctrl.canUndo, isTrue);

      expect(await ctrl.undo(), isTrue);
      expect(ctrl.canRedo, isTrue);
      expect(await ctrl.redo(), isTrue);

      // Playtesting a custom mission captures a snapshot and restores it on exit.
      final loadsBefore = engine.sceneLoads;
      final playErr = await ctrl.playtestCurrentMission();
      expect(playErr, isNull);
      expect(ctrl.isGameMode, isTrue);
      expect(ctrl.isPlaytestingCustomMission, isTrue);

      expect(ctrl.fogOfWarEnabled, isTrue);
      expect(ctrl.radio.moment, isNotNull);
      ctrl.gameStatus = 'DEFEAT';
      ctrl.isPlaying = false;
      ctrl.togglePlay();
      expect(ctrl.isPlaying, isFalse);
      await ctrl.retryCurrentMission();
      expect(engine.exports, 1);
      expect(engine.launches, [engine.launches.first, engine.launches.first]);
      expect(ctrl.gameStatus, 'PLAYING');
      ctrl.exitGameMode();
      expect(ctrl.isGameMode, isFalse);
      expect(ctrl.isPlaytestingCustomMission, isFalse);
      expect(ctrl.fogOfWarEnabled, isFalse);
      expect(engine.sceneLoads, greaterThan(loadsBefore));

      // Saving mission to campaign and installing custom campaign opens briefing.
      expect(await ctrl.saveMissionToCampaign(), isNull);
      expect(ctrl.campaignDraft.missions.length, 1);
      expect(await ctrl.playtestCustomCampaign(), isNull);
      expect(engine.installCampaignCalls, 1);
      expect(ctrl.briefingVisible, isTrue);

      ctrl.dispose();
    },
  );

  testWidgets('Game Mode displays Tactical Map and Command & Production panel', (
    tester,
  ) async {
    tester.view.physicalSize = const Size(1600, 900);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(tester.view.resetPhysicalSize);

    final mock = _WidgetMockRustLibApi();
    RustLib.initMock(api: mock);

    await tester.pumpWidget(const QuickRtsApp());
    await tester.pump(const Duration(milliseconds: 100));

    // Switch to STORY tab and click Playtest to enter Game Mode.
    await tester.tap(find.text('STORY'));
    await tester.pump(const Duration(milliseconds: 100));
    expect(find.text('STORY & CHAPTER BRIEFING'), findsOneWidget);

    await tester.tap(find.text('Playtest'));
    await tester.pump(const Duration(milliseconds: 150));

    // Game Mode must expose BOTH the Tactical Map (Minimap) and Production!
    expect(find.text('TACTICAL MAP'), findsOneWidget);
    expect(find.text('COMMAND & PRODUCTION'), findsOneWidget);
    expect(find.text('Supply'), findsOneWidget);
    // A custom playtest returns to its source document, outside the campaign.
    expect(find.byTooltip('Return to the Studio editor'), findsOneWidget);
    expect(find.text('CAMPAIGNS'), findsNothing);
    tester.view.physicalSize = const Size(1280, 720);
    await tester.pump();
    final c = tester.widget<CanvasView>(find.byType(CanvasView)).controller;
    c.mapGrid = List.filled(64 * 64, true);
    c.mapAppearance = List.filled(64 * 64, (r: 45, g: 75, b: 55));
    c.notifyStateChanged();
    await tester.pump();
    final field = tester.getRect(find.byType(CanvasView));
    expect(tester.getSize(find.byType(Minimap)).width, greaterThan(140));
    expect(field.overlaps(tester.getRect(find.byType(Minimap))), isFalse);
    expect(
      tester.getTopLeft(find.byType(ProductionPanel)).dy,
      greaterThanOrEqualTo(field.bottom),
    );
    mock.queueLength = 12;
    c.buildings = mock.crateApiGetBuildings();
    c.notifyStateChanged();
    await tester.pump();
    expect(find.text('×12  '), findsOneWidget);
    expect(tester.getRect(find.byType(CanvasView)), field);

    expect(tester.takeException(), isNull);

    await tester.pumpWidget(const SizedBox());
    await tester.pump(const Duration(milliseconds: 50));
  });
}

class _WidgetMockRustLibApi extends Fake implements RustLibApi {
  @override
  Future<void> crateApiCreateRenderer({required int width, required int height}) async {}

  @override
  bool crateApiResizeRenderer({required int width, required int height}) => true;
  @override
  Future<bool> crateApiLoadScenario({required String scenarioName}) async => true;
  @override
  Future<List<UnitBridge>> crateApiGetUnitList() async => const [];
  @override
  Future<List<bool>> crateApiGetMapGrid() async => List.filled(400, true);
  @override
  Future<Float32List> crateApiGetMapElevation() async => Float32List(400);
  @override
  Future<int> crateApiGetPlayerGold() async => 400;
  @override
  Future<int> crateApiGetPlayerAether() async => 100;
  @override
  String crateApiGetGameStatus() => 'PLAYING';
  @override
  BigInt crateApiGetSimulationChecksum() => BigInt.one;
  @override
  Future<Uint8List> crateApiRenderFrameToBytes() async => Uint8List(0);
  @override
  Future<void> crateApiUpdateGame() async {}
  @override
  CameraState crateApiGetCamera() =>
      const CameraState(x: 0, y: 0, zoom: 1, halfExtent: 1);
  @override
  CameraState crateApiFocusCamera({
    required double x,
    required double y,
    required double zoom,
  }) => CameraState(x: x, y: y, zoom: zoom, halfExtent: 1 / zoom);
  @override
  SupplyState crateApiGetSupplyState() =>
      const SupplyState(cap: 10, used: 2, remaining: 8);
  int queueLength = 0;
  @override
  List<BuildingState> crateApiGetBuildings() => [
    BuildingState(
      entityBits: BigInt.one,
      defId: 'barracks',
      name: 'Barracks',
      queued: List.filled(
        queueLength,
        const QueueEntry(defId: 'infantry', name: 'Infantry', remaining: 3, buildTime: 5),
      ),
      progress: 0,
      hp: 500,
      maxHp: 500,
    ),
  ];
  @override
  List<ProductionOption> crateApiGetBuildableStructures() => const [];
  @override
  String crateApiAppearanceGridJson() => '[]';
  @override
  String crateApiGetObjectivesJson() => '[]';
  @override
  String crateApiTakeMissionMessage() => '';
  @override
  String crateApiDrainDiagnostics() => '[]';
  @override
  String crateApiGetContentJson() => '{"units":[],"production":[]}';
  @override
  String crateApiGetActiveCampaignMetaJson() =>
      '{"custom":false,"id":"vanguard_chronicles","title":"Vanguard Chronicles","author":"Quick-RTS","version":"0.1.0","description":"","missionCount":5}';
  @override
  String crateApiGetMissionMarkersJson() => '[]';
  @override
  String crateApiSaveScene() => '{"version":1,"units":[]}';
  @override
  String crateApiExportCurrentMissionJson({required String metaJson}) =>
      '{"ok":true,"data":"{\\"format\\":\\"RTSMISSION1\\",\\"id\\":\\"custom_mission_1\\",\\"name\\":\\"Chapter 1\\",\\"objectives\\":[],\\"triggers\\":[]}"}';
  @override
  String crateApiPlaytestMissionJson({required String missionJson}) =>
      '{"ok":true,"id":"custom_mission_1","name":"Chapter 1","objectives":[]}';
}
