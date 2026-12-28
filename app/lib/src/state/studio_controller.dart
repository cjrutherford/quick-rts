library;

import 'dart:async';
import 'dart:math' as math;
import '../coords.dart';
import 'dart:convert';
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart';
import 'package:flutter/scheduler.dart';
import '../engine/engine_bootstrap.dart';

import '../audio/mission_voice.dart';
import '../audio/sound_engine.dart';
import 'barks.dart';
import 'web_frame_budget.dart';
import '../data/authoring_models.dart';
import '../data/project_store.dart';
import '../data/save_store.dart';
import '../engine/game_engine.dart';
import '../rust/bridge.dart/api.dart';
import 'frame_signal.dart';
import 'liveries.dart';
import 'pixel_surface.dart';
import 'radio.dart';
import 'tutorial.dart';

part 'studio_actions.dart';

/// Which authoring/erasing tool the pointer uses.
enum EditorTool {
  select,
  placeUnit,
  spawnPlayer,
  spawnEnemy,
  spawnResource,
  spawnAether,
  paintObstacle,
  eraseObstacle,
  raiseElevation,
  lowerElevation,
  paintWater,
  eraseWater,
}

/// Owns all studio state and the frame loop.
///
/// The previous implementation held this state on a `StatefulWidget` and called
/// `setState` every frame, which rebuilt the toolbar, the 400-cell minimap, the
/// inspector and the log panel sixty times a second — and did so even while
/// paused. See [FrameSignal] for how the two tiers of notification are split.
/// The tracker's three sizes, from least map covered to most said.
enum ObjectiveDetail { chip, list, reasons }

class StudioController extends ChangeNotifier {
  StudioController({GameEngine? engine, bool? isWeb, SaveStore? saveStore})
    : engine = engine ?? GameEngine(),
      _saveStore = saveStore,
      isWeb = isWeb ?? kIsWeb;

  final GameEngine engine;
  late final missionVoice = MissionVoice(
    radio: radio,
    changed: () {
      if (!_disposed) notifyListeners();
    },
  );

  void toggleMissionVoice() {
    missionVoice.toggle(objectives);
    notifyListeners();
  }

  final RtsSoundEngine sound = RtsSoundEngine();
  String _lastAudioGameStatus = 'PLAYING';

  /// Chooses text barks for order and selection cues (presentation only).
  final BarkPicker barks = BarkPicker();
  // A selection blip must never suppress the immediately following order.
  final _contacts = BarkPicker(cooldown: Duration.zero);
  final _orders = BarkPicker(cooldown: const Duration(milliseconds: 1050));

  /// What a unit just answered. Separate from [radio] so that ordering troops
  /// about never talks over the story.
  String? unitReply;
  DateTime? _barkShownAt;
  static const Duration _barkLifetime = Duration(seconds: 4);

  /// Shows the bark for [cueKind] (`order_move`, `ui_select`, ...) spoken by
  /// the unit with definition [unitId] in the unit reply chip.
  /// A no-op when the cue has no bark, the unit has none, or the cooldown holds.
  void showBark(String cueKind, String unitId) {
    final key = barkKeyForCue(cueKind);
    if (key == null || unitId.isEmpty) return;
    final def = unitDefinitions.where((d) => d.id == unitId).firstOrNull;
    if (def == null) return;
    final selection = key == 'select';
    final text = (selection ? barks : _orders).pick(def, key);
    if (text == null) return;
    if (!selection && isGameMode && !briefingVisible && gameStatus == 'PLAYING') {
      missionVoice.acknowledge(unitId, text.substring(def.name.length + 2));
    }
    unitReply = text;
    _barkShownAt = DateTime.now();
    notifyListeners();
  }

  void _announceContact(String unitId) {
    if (!isGameMode || briefingVisible || gameStatus != 'PLAYING') return;
    final def = unitDefinitions.where((d) => d.id == unitId).firstOrNull;
    // The engine already gates first contact. Vary the response by crew
    // without letting a recent move or selection suppress this report.
    final response = _contacts.pick(def, 'attack');
    if (response != null && def != null) {
      missionVoice.acknowledge(unitId, response.substring(def.name.length + 2));
      unitReply = response;
    } else {
      missionVoice.acknowledge('vanguard_commander', 'Contact, opening fire!');
      unitReply = "${def?.name ?? 'Command'}: Under attack!";
    }
    _barkShownAt = DateTime.now();
    notifyListeners();
  }

  /// Soft blip (and a select bark) when a selection action left units selected.
  void playSelectionFeedback() {
    final selected = selectedUnits;
    if (selected.isEmpty) return;
    sound.playEvent('ui_select');
    final mine = selected.where((u) => u.alliance == 0 && u.defId.isNotEmpty);
    if (mine.isNotEmpty) showBark('ui_select', mine.first.defId);
  }

  /// Low buzz for a refused or impossible command.
  void playErrorFeedback() => sound.playEvent('ui_error');

  void _expireBark() {
    final shown = _barkShownAt;
    if (shown == null) return;
    if (DateTime.now().difference(shown) > _barkLifetime) {
      unitReply = null;
      _barkShownAt = null;
    }
  }

  bool get soundEnabled => sound.enabled;

  void toggleSound() {
    sound.enabled = !sound.enabled;
    sound.unlock();
    if (sound.enabled) sound.playEvent('weapon_fire');
    notifyListeners();
  }

  /// Fog of War vision masking (enabled in Game Mode, off in Studio Editor).
  bool fogOfWarEnabled = false;

  /// Latest row-major visibility bytes (`0` shroud, `1` fog, `2` vision).
  Uint8List visibilityGrid = Uint8List(0);

  /// RTS Control Groups (`1..9` -> set of unit entity IDs).
  final Map<int, Set<BigInt>> controlGroups = <int, Set<BigInt>>{};
  int? _lastRecalledGroup;
  DateTime _lastRecalledAt = DateTime.fromMillisecondsSinceEpoch(0);

  /// Latest battlefield alert coordinate (under attack or incoming wave).
  ({double x, double y})? lastAlert;

  void updateFogOfWar(bool enabled) {
    fogOfWarEnabled = enabled;
    engine.setFogOfWar(enabled);
    invalidateScene(map: true);
    notifyListeners();
  }

