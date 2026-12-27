import 'dart:convert';
import 'dart:typed_data';

import 'package:flutter/foundation.dart' show VoidCallback, debugPrint;
import 'package:flutter/services.dart' show MissingPluginException, MethodChannel;

import '../rust/bridge.dart/api.dart' as bridge;
import 'engine_bootstrap.dart';
import 'webgpu_support.dart';

/// Accepts either a plain value or a Future.
///
/// The generated FFI binding returns records synchronously while the browser
/// facade is async, and the two are selected at bootstrap. Awaiting a non-future
/// is the one way to accept both without a target check at every call site.
Future<T> _maybe<T>(Object? value) async => value is Future<T> ? await value : value as T;

/// One mission as the briefing screen needs it.
class MissionBrief {
  const MissionBrief({
    required this.index,
    required this.id,
    required this.name,
    required this.summary,
    required this.briefing,
    this.debriefing = '',
    this.recon = '',
    required this.objectives,
    required this.seconds,
    required this.requires,
    this.theme = 'temperate',
    this.operations = const {},
    this.fieldScale = 1.0,
    this.region = 'Alpine Valley',
  });

  final int index;
  final String id;
  final String name;
  final String summary;
  final String briefing;
  final String debriefing;
  final String recon;
  final List<String> objectives;
  final double seconds;

  /// Mission ids that must be completed first. Empty means available from the
  /// start.
  final List<String> requires;

  /// Regional biome slug (`temperate`, `badlands`, `swamp`, `obsidian`, `frost`, `ashlands`).
  final String theme;

  /// Human-readable biome label shown in the briefing header.
  final String region;
  final double fieldScale;
  final Map<String, dynamic> operations;

  bool hasReturningCrew(Set<String> flags) =>
      operations.values.any((op) => flags.contains(op['veteran']));

  /// Only the runtime copy receives the player's earned reinforcements.
  void applyVeterans(Map<String, dynamic> doc, Set<String> flags) {
    for (final obj in doc['objectives'] as List) {
      final op = obj['operation'];
      if (op is Map && flags.contains(op['veteran'])) {
        op['veteran_present'] = true;
      }
    }
  }
}

/// One objective's live progress.
class ObjectiveView {
  const ObjectiveView({
    required this.label,
    required this.complete,
    required this.fraction,
    required this.detail,
    this.stakes = '',
    this.reaction = '',
    this.headquartersLost = false,
  });

  final String label;
  final bool complete;
  final double fraction;
  final String detail;
  final String stakes;

  /// `[Speaker] line`, said once when the objective is done.
  final String reaction;
  final bool headquartersLost;

  bool get convoyLost => detail == 'convoy lost' || detail.startsWith('Convoy destroyed');
}

/// The engine's confirmed camera, mirrored for painting.
///
/// A mirror rather than the source of truth: every mutation round-trips through
/// the engine, which clamps, and this adopts the result. That keeps the two
/// sides from drifting the way two hand-synced copies do.
class CameraMirror {
  const CameraMirror(this.x, this.y, this.zoom, this.halfExtent);

  final double x;
  final double y;
  final double zoom;

  /// Half the visible world extent. Everything derives from this rather than
  /// from `zoom`, so the projection and hit-testing cannot disagree.
  final double halfExtent;

  CameraMirror copyWith({double? x, double? y, double? zoom, double? h}) =>
      CameraMirror(x ?? this.x, y ?? this.y, zoom ?? this.zoom, h ?? halfExtent);
}

/// Typed wrapper around the engine bridge.
///
/// The generated API is imported with a prefix because most of its names match
/// this class's methods; without it every wrapper would call itself.
///
/// Widgets depend on this rather than on the generated bridge, so the generated
/// surface stays confined to one file and the simulation can be driven from
/// tests with a fake.
class GameEngine {
  /// Native texture registration channel. Web has no such channel; the browser
  /// binding renders with Flutter's 2D painter instead.
  static const MethodChannel textureChannel = MethodChannel(
    'com.example.rts/texture_bridge',
  );

