import 'dart:async';
import 'package:app/src/engine/game_engine.dart';
import 'package:app/src/state/studio_controller.dart';
import 'package:app/src/rust/bridge.dart/api.dart'
    show BuildingState, Placeability, ProductionOption, SupplyState, UnitBridge;
import 'package:app/src/state/frame_signal.dart';
import 'dart:typed_data';
import 'package:flutter_test/flutter_test.dart';

/// Records what the controller asked the engine for.
class CountingEngine extends GameEngine {
  int ticks = 0;
  int unitListCalls = 0;
  int mapGridCalls = 0;
  int mapElevationCalls = 0;
  int goldCalls = 0;
  int renderCalls = 0;

  /// When false, `tick` does not change the checksum, so the loop has nothing
  /// to repaint.
  bool tickMutatesState = true;

  int _checksum = 0x1111;
  int gold = 300;
  int aether = 100;

  @override
  Future<void> createRenderer({required bool isWeb}) async {}

  @override
  Future<void> registerNativeTexture() async {}

  /// Appearance grid the next fetch returns. A flat green field by default so the
  /// minimap has something to draw without every test having to stub it.
  String appearanceGrid = '[${List.filled(400, '[0.1,0.2,0.1]').join(',')}]';

  @override
  String appearanceGridJson() => appearanceGrid;

  /// Diagnostics the next `drainDiagnostics` call will return, as raw JSON.
  String pendingDiagnostics = '[]';

  @override
  String drainDiagnostics() {
    final batch = pendingDiagnostics;
    pendingDiagnostics = '[]';
    return batch;
  }

  Completer<Uint8List>? delayedFrame;
  final sampledPhases = <double>[];

  @override
  Future<Uint8List> renderAtPhase(double phase, {int margin = 0}) {
    sampledPhases.add(phase);
    return renderFrameToBytes();
  }

  @override
  bool get rendererReady => delayedFrame != null;
  @override
  Future<Uint8List> renderFrameToBytes() {
    renderCalls++;
    return delayedFrame!.future;
  }

  @override
  Future<void> tick() async {
    ticks++;
    if (tickMutatesState) _checksum++;
  }

  @override
  Future<List<UnitBridge>> unitList() async {
    unitListCalls++;
    return const [];
  }

  @override
  Future<List<bool>> mapGrid() async {
    mapGridCalls++;
    return List<bool>.filled(400, true);
  }

  @override
  Future<Float32List> mapElevation() async {
    mapElevationCalls++;
    return Float32List(400);
  }

  @override
  Future<int> playerGold() async {
    goldCalls++;
    return gold;
  }

  @override
  Future<int> playerAether() async => aether;

  @override
  Future<BigInt> simulationChecksum() async => BigInt.from(_checksum);

  // --- Slice 6 missions -------------------------------------------------
  //
  // The status pull reads objectives every tick, so without these the fake
  // falls through to the real bridge.

  List<ObjectiveView> objectiveViews = const [];
  String missionMessageText = '';
  List<MissionBrief> missionBriefs = const [];

  @override
  Future<List<MissionBrief>> missionList() async => missionBriefs;

  @override
  Future<void> loadMission(int index) async {}

  @override
  Future<List<ObjectiveView>> objectives() async => objectiveViews;

  @override
  Future<String> takeMissionMessage() async {
    final m = missionMessageText;
    missionMessageText = '';
    return m;
  }

  @override
  Future<String> contentJson() async => '{"units":[],"production":[]}';

  @override
  Future<String> activeCampaignMetaJson() async =>
      '{"custom":false,"id":"vanguard_chronicles","title":"Vanguard Chronicles","author":"Quick-RTS","version":"0.1.0","description":"","missionCount":5}';

  @override
  Future<String> missionMarkersJson() async => '[]';

  // --- Slice 5 camera --------------------------------------------------
  //
  // The controller pulls the camera on every status tick and after a scenario
  // load, so without these the fake falls through to the real bridge.

  CameraMirror cameraMirror = const CameraMirror(0, 0, 1, 1);
  int cameraReads = 0;

  @override
  Future<CameraMirror> camera() async {
    cameraReads++;
    return cameraMirror;
  }

  @override
  Future<CameraMirror> setCamera(double x, double y, double zoom) async {
    final half = 1.0 / zoom;
    final limit = (1.0 - half).clamp(0.0, 1.0);
    cameraMirror = CameraMirror(
      x.clamp(-limit, limit),
      y.clamp(-limit, limit),
      zoom.clamp(1.0, 12.0),
      half,
    );
    return cameraMirror;
  }

  @override
  Future<CameraMirror> panCamera(double dx, double dy) =>
      setCamera(cameraMirror.x + dx, cameraMirror.y + dy, cameraMirror.zoom);