  void toggleFogOfWar() => updateFogOfWar(!fogOfWarEnabled);

  /// Assign currently selected player units to RTS Control Group `slot` (`1..9`).
  void assignControlGroup(int slot) {
    if (slot < 1 || slot > 9) return;
    final ids = units
        .where((u) => u.isSelected && u.alliance == 0)
        .map((u) => u.id)
        .toSet();
    if (ids.isEmpty) return;
    controlGroups[slot] = ids;
    tutorial.observe(TutorialEvent.assignGroup);
    sound.playEvent('order_hold');
    log('Assigned ${ids.length} unit(s) to Control Group $slot.');
    notifyListeners();
  }

  /// Number of still-living units in Control Group `slot`.
  int controlGroupCount(int slot) {
    final ids = controlGroups[slot];
    if (ids == null || ids.isEmpty) return 0;
    final live = units.map((u) => u.id).toSet();
    return ids.where(live.contains).length;
  }

  /// Recall Control Group `slot`. Double-tapping within 420ms centers the camera
  /// on the group's average position.
  Future<void> recallControlGroup(int slot) async {
    final ids = controlGroups[slot];
    if (ids == null || ids.isEmpty) return;
    final liveMap = {for (final u in units) u.id: u};
    final aliveIds = ids.where(liveMap.containsKey).toList();
    if (aliveIds.isEmpty) {
      controlGroups.remove(slot);
      notifyListeners();
      return;
    }
    controlGroups[slot] = aliveIds.toSet();
    await engine.selectEntityIds(aliveIds);
    tutorial.observe(TutorialEvent.recallGroup);
    invalidateScene();

    final now = DateTime.now();
    final isDoubleTap =
        _lastRecalledGroup == slot &&
        now.difference(_lastRecalledAt).inMilliseconds <= 420;
    _lastRecalledGroup = slot;
    _lastRecalledAt = now;

    if (isDoubleTap) {
      var sx = 0.0;
      var sy = 0.0;
      for (final id in aliveIds) {
        final u = liveMap[id]!;
        sx += u.x;
        sy += u.y;
      }
      await StudioCommands(this).focusCamera(sx / aliveIds.length, sy / aliveIds.length);
    }
    notifyListeners();
  }

  static const escortSix = 'Escort Six to HQ';

  MissionMarker _liveMarker(MissionMarker marker) {
    if (!ironPassPilot || marker.label != escortSix) return marker;
    final truck = units
        .where((u) => u.defId == 'vanguard_supply_truck' && u.alliance == 0)
        .firstOrNull;
    if (truck == null) return marker;
    return MissionMarker(kind: 'escort', label: marker.label, x: truck.x, y: truck.y);
  }

  Future<void> locateObjective(MissionMarker objective) async {
    objectiveDetail = ObjectiveDetail.chip;
    final marker = _liveMarker(objective);
    final zone = marker.kind == 'hold_zone';
    final x = zone ? (marker.x0 + marker.x1) / 2 : marker.x;
    final y = zone ? (marker.y0 + marker.y1) / 2 : marker.y;
    await StudioCommands(this).focusCamera(
      x,
      y,
      zoom: ironPassPilot && marker.label == escortSix
          ? 4.2
          : storyChapter > 0 && camZoom < 2
          ? StudioCommands(this).missionFramingZoom
          : null,
    );
    if (_disposed) return;
    orderPing = OrderPing(x, y, DateTime.now());
    notifyListeners();
  }

  BigInt? _lastRift;

  Future<void> locateAether() async {
    final rifts = units.where((u) => u.alliance == 4 && u.resourceRemaining > 0).toList()
      ..sort((a, b) => a.id.compareTo(b.id));
    if (rifts.isEmpty) return;
    final index = rifts.indexWhere((u) => u.id == _lastRift);
    final rift = rifts[(index + 1) % rifts.length];
    _lastRift = rift.id;
    await StudioCommands(this).focusCamera(rift.x, rift.y);
    orderPing = OrderPing(rift.x, rift.y, DateTime.now());
    notifyListeners();
  }

  /// Snap the camera to the most recent combat or wave alert (`Space` hotkey).
  Future<void> jumpToLastAlert() async {
    final a = lastAlert;
    if (a == null) return;
    await StudioCommands(this).focusCamera(a.x, a.y);
    tutorial.observe(TutorialEvent.alertJump);
    sound.playEvent('order_move');
  }

  final bool isWeb;

  /// In-game "Basic Training" coach; see [TutorialCoach].
  late final TutorialCoach tutorial = TutorialCoach(onDone: _onTutorialDone);

  /// Session choice shared by retries and subsequent campaign chapters.
  bool veteranWaves = false;

  /// `null` until the player touches it, then it follows [guidedTutorial].
  bool? _guidedTutorialChoice;
  bool get guidedTutorial => _guidedTutorialChoice ?? !project.tutorialDone;
  set guidedTutorial(bool v) {
    _guidedTutorialChoice = v;
    notifyListeners();
  }

  void _onTutorialDone() {
    project.tutorialDone = true;
    _guidedTutorialChoice = false;
    project.persistTutorial();
  }

  final SaveStore? _saveStore;
  late final ProjectStore project = ProjectStore(engine, saveStore: _saveStore);
  final FrameSignal frame = FrameSignal();

  /// Free-play scenarios the engine can actually load.
  ///
  /// This list used to name "Mission 2: The Obsidian Spires" and "Mission 3:
  /// Convergence at Crucible Vale" -- neither exists, and both were aliases for
  /// the real missions under the wrong name. The campaign itself is no longer
  /// listed here at all: it is data, read through [campaignMissions].
  static const List<String> scenarios = [
    'Mission 1: Siege of Iron Pass',
    'Skirmish',
    'Mining Camp',
  ];

  static const String firstScenario = 'Mission 1: Siege of Iron Pass';

  /// Position in [scenarios], or -1 for a scenario that is not listed.
  static int scenarioIndexOf(String scenario) => scenarios.indexOf(scenario);

  // --- view state --------------------------------------------------------

  bool initialized = false;