  /// Default canvas dimensions the engine renderer is created with.
  static const int canvasWidth = 768;
  static const int canvasHeight = 576;

  int _viewportWidth = canvasWidth;
  int _viewportHeight = canvasHeight;

  /// Active GPU render buffer dimensions in pixels.
  int get viewportWidth => _viewportWidth;
  int get viewportHeight => _viewportHeight;

  int? _textureId;
  bool _rendererReady = false;

  /// True when the WGPU renderer exists, so pixel frames can be produced.
  bool get rendererReady => _rendererReady;

  /// What the browser says it can give us, and whether it has said yet.
  ///
  /// Starts as [WebgpuSupport.unknown] rather than a verdict: the renderer has
  /// not been asked yet, and a card that accuses the player's browser before the
  /// browser has answered is worse than a card that appears a moment late.
  WebgpuSupport _webgpu = WebgpuSupport.unknown;
  WebgpuSupport get webgpu => _webgpu;

  /// Probe WebGPU support.
  ///
  /// Called before the renderer is created, and again when the player asks to
  /// re-check after changing a browser setting -- a page reload normally does it
  /// for them, but not if they fixed something else.
  ///
  /// [webgpuProbe] is a seam for tests. The real probe goes through a wasm
  /// boundary that a unit test cannot cross, and the decision the walkthrough
  /// makes -- whether to accuse the player's browser -- is exactly the decision
  /// worth testing.
  Future<void> refreshWebgpuSupport() async {
    final probe = webgpuProbe;
    _webgpu = probe != null ? await probe() : await probeWebgpuSupport();
  }

  /// Overrides the probe. Null in the app.
  Future<WebgpuSupport> Function()? webgpuProbe;

  /// Re-probe and notify, for the walkthrough's "check again" action.
  Future<void> recheckWebgpuSupport(VoidCallback onChanged) async {
    await refreshWebgpuSupport();
    onChanged();
  }

  /// Native Flutter texture registration is separate from the web canvas.
  bool get zeroCopyAvailable => false;

  // --- lifecycle ---------------------------------------------------------

  /// Creates the engine renderer.
  ///
  /// Called on web too, as of the one-renderer cutover. Previously this returned
  /// immediately for web, which left the renderer uncreated and forced the whole
  /// battlefield through the Dart 2D painter -- a second renderer, with its own
  /// copy of the terrain palette and elevation projection.
  Future<void> createRenderer({required bool isWeb}) async {
    if (failRenderer) {
      throw StateError('test: the renderer was told to fail');
    }
    await bridge.createRenderer(width: _viewportWidth, height: _viewportHeight);
    _rendererReady = true;
  }

  /// Resizes the offscreen WGPU render target to match the live workspace pane.
  bool resizeRenderer(int width, int height) {
    final w = width.clamp(64, 1984);
    final h = height.clamp(64, 1264);
    if (w == _viewportWidth && h == _viewportHeight) return true;
    if (!_rendererReady) {
      _viewportWidth = w;
      _viewportHeight = h;
      return false;
    }
    final ok = bridge.resizeRenderer(width: w, height: h);
    if (ok) {
      _viewportWidth = w;
      _viewportHeight = h;
    }
    return ok;
  }

  /// Forces [createRenderer] to fail. Null in the app; the seam the walkthrough
  /// gate is tested through.
  bool failRenderer = false;

  /// Where engine-side diagnostic messages go.
  ///
  /// A static hook rather than a constructor argument because the engine is
  /// constructed by both frontends before any controller exists, and the same
  /// pattern is already used by `ProjectStore.bindLog`.
  static void Function(String message)? onDiagnostic;

  /// Reports an engine diagnostic to whoever is listening.
  static void report(String message) {
    debugPrint(message);
    onDiagnostic?.call(message);
  }