  @override
  Future<CameraMirror> zoomCamera(double factor, double fx, double fy) =>
      setCamera(cameraMirror.x, cameraMirror.y, cameraMirror.zoom * factor);

  @override
  Future<CameraMirror> focusCamera(double x, double y, double zoom) =>
      setCamera(x, y, zoom);

  @override
  Future<int> orderStop() async => 0;

  @override
  Future<int> orderHold() async => 0;

  @override
  Future<int> orderAttackMove(double x, double y) async => 0;

  @override
  Future<void> selectAddAt(double x, double y) async {}

  @override
  Future<void> selectRemoveAt(double x, double y) async {}

  @override
  Future<void> selectAddArea(double x1, double y1, double x2, double y2) async {}

  @override
  Future<void> selectSameTypeAt(double x, double y) async {}

  @override
  Future<void> clearSelection() async {}

  // --- Slice 4 economy -------------------------------------------------
  //
  // Overridden so the loop's 5 Hz pull stays hermetic. Without these the base
  // class reaches for the bridge, which is not initialised in a unit test.

  SupplyState supplyStateValue = const SupplyState(cap: 10, used: 3, remaining: 7);

  List<BuildingState> buildingsValue = const [];
  List<ProductionOption> buildableValue = const [];
  List<ProductionOption> optionsForBuilding = const [];

  @override
  Future<SupplyState> supplyState() async => supplyStateValue;

  @override
  Future<List<BuildingState>> buildings() async => buildingsValue;

  @override
  Future<List<ProductionOption>> buildableStructures() async => buildableValue;

  @override
  Future<List<ProductionOption>> productionOptions(BigInt building) async =>
      optionsForBuilding;

  Placeability placementResult = const Placeability(
    allowed: true,
    reason: '',
    costGold: 0,
    costAether: 0,
  );
  String placementRefusal = '';
  int placementAttempts = 0;
  final List<String> queuedUnits = [];

  @override
  Future<Placeability> checkPlacement(String defId, double x, double y) async {
    placementAttempts++;
    return placementResult;
  }

  @override
  Future<String> placeStructure(String defId, double x, double y) async {
    placementAttempts++;
    return placementRefusal;
  }

  @override
  Future<String> queueProduction(BigInt building, String defId) async {
    queuedUnits.add(defId);
    return '';
  }

  @override
  Future<bool> cancelProduction(BigInt building) async => true;

  @override
  Future<bool> demolishBuilding(BigInt building) async => true;

  @override
  Future<bool> setRallyPoint(BigInt building, double x, double y) async => true;

  @override
  Future<bool> assignWorkerToNode(BigInt worker, BigInt node) async => true;

  @override
  String gameStatus() => 'PLAYING';

  @override
  Future<bool> loadScenario(String name) async => true;
}

/// Stands in for a bridge that throws because the engine is not initialised.
class ThrowingDiagnosticsEngine extends CountingEngine {
  @override
  String drainDiagnostics() => throw StateError('engine not initialised');
}