  /// Why the renderer could not start, when it could not.
  ///
  /// Non-null means the battlefield will stay blank, and the canvas shows the
  /// WebGPU walkthrough instead of a spinner. Null on a healthy start, including
  /// desktop, where the engine never touches the browser's WebGPU.
  String? rendererFailure;

  /// Whether the walkthrough should be shown instead of a spinner.
  ///
  /// Requires both halves: the renderer actually failed, *and* the browser told
  /// us it has no adapter. Either alone is not enough. A renderer failure with a
  /// working adapter is some other fault and would be misdiagnosed as a browser
  /// problem; and showing the card before the probe has answered would accuse a
  /// capable browser of being incapable.
  bool get needsWebgpuHelp => rendererFailure != null && engine.webgpu.blocked;

  /// True while the walkthrough's "check again" is in flight.
  ///
  /// Separate from the probe itself so the button can disable itself. Without it
  /// the button stays live during the await and a second press starts a second
  /// probe.
  bool recheckingWebgpu = false;

  void beginWebgpuRecheck() {
    recheckingWebgpu = true;
    notifyListeners();
  }

  void endWebgpuRecheck() {
    recheckingWebgpu = false;
    notifyListeners();
  }

  /// Re-ask the browser whether it can give us a GPU.
  ///
  /// For the walkthrough's "check again": the player has just changed a browser
  /// setting, and a page reload is not always what they did.
  Future<void> recheckWebgpu() async {
    await engine.recheckWebgpuSupport(notifyListeners);
  }

  /// True when compiled/launched as a standalone game runtime (`MODE=game`).
  /// Distinguishes a shipped player build from a designer playtesting inside
  /// the Studio.
  final bool isStandaloneGameBuild =
      const String.fromEnvironment('MODE', defaultValue: 'editor') == 'game';

  bool isGameMode =
      const String.fromEnvironment('MODE', defaultValue: 'editor') == 'game';
  bool isPlaying = false;
  EditorTool activeTool = EditorTool.select;

  /// Definition ID placed by [EditorTool.placeUnit].
  String selectedPlaceDefId = 'vanguard_infantry';

  /// Live content catalog (built-in + custom definitions) mirrored from Rust.
  List<UnitDefModel> unitDefinitions = const [];
  List<ProductionRuleModel> productionRules = const [];

  /// Working story & mission metadata in the Mission Designer.
  MissionDraft missionDraft = MissionDraft();

  /// Working multi-mission campaign sequence in the Campaign Publisher.
  CampaignDraft campaignDraft = CampaignDraft();

  /// Active campaign metadata (built-in or loaded `.rtscampaign`).
  CampaignMeta activeCampaignMeta = CampaignMeta.builtInFallback;

  /// Discovered `.rtscampaign` packages available to play or load.
  List<InstalledCampaignEntry> installedCampaigns = const [];

  /// Objective markers (hold zones, reach/escort points) for canvas overlays.
  List<MissionMarker> missionMarkers = const [];

  List<MissionMarker> get pendingMarkers => !isGameMode
      ? const []
      : [
          for (final marker in missionMarkers)
            if (!objectives.any(
              (o) => o.label == marker.label && (o.complete || o.detail == 'waiting'),
            ))
              _liveMarker(marker),
        ];

  /// True while playtesting the Mission Designer draft directly.
  bool isPlaytestingCustomMission = false;
  String? _prePlaytestSceneSnapshot;
  String? _playtestDocument;

  /// Snapshot-based Undo / Redo stacks for editor map & unit operations.
  final List<String> _undoStack = <String>[];
  final List<String> _redoStack = <String>[];
  static const int _maxUndoEntries = 30;

  bool get canUndo => _undoStack.isNotEmpty;
  bool get canRedo => _redoStack.isNotEmpty;

  UnitDefModel? unitDefById(String defId) {
    for (final d in unitDefinitions) {
      if (d.id == defId) return d;
    }
    return null;
  }

  /// Camera centre, adopted from the engine after every mutation. See
  /// [CameraMirror]: this is a mirror of Rust's value, not a second source.
  double camX = 0;
  double camY = 0;

  /// Zoom factor; 1.0 shows the whole map.
  double camZoom = 1.0;

  /// Half the visible world extent. The painters and hit-testing all derive
  /// from this one number.
  double camHalfExtent = 1.0;

  /// The battlefield pane's size, so the minimap can outline what it shows.
  ui.Size canvasSize = const ui.Size(1, 1);

  /// Keys currently held for camera panning, so the frame loop can repeat.
  final Set<int> _heldCameraKeys = <int>{};

  /// Screen-edge scroll direction in Game Mode (`(-1..1, -1..1)`), zero when idle.
  ui.Offset edgePanDir = ui.Offset.zero;

  /// True while a middle-button pan drag is in progress.
  bool panningCamera = false;

  /// True while an attack-move order is waiting for a destination click.
  bool armedAttackMove = false;

  /// A Space tap jumps on release. Starting a drag consumes the tap.
  bool alertJumpPending = false;
  final _panClock = Stopwatch()..start();

  /// Physical key codes for panning, mapped to world-space direction
  /// (`+Y` is north / top of screen, `+X` is east / right of screen).
  ///
  /// Key codes rather than `LogicalKeyboardKey` so this file stays free of the
  /// services import; WASD and the arrow cluster are the same actions.
  static const Map<int, ui.Offset> panKeys = <int, ui.Offset>{
    87: ui.Offset(0, 1), // W (north)
    83: ui.Offset(0, -1), // S (south)
    65: ui.Offset(-1, 0), // A (west)
    68: ui.Offset(1, 0), // D (east)
    38: ui.Offset(0, 1), // Up (north)
    40: ui.Offset(0, -1), // Down (south)
    37: ui.Offset(-1, 0), // Left (west)
    39: ui.Offset(1, 0), // Right (east)
  };
  double brushRadius = 0.15;
  double brushStrength = 0.1;

  String selectedScenario = firstScenario;
  String gameStatus = 'PLAYING';
  BigInt simulationChecksum = BigInt.zero;
  int playerGold = 0;
  int playerAether = 0;

  // --- economy (Slice 4) --------------------------------------------------

  /// Supply granted by owned buildings, used, and headroom.
  SupplyState supply = const SupplyState(cap: 0, used: 0, remaining: 0);