  /// Registers the native texture for the zero-copy path.
  ///
  /// The failure is not ignored, only *expected* in one case. Web has no
  /// `texture_bridge` handler, so a missing plugin there is the documented
  /// reason the CPU readback path is used instead, and is not worth an alarm.
  /// Anything else on desktop is a real defect: the zero-copy path would
  /// silently never engage, and the only symptom would be a slower renderer
  /// nobody could explain.
  Future<void> registerNativeTexture() async {
    try {
      _textureId = await textureChannel.invokeMethod<int>('registerTexture');
      if (_textureId == null) {
        report(
          'Native texture registration returned no id. Falling back to the '
          'CPU readback path.',
        );
      }
    } on MissingPluginException {
      // Expected on web, and on any host without a texture_bridge handler.
      _textureId = null;
    } catch (e) {
      _textureId = null;
      report(
        'Native texture registration failed unexpectedly ($e). Falling back '
        'to the CPU readback path.',
      );
    }
  }

  int? get textureId => _textureId;

  // --- simulation --------------------------------------------------------

  Future<void> tick() => bridge.updateGame();

  Future<void> handleInput(String type, double x, double y) =>
      bridge.handleInput(inputType: type, x: x, y: y);

  Future<void> spawnUnit(double x, double y, int alliance) =>
      bridge.spawnUnitAligned(x: x, y: y, alliance: alliance);

  Future<void> selectArea(double x1, double y1, double x2, double y2) =>
      bridge.selectArea(x1: x1, y1: y1, x2: x2, y2: y2);

  Future<void> clearUnits() => bridge.clearUnits();

  Future<void> despawnSelected() => bridge.despawnSelected();

  Future<void> setUnitProperties(BigInt id, double speed, double r, double g, double b) =>
      bridge.setUnitProperties(idBits: id, speed: speed, r: r, g: g, b: b);

  Future<void> paintObstacle(double x, double y, bool isObstacle) =>
      bridge.paintObstacle(x: x, y: y, isObstacle: isObstacle);

  Future<void> paintElevation(double x, double y, double radius, double amount) =>
      bridge.paintElevation(x: x, y: y, radius: radius, amount: amount);

  /// Paints or clears surface water. Available on both targets: the contract
  /// gained it with `RTSMAP2`, so the water in a map can be authored rather than
  /// only shipped.
  Future<void> paintWater(double x, double y, double radius, bool isWater) =>
      bridge.paintWater(x: x, y: y, radius: radius, isWater: isWater);

  /// The water mask, row-major, for previews and tests.
  Future<List<bool>> mapWater() => bridge.getMapWater();

  Future<List<bridge.UnitBridge>> unitList() => bridge.getUnitList();

  Future<List<bool>> mapGrid() => bridge.getMapGrid();

  Future<Float32List> mapElevation() => bridge.getMapElevation();

  Future<int> playerGold() => bridge.getPlayerGold();

  Future<int> playerAether() => bridge.getPlayerAether();

  Future<void> setPlayerGold(int value) => bridge.setPlayerGold(gold: value);

  Future<void> setPlayerAether(int value) => bridge.setPlayerAether(aether: value);

  String gameStatus() => bridge.getGameStatus();

  /// FFI carries the 64-bit value as a Dart BigInt directly. The browser
  /// facade has no such luxury and crosses it as hex instead; see
  /// `web_engine_web.dart`.
  Future<BigInt> simulationChecksum() async => bridge.getSimulationChecksum();

  // --- content -----------------------------------------------------------

  Future<bool> loadScenario(String name) => bridge.loadScenario(scenarioName: name);

  bool loadCampaignMission(int index) => bridge.loadCampaignMission(missionIndex: index);

  /// Migrates a `.rtsmap` or `.rtsmission` payload to the current format.
  ///
  /// Returns a JSON envelope: `{"ok":true,"data":...}` on success,
  /// `{"ok":false,"error":...}` on failure. The envelope exists so an empty
  /// result cannot be mistaken for a successful migration that wrote nothing.
  String migratePayload({required String payload, required String path}) =>
      bridge.migratePayload(jsonStr: payload, path: path);