void main() {
  test('Aether locator cycles live rifts and skips exhausted nodes', () async {
    final c = StudioController(engine: CountingEngine(), isWeb: true);
    addTearDown(c.dispose);
    c.units = [
      for (final id in [3, 2, 1])
        UnitBridge(
          id: BigInt.from(id),
          x: id / 10,
          y: 0,
          colorR: 0,
          colorG: 1,
          colorB: 1,
          speed: 0,
          isSelected: false,
          hp: 1,
          maxHp: 1,
          alliance: 4,
          goldRemaining: 0,
          resourceType: 2,
          resourceRemaining: id == 2 ? 0 : 100,
          defId: 'aether_rift',
        ),
    ];
    for (final expected in [.1, .3, .1]) {
      await c.locateAether();
      expect(c.orderPing?.x, expected);
    }
  });

  group('economy', economyTests);

  group('FrameSignal', () {
    test('counts pulses so a caller can assert repaint cadence', () {
      final signal = FrameSignal();
      expect(signal.pulses, 0);
      var notifications = 0;
      signal.addListener(() => notifications++);
      signal.pulse();
      signal.pulse();
      expect(signal.pulses, 2);
      expect(notifications, 2);
    });
  });

  group('StudioController frame loop', () {
    late CountingEngine engine;
    late StudioController controller;

    setUp(() {
      engine = CountingEngine();
      controller = StudioController(engine: engine, isWeb: true);
    });

    tearDown(() => controller.dispose());

    /// Lets the loop run for roughly [ms].
    Future<void> runFor(int ms) => Future<void>.delayed(Duration(milliseconds: ms));

    test('does no engine work and no rebuilds while paused and idle', () async {
      await controller.init();
      await runFor(400);

      final baselineTicks = engine.ticks;
      final baselineScene = controller.sceneNotifications;
      final baselineStatus = controller.statusNotifications;

      // Past the status interval, the loop must go quiet entirely.
      await runFor(700);

      expect(
        engine.ticks,
        baselineTicks,
        reason: 'a paused simulation must not tick the engine',
      );
      expect(
        controller.sceneNotifications,
        baselineScene,
        reason: 'an idle paused studio must not trigger a canvas repaint',
      );
      expect(
        controller.statusNotifications - baselineStatus,
        lessThanOrEqualTo(1),
        reason: 'status readouts are throttled, not per-frame',
      );
      expect(
        controller.idleFrames,
        greaterThan(0),
        reason: 'the loop should be taking the idle branch',
      );
    });

    test(
      'web playback samples motion between ticks and stops sampling on pause',
      () async {
        await controller.init();
        engine.delayedFrame = Completer<Uint8List>()..complete(Uint8List(0));
        controller.togglePlay();
        await runFor(300);
        expect(engine.sampledPhases, everyElement(inInclusiveRange(0.0, 1.0)));
        expect(engine.sampledPhases.any((p) => p > 0 && p < 1), isTrue);
        controller.togglePlay();
        final count = engine.sampledPhases.length;
        controller.invalidateScene();
        await runFor(80);
        expect(engine.sampledPhases, hasLength(count));
      },
    );

    test('a slow web frame cannot freeze combat or queue duplicate readbacks', () async {
      await controller.init();
      engine.delayedFrame = Completer<Uint8List>();
      controller.togglePlay();
      await runFor(300);
      expect(engine.renderCalls, 1);
      expect(engine.ticks, greaterThan(5));
      controller.togglePlay();
      controller.invalidateScene();
      await runFor(80);
      engine.delayedFrame!.complete(Uint8List(0));
      await runFor(100);
      expect(engine.renderCalls, 2, reason: 'present the last change after pausing');
    });

    test('ticks and repaints the canvas while playing', () async {
      await controller.init();
      controller.togglePlay();
      await runFor(500);

      expect(engine.ticks, greaterThan(5));
      expect(controller.sceneNotifications, greaterThan(5));
      expect(controller.frame.pulses, greaterThan(5));
    });

    test('a paused studio skips engine calls entirely between status ticks', () async {
      await controller.init();
      await runFor(300);

      final unitsBefore = engine.unitListCalls;
      final gridBefore = engine.mapGridCalls;
      final renderBefore = engine.renderCalls;

      await runFor(300);

      expect(engine.unitListCalls, unitsBefore);
      expect(engine.mapGridCalls, gridBefore);
      expect(engine.renderCalls, renderBefore);
    });

    test('status readouts are throttled well below the frame rate', () async {
      await controller.init();
      controller.togglePlay();
      await runFor(1000);

      // 1 second at 60 Hz would be ~60 scene notifications and ~60 status
      // notifications. Status should be about 5.
      expect(controller.sceneNotifications, greaterThan(30));
      expect(
        controller.statusNotifications,
        lessThan(12),
        reason: 'gold/checksum/status should refresh ~5x/second, not 60x',
      );
    });

    test('invalidating the scene forces one more pull even while paused', () async {
      await controller.init();
      await runFor(700);

      final before = engine.unitListCalls;
      controller.invalidateScene();
      await runFor(120);

      expect(engine.unitListCalls, greaterThan(before));
    });

    test('dispose stops the loop', () async {
      await controller.init();
      controller.togglePlay();
      await runFor(200);
      final before = engine.ticks;
      controller.dispose();
      await runFor(300);
      expect(engine.ticks, before);
    });
  });

  group('engine diagnostics (D13)', () {
    test('a failure the engine recorded is visible to the player', () {
      final engine = CountingEngine()
        ..pendingDiagnostics =
            '[{"kind":"io","severity":"error",'
            '"frame":4211,"message":"save_scene: serialisation failed"}]';
      final c = StudioController(engine: engine, isWeb: true);
      addTearDown(c.dispose);

      c.drainEngineDiagnostics();

      expect(
        c.logs.any(
          (l) =>
              l.contains('[error] io (frame 4211)') && l.contains('serialisation failed'),
        ),
        isTrue,
        reason:
            'a swallowed engine failure must reach the studio log, '
            'got ${c.logs}',
      );
    });

    test('a broken drain cannot stall the frame loop', () {
      // A diagnostics path that can throw is worse than none: it would take
      // down the status pull, and with it the frame loop.
      final c = StudioController(engine: ThrowingDiagnosticsEngine(), isWeb: true);
      addTearDown(c.dispose);

      expect(c.drainEngineDiagnostics, returnsNormally);
    });

    test('an unparseable batch is survived, not thrown', () {
      final engine = CountingEngine()..pendingDiagnostics = '{not json';
      final c = StudioController(engine: engine, isWeb: true);
      addTearDown(c.dispose);

      expect(c.drainEngineDiagnostics, returnsNormally);
    });

    test('draining twice does not replay the same warning', () {
      final engine = CountingEngine()
        ..pendingDiagnostics =
            '[{"kind":"frame","severity":"warn",'
            '"frame":9,"message":"first"}]';
      final c = StudioController(engine: engine, isWeb: true);
      addTearDown(c.dispose);

      c.drainEngineDiagnostics();
      final afterFirst = c.logs.length;
      c.drainEngineDiagnostics();

      expect(
        c.logs.length,
        afterFirst,
        reason: 'the second drain has nothing pending to report',
      );
    });
  });

  group('campaign helpers', () {
    test('identifies campaign membership by name, not substring', () {
      expect(StudioController.scenarioIndexOf('Mission 1: Siege of Iron Pass'), 0);
      // Skirmish and Mining Camp are free-play scenarios, not campaign
      // entries, so they sit in the scenario list and carry an index.
      expect(StudioController.scenarioIndexOf('Skirmish'), 1);
      expect(StudioController.scenarioIndexOf('Mining Camp'), 2);

      // The fabricated 'Mission 3: Convergence at Crucible Vale' and
      // 'Mission 2: The Obsidian Spires' aliases were removed when missions
      // became data. They must not creep back into any list.
      expect(
        StudioController.scenarioIndexOf('Mission 3: Convergence at Crucible Vale'),
        -1,
      );
      expect(StudioController.scenarioIndexOf('Mission 2: The Obsidian Spires'), -1);
      expect(StudioController.scenarios, hasLength(3));
    });
  });
}