  /// Every building the world knows about, with its production queue.
  List<BuildingState> buildings = const [];

  /// Structures the player may consider building.
  List<ProductionOption> buildableStructures = const [];

  /// The structure queued for placement, or null when not in build mode.
  ProductionOption? pendingStructure;

  /// Where the pending structure would land, and whether it may.
  bool placementAllowed = false;

  /// Why placement is refused. Shown next to the ghost so the rule is legible
  /// rather than mysterious.
  String placementReason = '';

  /// The building whose production panel is open.
  BigInt? focusedBuilding;

  // --- missions (Slice 6) -------------------------------------------------

  /// Live objective progress for the HUD.
  List<ObjectiveView> objectives = const [];

  /// Story lines and title cards waiting to be shown.
  final RadioDesk radio = RadioDesk();

  /// How much of the objective tracker is open.
  ObjectiveDetail objectiveDetail = ObjectiveDetail.chip;

  void cycleObjectives() {
    objectiveDetail = ObjectiveDetail
        .values[(objectiveDetail.index + 1) % ObjectiveDetail.values.length];
    notifyListeners();
  }

  void dismissRadio() {
    radio.dismiss();
    notifyListeners();
  }

  /// Army skins, for both the game and the Studio.
  late final LiveryRack liveries = LiveryRack(engine, () => project)
    ..addListener(notifyListeners);

  void _openMission() {
    radio.clear();
    unitReply = null;
    final number = RegExp(r'^Mission (\d+):\s*').firstMatch(missionTitle);
    final first = objectives
        .where((o) => !o.complete && o.detail != 'waiting')
        .firstOrNull;
    radio.announce(
      StoryMoment(
        kicker: number == null ? 'MISSION' : 'MISSION ${number.group(1)}',
        title: missionTitle.substring(number?.end ?? 0),
        body: first?.stakes ?? '',
      ),
    );
  }

  /// Turns objective progress into story: what fell, what it meant to
  /// somebody, and what it makes possible next.
  void _narrateProgress(List<ObjectiveView> before) {
    if (before.length != objectives.length) return;
    ObjectiveView? done;
    for (final (i, now) in objectives.indexed) {
      if (now.label != before[i].label) return;
      if (now.complete && !before[i].complete) {
        done ??= now;
      }
    }
    // The debrief shows the last reaction. Avoid a second fanfare and a
    // title card behind it on the winning tick.
    if (gameStatus == 'VICTORY') return;
    if (done != null) {
      invalidateScene(map: true);
      sound.playEvent('objective');
      radio.announce(
        StoryMoment(kicker: 'OBJECTIVE COMPLETE', title: done.label, won: true),
      );
    }
  }

  /// True while the briefing screen is up. Off by default: the studio opens on
  /// the editor, and "Play Campaign" is what leads to the briefing.
  bool briefingVisible = false;

  /// True once the loaded mission's objectives are met and the completion
  /// screen is up. Drives the between-mission summary and the route onward.
  bool missionComplete = false;
  bool previewVeterans = false;

  /// Demo mode override allowing instant access to all 10 campaign chapters.
  bool demoUnlockAll = false;

  /// Elapsed mission time in seconds, for the completion summary.
  double gameSpeed = .75;
  final _simulationClock = Stopwatch();
  double _tickCredit = 0;
  int _missionTicks = 0;
  double get missionElapsed => _missionTicks / 60;

  /// Cached campaign list, so the briefing does not re-read the engine on every
  /// rebuild.
  List<MissionBrief> _missionCache = const [];

  List<MissionBrief> get campaignMissions => _missionCache;

  /// Which mission is loaded, for the status bar and HUD title.
  String missionId = '';
  static const ironPassId = 'mission_1_siege_of_iron_pass';
  static const chapterIds = [
    'mission_1_siege_of_iron_pass',
    'mission_2_the_long_road',
    'mission_3_hold_the_line',
    'mission_4_obsidian_spire',
    'mission_5_last_stand',
    'mission_6_brood_basin',
    'mission_7_shattered_causeway',
    'mission_8_valley_of_three_banners',
    'mission_9_citadel_of_glass',
    'mission_10_crown_of_ashvale',
  ];
  int get storyChapter =>
      isGameMode && !isPlaytestingCustomMission && !activeCampaignMeta.custom
      ? chapterIds.indexOf(missionId) + 1
      : 0;
  bool get ironPassPilot =>
      isGameMode &&
      !isPlaytestingCustomMission &&
      !activeCampaignMeta.custom &&
      missionId == ironPassId;

  /// The loaded mission's display name, taken from its document.
  double fieldScale = 1.0;
  String? nextBriefingId;
  String missionTitle = '';

  bool get isPlacingStructure => pendingStructure != null;

  /// Production options per building definition.
  ///
  /// Options depend only on what a building *is*, never on its state, so they
  /// are fetched once per definition and cached. Fetching them per rebuild
  /// would turn every panel repaint into a bridge round trip.
  final Map<String, List<ProductionOption>> _productionOptions =
      <String, List<ProductionOption>>{};

  List<ProductionOption> productionOptionsForDef(String defId) =>
      _productionOptions[defId] ?? const [];

  /// Fills the option cache for any definition not yet seen.
  Future<void> _refreshProductionOptions() async {
    for (final building in buildings) {
      if (building.defId != 'vanguard_lab' &&
          _productionOptions.containsKey(building.defId)) {
        continue;
      }
      _productionOptions[building.defId] = await engine.productionOptions(
        building.entityBits,
      );
    }
  }

  List<UnitBridge> units = const [];
  List<bool> mapGrid = const [];
  List<double> mapElevation = const [];

  /// Per-cell terrain colours from the engine, row-major RGB triplets.
  ///
  /// Empty until the first map load. The minimap falls back to a flat neutral
  /// fill in that window rather than guessing colours from elevation -- a
  /// plausible-looking wrong palette is worse than an obviously empty one.
  List<({int r, int g, int b})> mapAppearance = const [];

  /// A recently issued move order, drawn as a transient marker so the player
  /// gets confirmation the click landed. Previously the only feedback was a log
  /// line, which meant an order that did nothing looked identical to one that
  /// did.
  OrderPing? orderPing;