  /// Per-cell terrain colours as a flat JSON array of RGB triplets.
  ///
  /// Sourced from the engine rather than recomputed in Dart so the minimap and
  /// the battlefield are the same numbers. The minimap used to carry its own
  /// four-band elevation palette, which is the duplication this removes.
  String appearanceGridJson() => bridge.appearanceGridJson();

  /// Returns and clears the Rust engine's structured diagnostics log.
  ///
  /// Draining is the point: an uncollected warning must not reappear on the
  /// next poll, and a warning nobody collected should not surface later as if
  /// it had just happened.
  String drainDiagnostics() => bridge.drainDiagnostics();

  String saveScene() => bridge.saveScene();

  double loadedSceneScale = 1.0;

  bool loadScene(String json) {
    if (!bridge.loadScene(jsonStr: json)) return false;
    loadedSceneScale =
        (jsonDecode(json)['field_scale'] as num?)?.toDouble().clamp(1, 6) ?? 1.0;
    return true;
  }

  Future<String> saveMap() => bridge.saveMap();

  Future<bool> loadMap(String data) => bridge.loadMap(data: data);

  Uint8List saveSnapshot() => bridge.saveSnapshot();

  bool restoreSnapshot(List<int> data) => bridge.restoreSnapshot(data: data);

  // --- economy -----------------------------------------------------------

  /// Current supply cap, usage and headroom.
  Future<bridge.SupplyState> supplyState() async => bridge.getSupplyState();

  /// Every building the world knows about, with its production queue.
  Future<List<bridge.BuildingState>> buildings() async => bridge.getBuildings();

  /// What [building] can train, from the content table.
  Future<List<bridge.ProductionOption>> productionOptions(BigInt building) async =>
      bridge.getProductionOptions(buildingBits: building);

  /// Queue a unit. Returns a refusal reason, or an empty string on success, so
  /// the caller can explain the click instead of failing silently.
  Future<String> queueProduction(BigInt building, String defId) async =>
      bridge.queueProduction(buildingBits: building, defId: defId);

  Future<bool> cancelProduction(BigInt building) async =>
      bridge.cancelProduction(buildingBits: building);

  Future<bool> setRallyPoint(BigInt building, double x, double y) async =>
      bridge.setRallyPoint(buildingBits: building, x: x, y: y);

  /// Structures the player can consider building.
  Future<List<bridge.ProductionOption>> buildableStructures() async =>
      bridge.getBuildableStructures();

  /// Whether [defId] may be placed here, and the reason if not.
  Future<bridge.Placeability> checkPlacement(String defId, double x, double y) async =>
      bridge.checkStructurePlacement(defId: defId, x: x, y: y);

  /// Places a structure. Returns a refusal reason, or empty on success.
  Future<String> placeStructure(String defId, double x, double y) async =>
      bridge.placeStructure(defId: defId, x: x, y: y);

  Future<bool> demolishBuilding(BigInt building) async =>
      bridge.demolishBuilding(buildingBits: building);

  /// Order a worker onto a specific mine or rift.
  Future<bool> assignWorkerToNode(BigInt worker, BigInt node) async =>
      bridge.assignWorkerToNode(workerBits: worker, nodeBits: node);

  // --- camera, orders, selection ------------------------------------------

  /// The engine's camera. Rust owns it; this is the confirmed value the engine
  /// returned, never a locally-guessed one.
  Future<CameraMirror> camera() async {
    final c = await _maybe(bridge.getCamera());
    return CameraMirror(c.x, c.y, c.zoom, c.halfExtent);
  }

  /// The one camera mutator. The engine clamps and we adopt what it says, so
  /// the mirror cannot drift from the simulation.
  Future<CameraMirror> setCamera(double x, double y, double zoom) async {
    final c = await _maybe(bridge.setCamera(x: x, y: y, zoom: zoom));
    return CameraMirror(c.x, c.y, c.zoom, c.halfExtent);
  }

  Future<CameraMirror> panCamera(double dx, double dy) async {
    final c = await _maybe(bridge.panCamera(dx: dx, dy: dy));
    return CameraMirror(c.x, c.y, c.zoom, c.halfExtent);
  }