void economyTests() {
  const barracks = ProductionOption(
    defId: 'vanguard_barracks',
    name: 'Vanguard Barracks',
    costGold: 250,
    costAether: 0,
    supply: 5,
    buildTime: 20,
  );

  test('entering placement mode reports the engine verdict, not a local guess', () async {
    final engine = CountingEngine()
      ..placementResult = const Placeability(
        allowed: false,
        reason: 'cannot build there',
        costGold: 250,
        costAether: 0,
      );
    final c = StudioController(engine: engine, isWeb: true);

    c.beginPlacingStructure(barracks);
    expect(c.isPlacingStructure, isTrue);
    expect(c.placementAllowed, isFalse, reason: 'must not assume legality');

    await c.updatePlacementPreview(0.1, 0.1);
    expect(c.placementAllowed, isFalse);
    expect(c.placementReason, 'cannot build there');
    expect(engine.placementAttempts, 1);
  });

  test('a refused placement keeps placement mode open and explains why', () async {
    final engine = CountingEngine()..placementRefusal = 'insufficient gold';
    final c = StudioController(engine: engine, isWeb: true);

    c.beginPlacingStructure(barracks);
    final placed = await c.commitPlacement(0.0, 0.0);

    expect(placed, isFalse);
    expect(
      c.isPlacingStructure,
      isTrue,
      reason: 'the player should be able to try another spot, not be dropped out',
    );
    expect(c.placementReason, 'insufficient gold');
  });

  test('a successful placement leaves build mode and marks the scene stale', () async {
    final engine = CountingEngine();
    final c = StudioController(engine: engine, isWeb: true);

    c.beginPlacingStructure(barracks);
    final placed = await c.commitPlacement(0.0, 0.0);

    expect(placed, isTrue);
    expect(c.isPlacingStructure, isFalse);
    expect(c.placementAllowed, isFalse);
  });

  test('switching the pending structure replaces the ghost', () async {
    final c = StudioController(engine: CountingEngine(), isWeb: true);
    c.beginPlacingStructure(barracks);
    expect(c.pendingStructure?.defId, 'vanguard_barracks');

    const tower = ProductionOption(
      defId: 'vanguard_tower',
      name: 'Vanguard Tower',
      costGold: 150,
      costAether: 25,
      supply: 0,
      buildTime: 14,
    );
    c.beginPlacingStructure(tower);
    expect(c.pendingStructure?.defId, 'vanguard_tower');
  });

  test('queueing a unit records the order and refreshes the readout', () async {
    final engine = CountingEngine();
    final c = StudioController(engine: engine, isWeb: true);

    final building = BuildingState(
      entityBits: BigInt.from(7),
      defId: 'vanguard_headquarters',
      name: 'Vanguard Headquarters',
      queued: const [],
      progress: 0,
      hp: 400,
      maxHp: 400,
    );
    const worker = ProductionOption(
      defId: 'vanguard_worker',
      name: 'Harvester',
      costGold: 50,
      costAether: 0,
      supply: 1,
      buildTime: 6,
    );

    await c.queueUnit(building, worker);
    expect(engine.queuedUnits, ['vanguard_worker']);
  });
}