  String lastAction = 'Initialised RTS Studio.';
  final List<String> logs = <String>['RTS Studio Initialized.'];

  int leftPanelTabIndex = 0;

  /// Which view the right panel shows: 0 = properties inspector,
  /// 1 = production and structures.
  int rightPanelTabIndex = 0;

  // Inspector mirror of the first selected unit.
  double inspectorSpeed = 2.0;
  double inspectorR = 0.2;
  double inspectorG = 0.8;
  double inspectorB = 0.2;

  /// Latest GPU frame, when the WGPU renderer is producing pixels.
  final PixelSurface surface = PixelSurface();

  // Extra physical pixels around the live map hide short readback delays.
  int get frameMargin => isWeb && isGameMode && !hasGameSurface ? 24 : 0;
  int presentedMargin = 0;
  CameraMirror? presentedCamera;
  ui.Image? get pixelImage => surface.image;
  bool get hasPixelImage => surface.hasImage;

  List<UnitBridge> get selectedUnits =>
      units.where((u) => u.isSelected).toList(growable: false);

  int get vanguardCount => units.where((u) => u.alliance == 0).length;

  int get hostileCount => units.where((u) => u.alliance == 1 || u.alliance == 2).length;

  // --- frame loop --------------------------------------------------------

  /// Target frame period. The simulation itself is a fixed 60 Hz step in Rust.
  static const int _frameBudgetMs = 16;

  /// Status readouts (gold, checksum, victory state) do not need to update
  /// every frame. Five per second is imperceptible and removes four of every
  /// five full-tree rebuilds.
  static const int _statusIntervalMs = 200;

  bool _running = false;
  bool _disposed = false;

  /// Units moved and the canvas needs repainting.
  bool _sceneDirty = true;

  /// Terrain changed and the grid/elevation arrays need re-reading.
  bool _mapDirty = true;

  DateTime _lastStatusAt = DateTime.fromMillisecondsSinceEpoch(0);

  /// Set when an action may have changed gold, status or the checksum.
  ///
  /// Without this the loop still polls three values five times a second while
  /// the studio sits idle and paused, which is not "0% CPU" by any honest
  /// measure.
  bool _statusStale = true;

  /// Diagnostic counters, asserted by tests.
  int frames = 0;
  int idleFrames = 0;
  int statusNotifications = 0;
  int sceneNotifications = 0;

  /// Public seam for the command extension in `studio_actions.dart`, which
  /// cannot reach `ChangeNotifier.notifyListeners` directly.
  void notifyStateChanged() => notifyListeners();

  void log(String message) {
    debugPrint(message);
    lastAction = message;
    logs.insert(0, '[${_clock()}] $message');
    if (logs.length > 50) logs.removeLast();
    notifyListeners();
  }

  static String _clock() {
    final now = TimeOfDayNow();
    return '${now.hour.toString().padLeft(2, '0')}:'
        '${now.minute.toString().padLeft(2, '0')}:'
        '${now.second.toString().padLeft(2, '0')}';
  }

  // --- lifecycle ---------------------------------------------------------

  Future<void> init() async {
    project.bindLog(log);
    await project.loadSave();
    // Engine-side diagnostics land in the same log, so a failure raised before
    // any user action is still visible.
    GameEngine.onDiagnostic = log;

    // One renderer on every target. The web branch used to skip this entirely and
    // draw the battlefield with a second renderer in Dart; both paths now go
    // through the Rust/wgpu renderer and differ only in how frames reach the
    // screen.
    // Ask what the browser can give us *before* creating the renderer, so a
    // player without WebGPU gets an explanation rather than a spinner.
    await engine.refreshWebgpuSupport();
    if (engine.webgpu.blocked) {
      log('WebGPU unavailable: ${engine.webgpu}');
    }

    log('Initialising Rust renderer...');
    try {
      await engine.createRenderer(isWeb: isWeb);
      log('Rust renderer ready.');
    } catch (e) {
      // Recorded rather than rethrown.
      //
      // This used to rethrow, which meant the app was never initialised, so the
      // canvas showed its loading spinner for ever and the only explanation was
      // a line in a console nobody opens. A browser with no WebGPU adapter is a
      // foreseeable condition with a known remedy, and the UI has a walkthrough
      // for it -- but the UI can only render if startup carries on.
      rendererFailure = '$e';
      log('Rust renderer unavailable ($e). The walkthrough will be shown.');
    }
    if (!isWeb) {
      await engine.registerNativeTexture();
      final id = engine.textureId;
      if (id != null) log('Native texture registered: $id');
    }

    liveries.restore();

    if (!await StudioCommands(this).loadScenario(selectedScenario)) {
      log('Failed to load scenario "$selectedScenario".');
    }

    await StudioCommands(this).refreshContentCatalog(notify: false);
    await StudioCommands(this).refreshCampaignMeta(notify: false);

    // A standalone game runtime opens on the Campaign Briefing / Launcher so
    // the player can pick a campaign and read the mission briefing before
    // deploying, rather than being dropped unbriefed onto an active battlefield.
    if (isGameMode) {
      if (isStandaloneGameBuild) {
        briefingVisible = true;
        isPlaying = false;
      } else {
        isPlaying = true;
      }
    }

    if (const bool.fromEnvironment('OPEN_BRIEFING')) {
      briefingVisible = true;
      isPlaying = false;
    }

    // Adopt the engine's camera before the first frame, so the painter never
    // renders a view the simulation has already moved away from.
    await syncCamera(notify: false);

    _sceneDirty = true;
    _mapDirty = true;
    initialized = true;
    notifyListeners();

    start();

    // Load project campaign draft & scan installed `.rtscampaign` bundles
    // asynchronously after startup so disk I/O never stalls the first frame.
    unawaited(_loadDiskCampaigns());
  }

  Future<void> _loadDiskCampaigns() async {
    final savedDraft = await project.loadCampaignDraft();
    if (savedDraft != null && !_disposed) {
      campaignDraft = savedDraft;
    }
    if (!_disposed) {
      await StudioCommands(this).refreshInstalledCampaigns();
    }
  }