  /// Zoom toward a world point (the cursor).
  Future<CameraMirror> zoomCamera(double factor, double fx, double fy) async {
    final c = await _maybe(bridge.zoomCamera(factor: factor, focusX: fx, focusY: fy));
    return CameraMirror(c.x, c.y, c.zoom, c.halfExtent);
  }

  Future<CameraMirror> focusCamera(double x, double y, double zoom) async {
    final c = await _maybe(bridge.focusCamera(x: x, y: y, zoom: zoom));
    return CameraMirror(c.x, c.y, c.zoom, c.halfExtent);
  }

  /// How many units each order reached.
  Future<int> orderStop() async => bridge.orderStop().toInt();
  Future<int> orderHold() async => bridge.orderHold().toInt();
  Future<int> orderAttackMove(double x, double y) async =>
      bridge.orderAttackMove(x: x, y: y).toInt();

  Future<void> selectAddAt(double x, double y) async => bridge.selectAddAt(x: x, y: y);

  Future<void> selectRemoveAt(double x, double y) async =>
      bridge.selectRemoveAt(x: x, y: y);

  Future<void> selectAddArea(double x1, double y1, double x2, double y2) async =>
      bridge.selectAddArea(x1: x1, y1: y1, x2: x2, y2: y2);

  Future<void> selectSameTypeAt(double x, double y) async =>
      bridge.selectSameTypeAt(x: x, y: y);

  Future<void> clearSelection() async => bridge.clearSelection();

  // --- missions ----------------------------------------------------------

  /// Every mission in the campaign, for the briefing screen.
  Future<List<MissionBrief>> missionList() async {
    final raw = await _maybe(bridge.getMissionListJson());
    final decoded = jsonDecode(raw) as List<dynamic>;
    return decoded.map((e) {
      final m = e as Map<String, dynamic>;
      return MissionBrief(
        index: (m['index'] as num).toInt(),
        id: m['id'] as String,
        name: m['name'] as String,
        summary: m['summary'] as String? ?? '',
        briefing: m['briefing'] as String? ?? '',
        debriefing: m['debriefing'] as String? ?? '',
        recon: m['recon'] as String? ?? '',
        objectives: (m['objectives'] as List<dynamic>? ?? const [])
            .map((o) => o.toString())
            .toList(),
        seconds: (m['seconds'] as num?)?.toDouble() ?? 0,
        requires: (m['requires'] as List<dynamic>? ?? const [])
            .map((o) => o.toString())
            .toList(),
        theme: m['theme'] as String? ?? 'temperate',
        operations: m['operations'] as Map<String, dynamic>? ?? const {},
        fieldScale: (m['fieldScale'] as num?)?.toDouble() ?? 1.0,
        region: m['region'] as String? ?? 'Alpine Valley',
      );
    }).toList();
  }

  /// Load a mission by catalogue index. Throws on failure so the screen can say
  /// what happened rather than showing an empty battlefield.
  Future<void> loadMission(int index) async {
    final raw = await _maybe(bridge.loadMission(index: index));
    final m = jsonDecode(raw) as Map<String, dynamic>;
    if (m['error'] != null) {
      throw StateError('mission ${index + 1} failed to load: ${m['error']}');
    }
  }

  /// Live objective state for the HUD.
  Future<List<ObjectiveView>> objectives() async {
    final raw = await _maybe(bridge.getObjectivesJson());
    final decoded = jsonDecode(raw) as List<dynamic>;
    return decoded.map((e) {
      final m = e as Map<String, dynamic>;
      return ObjectiveView(
        label: m['label'] as String,
        complete: m['complete'] as bool,
        fraction: (m['fraction'] as num?)?.toDouble() ?? 0,
        detail: m['detail'] as String? ?? '',
        stakes: m['stakes'] as String? ?? '',
        reaction: m['reaction'] as String? ?? '',
        headquartersLost: m['headquartersLost'] == true,
      );
    }).toList();
  }