  void start() {
    if (_running) return;
    _running = true;
    unawaited(_loop());
  }

  Future<void> _loop() async {
    Duration? previousVsync;
    Duration? vsync;
    while (_running && !_disposed) {
      final started = DateTime.now();
      try {
        // Callback execution can be late even when display refreshes are
        // evenly spaced. Sample movement at the browser's frame timestamp.
        final interval = previousVsync == null || vsync == null
            ? null
            : vsync - previousVsync;
        previousVsync = vsync;
        await _frame(interval);
      } catch (e, st) {
        // A swallowed frame error is how a broken canvas looks identical to a
        // slow one. Report it once per second rather than every frame.
        final now = DateTime.now();
        if (now.difference(_lastErrorAt) > const Duration(seconds: 1)) {
          _lastErrorAt = now;
          log('Frame error: $e');
          debugPrintStack(stackTrace: st);
        }
      }
      if (hasGameSurface && isPlaying && !_disposed) {
        // Resume in Flutter's mid-frame microtasks before overlays are painted.
        final next = Completer<Duration>();
        SchedulerBinding.instance.scheduleFrameCallback((time) => next.complete(time));
        vsync = await next.future;
        continue;
      }
      vsync = previousVsync = null;
      final elapsed = DateTime.now().difference(started).inMilliseconds;
      final remaining = _frameBudgetMs - elapsed;
      if (remaining > 0) {
        await Future<void>.delayed(Duration(milliseconds: remaining));
      }
    }
  }

  DateTime _lastErrorAt = DateTime.fromMillisecondsSinceEpoch(0);

  /// Whether the renderer was ready on the previous pass, so the transition can be
  /// detected. See [_frame].
  bool _rendererWasReady = false;

  Future<void> _frame(Duration? interval) async {
    if (!initialized || _disposed) return;
    frames++;

    // The engine advances in fixed 1/60 s steps. Never replay a long stall.
    final micros = (interval ?? _simulationClock.elapsed).inMicroseconds.clamp(0, 100000);
    _simulationClock
      ..reset()
      ..start();
    if (!isPlaying) {
      _tickCredit = 0;
    } else {
      _tickCredit += micros * 60 * (isGameMode ? gameSpeed : 1) / 1000000;
      while (_tickCredit >= 1 && isPlaying && !_disposed) {
        _tickCredit--;
        await engine.tick();
        if (isGameMode) _missionTicks++;
        _sceneDirty = true;
      }
    }

    final elapsed = (interval ?? _panClock.elapsed).inMicroseconds;
    _panClock.reset();
    if (_heldCameraKeys.isNotEmpty || (isGameMode && edgePanDir != ui.Offset.zero)) {
      // Bound the first frame after a suspended browser tab.
      await applyHeldCameraPan(elapsed.clamp(0, 50000) / Duration.microsecondsPerSecond);
    }

    // Construction finishing is itself a reason to draw.
    //
    // In a browser the renderer takes a second or two to come up -- it awaits the
    // adapter request -- so on the first pass `_sceneDirty` is cleared and
    // `rendererReady` is still false, which means no frame is ever pulled. Nothing
    // downstream sets the scene dirty again: the status tick only fires while
    // playing or already stale, so a paused studio sits on a blank battlefield
    // until the player happens to click something.
    //
    // This never showed up on the desktop, where the renderer exists before the
    // loop starts and `rendererReady` is true on the very first frame.
    final rendererUp = engine.rendererReady;
    if (rendererUp && !_rendererWasReady) {
      _sceneDirty = true;
    }
    _rendererWasReady = rendererUp;

    final now = DateTime.now();
    // Status is only worth reading when something could have changed: either
    // the simulation is running, or an action marked the readout stale.
    final statusDue =
        (isPlaying || _statusStale) &&
        now.difference(_lastStatusAt).inMilliseconds >= _statusIntervalMs;

    // The point of this branch: a paused, idle studio does no engine work and
    // triggers no rebuild at all.
    if (!_sceneDirty && !statusDue && !(isWeb && isPlaying)) {
      idleFrames++;
      return;
    }

    // Fractional steps move the displayed units even between simulation ticks.
    final direct = hasGameSurface && rendererUp;
    if (direct && isPlaying) {
      webFrameBudget.record(
        Duration(microseconds: micros),
        width: engine.viewportWidth,
        height: engine.viewportHeight,
      );
    }
    if (direct && (_sceneDirty || isPlaying)) {
      // The canvas and health bars use one snapshot at the same fractional tick.
      units = presentGameFrame(isPlaying ? _tickCredit.clamp(0.0, 1.0) : 1);
      frame.pulse();
    } else if (isWeb && isPlaying && !_sceneDirty && rendererUp) {
      await _refreshPixelImage();
    }
    if (_sceneDirty) {
      if (!direct) units = await engine.unitList();
      if (_mapDirty) {
        mapGrid = await engine.mapGrid();
        if (mapGrid.isNotEmpty) {
          MapGrid.size = math.sqrt(mapGrid.length).round();
        }
        mapElevation = await engine.mapElevation();
        mapAppearance = _fetchAppearance();
        missionMarkers = await _fetchMissionMarkers();
        _mapDirty = false;
      }
      _syncInspectorFromSelection();
      _sceneDirty = false;
      sceneNotifications++;

      if (engine.rendererReady && !direct) {
        await _refreshPixelImage();
      }
      await _drainAudioEvents();
      // Web presents asynchronously and pulses when its image is ready.
      if (!isWeb || !engine.rendererReady) frame.pulse();
    }

    if (statusDue) {
      playerGold = await engine.playerGold();
      playerAether = await engine.playerAether();
      gameStatus = engine.gameStatus();
      if (gameStatus != _lastAudioGameStatus) {
        if (gameStatus == 'VICTORY') {
          sound.playEvent('victory');
        } else if (gameStatus == 'DEFEAT') {
          sound.playEvent('defeat');
        }
        _lastAudioGameStatus = gameStatus;
      }
      simulationChecksum = await engine.simulationChecksum();
      // Supply and queues move every tick, so they ride the same 5 Hz pull as
      // the treasury rather than adding another round trip per frame.
      // Pull the camera rather than only pushing it. The engine is the source
      // of truth, so a change made anywhere -- a minimap click, a scene load, or
      // a clamp the client did not anticipate -- is adopted here instead of
      // leaving the mirror stale.
      syncCamera(notify: false);
      supply = await engine.supplyState();
      // Objectives move every tick, so they ride the same pull as the rest.
      final previous = objectives;
      objectives = await engine.objectives();
      _expireBark();
      final message = await engine.takeMissionMessage();
      radio.tick();
      if (!isGameMode) radio.receive(message);
      if (isGameMode && !briefingVisible && !_disposed) {
        if (isPlaying && gameStatus == 'PLAYING') {
          sound.battlefieldUpdate();
        }
        if (isPlaying && (gameStatus == 'PLAYING' || gameStatus == 'VICTORY')) {
          _narrateProgress(previous);
        }
        if (ironPassPilot &&
            gameStatus == 'PLAYING' &&
            message.startsWith('[Archon Kael]') &&
            !radio.log.any((call) => call.speaker == 'Archon Kael')) {
          sound.playEvent('pass_bell');
        }
        missionVoice.update(objectives, message, gameStatus);
        if (gameStatus == 'DEFEAT') isPlaying = false;
      }

      // Victory is detected here rather than pushed, because the completion
      // screen is a UI decision and the engine has no opinion about it.
      if (isGameMode &&
          !briefingVisible &&
          !missionComplete &&
          gameStatus == 'VICTORY' &&
          objectives.isNotEmpty) {
        onMissionVictory();
      }
      buildings = await engine.buildings();
      buildableStructures = await engine.buildableStructures();
      await _refreshProductionOptions();
      if (fogOfWarEnabled) {
        visibilityGrid = await engine.visibilityGrid();
      } else if (visibilityGrid.isNotEmpty) {
        visibilityGrid = Uint8List(0);
      }
      await _pollLastAlert();
      drainEngineDiagnostics();

      _lastStatusAt = now;
      _statusStale = false;
      statusNotifications++;
      notifyListeners();
    }
  }