  /// A trigger's message, consumed once so it is shown a single time.
  Future<String> takeMissionMessage() async => await _maybe(bridge.takeMissionMessage());

  // --- authoring & publishing platform -----------------------------------

  Future<String> spawnUnitByDefId(String defId, double x, double y) async =>
      await _maybe(bridge.spawnUnitByDefId(defId: defId, x: x, y: y));

  Future<void> selectAnyAt(double x, double y) async => bridge.selectAnyAt(x: x, y: y);

  Future<void> selectAnyArea(double x1, double y1, double x2, double y2) async =>
      bridge.selectAnyArea(x1: x1, y1: y1, x2: x2, y2: y2);

  Future<String> contentJson() async => await _maybe(bridge.getContentJson());

  Future<String> upsertUnitDefinitionJson(String unitJson) async =>
      await _maybe(bridge.upsertUnitDefinitionJson(unitJson: unitJson));

  Future<String> deleteUnitDefinition(String defId) async =>
      await _maybe(bridge.deleteUnitDefinition(defId: defId));

  Future<String> setProductionRulesJson(String rulesJson) async =>
      await _maybe(bridge.setProductionRulesJson(rulesJson: rulesJson));

  Future<void> resetContentDefaults() async => bridge.resetContentDefaults();

  Future<String> exportCurrentMissionJson(String metaJson) async =>
      await _maybe(bridge.exportCurrentMissionJson(metaJson: metaJson));

  Future<String> playtestMissionJson(String missionJson) async =>
      await _maybe(bridge.playtestMissionJson(missionJson: missionJson));

  Future<String> installCampaignJson(String campaignJson) async =>
      await _maybe(bridge.installCampaignJson(campaignJson: campaignJson));

  Future<void> resetCampaignToDefault() async => bridge.resetCampaignToDefault();

  Future<String> activeCampaignMetaJson() async =>
      await _maybe(bridge.getActiveCampaignMetaJson());

  Future<String> missionMarkersJson() async =>
      await _maybe(bridge.getMissionMarkersJson());

  Future<String> missionDocumentJson(int index) async =>
      await _maybe(bridge.getMissionDocumentJson(index: index));

  Future<String> drainAudioEventsJson() async =>
      await _maybe(bridge.drainAudioEventsJson());

  /// Army skins: `{"book": [...], "worn": [one per side]}`.
  String liveriesJson() => bridge.getLiveriesJson();

  /// Returns why the livery was refused, or an empty string.
  String setLivery(int side, String json) {
    try {
      return bridge.setLivery(side: side, liveryJson: json);
    } catch (e) {
      return '$e';
    }
  }

  void setFogOfWar(bool enabled) {
    try {
      bridge.setFogOfWar(enabled: enabled);
    } catch (_) {}
  }

  Future<Uint8List> visibilityGrid() async {
    try {
      return await _maybe(bridge.getVisibilityGrid());
    } catch (_) {
      return Uint8List(0);
    }
  }

  void setSkirmishAi(bool enabled) {
    try {
      bridge.setSkirmishAi(enabled: enabled);
    } catch (_) {}
  }

  Future<String> lastAlertJson() async {
    try {
      return await _maybe(bridge.getLastAlertJson());
    } catch (_) {
      return '';
    }
  }

  Future<int> selectEntityIds(List<BigInt> ids) async {
    try {
      final encoded = jsonEncode(ids.map((id) => id.toString()).toList());
      return await _maybe(bridge.selectEntityIdsJson(idsJson: encoded));
    } catch (_) {
      return 0;
    }
  }

  // --- rendering ---------------------------------------------------------

  Future<Uint8List> renderAtPhase(double phase, {int margin = 0}) =>
      renderWebFrame(phase, margin) ?? renderFrameToBytes();

  Future<Uint8List> renderFrameToBytes() => bridge.renderFrameToBytes();

  Future<void> dispose() async {
    _rendererReady = false;
    _textureId = null;
  }
}