  /// Fetches and parses the engine's appearance grid.
  ///
  /// The whole call is guarded, not just the decode. A convenience fetch for the
  /// minimap must not be able to throw out of the status pull and stall the frame
  /// loop with it -- which is exactly what happened when this was first added and
  /// the bridge call sat outside the try.
  List<({int r, int g, int b})> _fetchAppearance() {
    try {
      return _parseAppearance(engine.appearanceGridJson());
    } catch (e) {
      debugPrint('Appearance grid unavailable: $e');
      return const [];
    }
  }

  Future<List<MissionMarker>> _fetchMissionMarkers() async {
    try {
      final raw = await engine.missionMarkersJson();
      if (raw.isEmpty || raw == '[]') return const [];
      final decoded = jsonDecode(raw) as List<dynamic>;
      return decoded
          .map((e) => MissionMarker.fromJson(Map<String, dynamic>.from(e as Map)))
          .toList(growable: false);
    } catch (_) {
      return const [];
    }
  }

  /// Parses the engine's appearance grid.
  ///
  /// Tolerates malformed input by yielding an empty list rather than throwing:
  /// the minimap is a convenience, and it must not be able to take down the frame
  /// loop that fetches it.
  static int _channelToByte(num v) {
    final scaled = v <= 1.0 && v >= 0.0 ? v * 255.0 : v.toDouble();
    return scaled.round().clamp(0, 255);
  }

  static List<({int r, int g, int b})> _parseAppearance(String raw) {
    if (raw.isEmpty) return const [];
    try {
      final decoded = jsonDecode(raw) as List;
      if (decoded.isEmpty) return const [];
      return [
        for (final cell in decoded.cast<List>())
          if (cell.length >= 3)
            (
              r: _channelToByte(cell[0] as num),
              g: _channelToByte(cell[1] as num),
              b: _channelToByte(cell[2] as num),
            ),
      ];
    } catch (e) {
      debugPrint('Unparseable appearance grid: $e');
      return const [];
    }
  }

  /// Moves the Rust engine's structured log into the studio log.
  ///
  /// The engine records failures that used to vanish: an `eprintln!` on a
  /// terminal the player does not have, or a swallowed exception. Draining on
  /// the existing 5 Hz status pull means this costs no extra round trip in the
  /// frame loop, and the events land in the one log surface a player can open.
  ///
  /// Errors bypass [log]'s `lastAction` mirror. That field drives the status
  /// bar, and an engine failure should not overwrite "unit selected" as if the
  /// player had done it.
  void drainEngineDiagnostics() {
    // The bridge call itself is guarded too. A diagnostics path that can throw
    // is worse than no diagnostics: it would stall the status pull, and with it
    // the whole frame loop, which is exactly the failure this work exists to
    // surface.
    final String raw;
    try {
      raw = engine.drainDiagnostics();
    } catch (e) {
      debugPrint('Diagnostics drain failed: $e');
      return;
    }
    if (raw.isEmpty || raw == '[]') return;

    final List<dynamic> events;
    try {
      events = jsonDecode(raw) as List<dynamic>;
    } on FormatException {
      // A malformed batch is itself worth reporting, but it must not throw
      // out of the status pull and stall the whole loop.
      debugPrint('Unparseable diagnostics batch: $raw');
      return;
    }

    for (final event in events) {
      if (event is! Map) continue;
      final kind = event['kind'] ?? 'engine';
      final severity = event['severity'] ?? 'info';
      final frame = event['frame'];
      final message = event['message'] ?? '';
      final line = '[$severity] $kind (frame $frame): $message';
      if (severity == 'error') {
        debugPrint(line);
      }
      logs.insert(0, '[${_clock()}] $line');
    }
    while (logs.length > 50) {
      logs.removeLast();
    }
  }

  Timer? _pausedReadback;
  final webFrameBudget = WebFrameBudget();
  bool _webFramePending = false;
  bool _webFrameRequested = false;

  // WebGPU readback can outlast several simulation steps. Keep one request
  // in flight and coalesce changes, including the last edit before pausing.
  Future<void> _refreshPixelImage() async {
    if (!isWeb) {
      _pausedReadback?.cancel();
      await _readPixels();
      // The native pool delivers the previous submission. Once editing
      // stops, collect the last change too, especially after a resize
      // discarded the old pool and the first read returned no pixels.
      if (!_disposed && !isPlaying) {
        _pausedReadback = Timer(const Duration(milliseconds: 32), _finishPausedFrame);
      }
      return;
    }
    if (_webFramePending) {
      _webFrameRequested = true;
      return;
    }
    _webFramePending = true;
    unawaited(_presentWebFrame());
  }

  Future<void> _finishPausedFrame() async {
    if (_disposed || isPlaying || _sceneDirty || !engine.rendererReady) return;
    try {
      await _readPixels();
      if (!_disposed) frame.pulse();
    } catch (error) {
      if (!_disposed) log('Paused frame error: $error');
    }
  }

  Future<void> _presentWebFrame() async {
    try {
      await _readPixels();
      if (!_disposed) frame.pulse();
    } catch (error, stack) {
      final now = DateTime.now();
      if (!_disposed && now.difference(_lastErrorAt) > const Duration(seconds: 1)) {
        _lastErrorAt = now;
        log('Browser frame error: $error');
        debugPrintStack(stackTrace: stack);
      }
    } finally {
      _webFramePending = false;
      final requested = _webFrameRequested;
      _webFrameRequested = false;
      // The simulation has already advanced while waiting for the GPU. Submit
      // that state now instead of waiting another full timer interval.
      if (requested && !_disposed && engine.rendererReady) {
        await _refreshPixelImage();
      }
    }
  }

  /// Pulls a frame out of the renderer. See [PixelSurface] for why the image
  /// lifecycle is not a one-liner.
  Future<void> _readPixels() async {
    final w = engine.viewportWidth;
    final h = engine.viewportHeight;
    final timer = isWeb && isPlaying ? (Stopwatch()..start()) : null;
    final submittedCamera = isWeb
        ? CameraMirror(camX, camY, camZoom, camHalfExtent)
        : null;
    final phase =
        _tickCredit +
        _simulationClock.elapsedMicroseconds *
            60 *
            (isGameMode ? gameSpeed : 1) /
            1000000;
    final margin = frameMargin;
    final data = isWeb && (isPlaying || margin > 0)
        ? await engine.renderAtPhase(
            isPlaying ? phase.clamp(0.0, 1.0) : 1,
            margin: margin,
          )
        : await engine.renderFrameToBytes();
    if (data.isEmpty || _disposed) return;
    // Skip any stale-dimension buffer still draining from before a resize.
    if (w != engine.viewportWidth ||
        h != engine.viewportHeight ||
        data.length != w * h * 4) {
      return;
    }
    await surface.update(data, w, h);
    presentedMargin = margin;
    presentedCamera = submittedCamera;
    if (timer != null && isPlaying && !_disposed) {
      webFrameBudget.record(timer.elapsed, width: w - 2 * margin, height: h - 2 * margin);
    }
  }

  /// Resizes the GPU render target to match the live workspace pane.
  void resizeViewport(int width, int height) {
    if (_disposed) return;
    if (engine.resizeRenderer(width, height)) {
      unawaited(syncCamera(notify: false));
      _sceneDirty = true;
    }
  }

  void _syncInspectorFromSelection() {
    final selected = selectedUnits;
    if (selected.isEmpty) return;
    final first = selected.first;
    inspectorSpeed = first.speed;
    inspectorR = first.colorR;
    inspectorG = first.colorG;
    inspectorB = first.colorB;
  }

  /// Marks the scene as needing a repaint. Called by every action that changes
  /// something visible while paused.
  /// Marks the scene as needing a repaint. Called by every command that changes
  /// something visible while paused.
  void invalidateScene({bool map = false}) {
    _sceneDirty = true;
    _statusStale = true;
    if (map) _mapDirty = true;
  }

  Future<void> _drainAudioEvents() async {
    try {
      final raw = await engine.drainAudioEventsJson();
      final cues = AudioCue.parseBatch(raw);
      sound.playCues(cues);
      for (final cue in cues) {
        if (cue.kind == 'engaged') {
          _announceContact(cue.unit);
        } else if (cue.unit.isNotEmpty) {
          showBark(cue.kind, cue.unit);
        }
      }
    } catch (_) {
      // Never let audio draining disrupt the frame loop or fake-engine tests.
    }
  }

  Future<void> _pollLastAlert() async {
    try {
      final raw = await engine.lastAlertJson();
      if (raw.isEmpty) {
        lastAlert = null;
        return;
      }
      final m = jsonDecode(raw);
      if (m is Map && m['x'] is num && m['y'] is num) {
        lastAlert = (x: (m['x'] as num).toDouble(), y: (m['y'] as num).toDouble());
      }
    } catch (_) {}
  }

  @override
  void dispose() {
    if (_disposed) return;
    _running = false;
    _disposed = true;
    _pausedReadback?.cancel();
    missionVoice.stop();
    sound.dispose();
    surface.dispose();
    project.dispose();
    frame.dispose();
    super.dispose();
  }
}

/// Transient confirmation marker for an accepted order.
class OrderPing {
  const OrderPing(this.x, this.y, this.bornAt);

  final double x;
  final double y;
  final DateTime bornAt;

  /// Markers live for just over a second: long enough to be seen across the
  /// battlefield, short enough not to clutter it.
  static const Duration lifetime = Duration(milliseconds: 1200);

  /// 1.0 at birth, fading to 0.
  double opacityAt(DateTime now) {
    final elapsed = now.difference(bornAt);
    if (elapsed >= lifetime) return 0;
    return 1.0 - (elapsed.inMilliseconds / lifetime.inMilliseconds);
  }

  bool isExpired(DateTime now) => now.difference(bornAt) >= lifetime;
}

/// Two-dimensional point, kept local so the controller has no Flutter geometry
/// dependency.
class Offset2D {
  const Offset2D(this.dx, this.dy);
  final double dx;
  final double dy;
}

/// Minimal clock helper so the log timestamp does not pull in `package:flutter`.
class TimeOfDayNow {
  TimeOfDayNow() : _d = DateTime.now();
  final DateTime _d;
  int get hour => _d.hour;
  int get minute => _d.minute;
  int get second => _d.second;
}
