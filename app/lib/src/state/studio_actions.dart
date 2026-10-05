part of 'studio_controller.dart';

/// Commands the UI invokes.
///
/// Kept in a part file so this file stays readable while remaining a single
/// library, so private frame-loop state stays private.
extension StudioCommands on StudioController {
  void setTool(EditorTool tool) {
    if (activeTool == tool) return;
    activeTool = tool;
    notifyStateChanged();
  }

  void togglePlay() {
    isPlaying = !isPlaying;
    if (isPlaying) {
      _sceneDirty = true;
      _statusStale = true;
    }
    log(isPlaying ? 'Started playtest.' : 'Paused playtest.');
  }

  void setBrushRadius(double value) {
    brushRadius = value;
    notifyStateChanged();
  }

  void setBrushStrength(double value) {
    brushStrength = value;
    notifyStateChanged();
  }

  void setLeftPanelTab(int index) {
    leftPanelTabIndex = index;
    notifyStateChanged();
  }

  void moveCamera(double dx, double dy) {
    camX += dx;
    camY += dy;
    unawaited(engine.handleInput('camera_move', dx, dy));
    log('Camera at (${camX.toStringAsFixed(2)}, ${camY.toStringAsFixed(2)})');
  }

  void enterGameMode() {
    isGameMode = true;
    isPlaying = true;
    invalidateScene();
    log('Switched to standalone campaign mode.');
  }

  void exitGameMode() {
    isGameMode = false;
    isPlaying = false;
    invalidateScene();
    log('Returned to the Studio editor.');
  }

  Future<bool> loadScenario(String scenario) async {
    if (!await engine.loadScenario(scenario)) {
      log("Unknown scenario '$scenario'; state left unchanged.");
      return false;
    }
    selectedScenario = scenario;
    gameStatus = 'PLAYING';
    invalidateScene(map: true);
    // Loading a scenario rewrites the camera in the engine, so the mirror has to
    // come back with the rest of the state.
    await syncCamera(notify: false);
    await _refreshNow();
    log('Loaded scenario: $scenario.');
    notifyStateChanged();
    return true;
  }

  /// Pulls engine state immediately, used after a discrete action rather than
  /// waiting for the next frame.
  Future<void> _refreshNow() async {
    units = await engine.unitList();
    mapGrid = await engine.mapGrid();
    mapElevation = await engine.mapElevation();
    playerGold = await engine.playerGold();
    playerAether = await engine.playerAether();
    gameStatus = engine.gameStatus();
    simulationChecksum = await engine.simulationChecksum();
    _sceneDirty = false;
    _mapDirty = false;
    _syncInspectorFromSelection();
    if (engine.rendererReady) await _refreshPixelImage();
    frame.pulse();
  }

  Future<void> clearUnits() async {
    await engine.clearUnits();
    invalidateScene();
    await _refreshNow();
    log('Despawned all units.');
  }

  Future<void> despawnSelected() async {
    await engine.despawnSelected();
    invalidateScene();
    await _refreshNow();
    log('Despawned selected units.');
  }

  Future<void> selectAt(double x, double y) async {
    await engine.handleInput('select', x, y);
    invalidateScene();
    await _refreshNow();
    log('Selected at (${x.toStringAsFixed(2)}, ${y.toStringAsFixed(2)})');
  }

  Future<void> selectArea(Offset2D a, Offset2D b) async {
    await engine.selectArea(a.dx, a.dy, b.dx, b.dy);
    invalidateScene();
    await _refreshNow();
    log('Box selected ${selectedUnits.length} unit(s).');
  }

  Future<void> moveSelected(double x, double y) async {
    await engine.handleInput('move', x, y);
    orderPing = OrderPing(x, y, DateTime.now());
    invalidateScene();
    await _refreshNow();
    log('Issued move order to (${x.toStringAsFixed(2)}, ${y.toStringAsFixed(2)})');
  }

  Future<void> spawnUnit(double x, double y, int alliance) async {
    await engine.spawnUnit(x, y, alliance);
    invalidateScene();
    await _refreshNow();
    log('Spawned unit at (${x.toStringAsFixed(2)}, ${y.toStringAsFixed(2)})');
  }

  Future<void> paintObstacle(double x, double y, bool isObstacle) async {
    await engine.paintObstacle(x, y, isObstacle);
    _mapDirty = true;
    invalidateScene();
  }

  /// Paints (or clears) surface water under the brush.
  ///
  /// The engine has had `paint_water` since the renderer work began and
  /// `RTSMAP2` can now store the result; this is the piece that makes it
  /// authorable rather than only visible.
  Future<void> paintWater(double x, double y, double radius, bool isWater) async {
    await engine.paintWater(x, y, radius, isWater);
    _mapDirty = true;
    invalidateScene();
  }

  Future<void> paintElevation(double x, double y, double amount) async {
    await engine.paintElevation(x, y, brushRadius, amount);
    _mapDirty = true;
    invalidateScene();
  }

  Future<void> applyInspectorProperties() async {
    final targets = selectedUnits;
    if (targets.isEmpty) return;
    for (final u in targets) {
      await engine.setUnitProperties(
        u.id,
        inspectorSpeed,
        inspectorR,
        inspectorG,
        inspectorB,
      );
    }
    invalidateScene();
    await _refreshNow();
    log('Applied properties to ${targets.length} unit(s).');
  }

  void setInspectorSpeed(double value) {
    inspectorSpeed = value;
    notifyStateChanged();
  }

  void setInspectorColor({double? r, double? g, double? b}) {
    if (r != null) inspectorR = r;
    if (g != null) inspectorG = g;
    if (b != null) inspectorB = b;
    notifyStateChanged();
  }

  // ---------------------------------------------------------------------------
  // Slice 4 — economy commands.
  // ---------------------------------------------------------------------------

  /// Enter placement mode for a structure.
  ///
  /// Only one structure can be pending at a time; picking another swaps it. The
  /// preview is validated against the engine rather than guessed at in Dart, so
  /// the ghost and the actual placement can never disagree.
  void beginPlacingStructure(ProductionOption option) {
    pendingStructure = option;
    focusedBuilding = null;
    placementAllowed = false;
    placementReason = '';
    log('Placing ${option.name} — click open ground, or press Escape.');
    notifyStateChanged();
  }

  void cancelPlacingStructure() {
    if (pendingStructure == null) return;
    pendingStructure = null;
    placementAllowed = false;
    placementReason = '';
    log('Cancelled placement.');
    notifyStateChanged();
  }

  /// Move the placement ghost and re-check it. Called as the pointer moves.
  Future<void> updatePlacementPreview(double x, double y) async {
    final structure = pendingStructure;
    if (structure == null) return;
    final result = await engine.checkPlacement(structure.defId, x, y);
    if (pendingStructure == null) return; // cancelled while awaiting
    placementAllowed = result.allowed;
    placementReason = result.reason;
    notifyStateChanged();
  }

  /// Commit the pending structure.
  Future<bool> commitPlacement(double x, double y) async {
    final structure = pendingStructure;
    if (structure == null) return false;

    final refusal = await engine.placeStructure(structure.defId, x, y);
    if (refusal.isNotEmpty) {
      placementReason = refusal;
      log('Cannot build ${structure.name}: $refusal.');
      notifyStateChanged();
      return false;
    }

    final paid = '${structure.costGold}g';
    pendingStructure = null;
    placementAllowed = false;
    placementReason = '';
    log('Built ${structure.name} for $paid.');
    _statusStale = true;
    _sceneDirty = true;
    notifyStateChanged();
    return true;
  }

  /// Open a building's production panel.
  void focusBuilding(BuildingState building) {
    focusedBuilding = building.entityBits;
    notifyStateChanged();
  }

  void clearBuildingFocus() {
    focusedBuilding = null;
    notifyStateChanged();
  }

  /// Queue a unit.
  ///
  /// The engine returns a refusal reason rather than a boolean so the player is
  /// told *why* the button did nothing; swallowing that is how a dead economy
  /// hides for months.
  Future<void> queueUnit(BuildingState building, ProductionOption unit) async {
    final refusal = await engine.queueProduction(building.entityBits, unit.defId);
    if (refusal.isNotEmpty) {
      log('Cannot train ${unit.name}: $refusal.');
    } else {
      log('Queued ${unit.name} at ${building.name}.');
    }
    _statusStale = true;
    _sceneDirty = true;
    notifyStateChanged();
  }

  Future<void> cancelQueuedUnit(BuildingState building) async {
    final cancelled = await engine.cancelProduction(building.entityBits);
    if (cancelled) log('Cancelled production at ${building.name}.');
    _statusStale = true;
    _sceneDirty = true;
    notifyStateChanged();
  }

  /// Send finished units to a point.
  Future<void> setRally(BuildingState building, double x, double y) async {
    await engine.setRallyPoint(building.entityBits, x, y);
    log('Rally point set for ${building.name}.');
    _statusStale = true;
    notifyStateChanged();
  }

  Future<void> demolish(BuildingState building) async {
    final removed = await engine.demolishBuilding(building.entityBits);
    log(
      removed ? 'Demolished ${building.name}.' : 'Could not demolish ${building.name}.',
    );
    if (focusedBuilding == building.entityBits) focusedBuilding = null;
    _statusStale = true;
    _sceneDirty = true;
    notifyStateChanged();
  }

  /// Order a worker onto a specific mine or rift.
  Future<void> assignWorker(BigInt worker, BigInt node, String nodeName) async {
    final ok = await engine.assignWorkerToNode(worker, node);
    log(ok ? 'Worker ordered to $nodeName.' : 'Could not assign that worker.');
    _sceneDirty = true;
    notifyStateChanged();
  }

  /// Switch the right panel between the properties inspector and the economy.
  void setRightPanelTab(int index) {
    if (rightPanelTabIndex == index) return;
    rightPanelTabIndex = index;
    notifyStateChanged();
  }

  /// Abandon placement mode, for the Escape key.
  void cancelPlacementIfActive() => cancelPlacingStructure();

  // --- camera ------------------------------------------------------------

  /// Adopt the engine's camera. Every camera path funnels through here, so the
  /// mirror can never hold a value the simulation rejected.
  void _adoptCamera(CameraMirror m, {bool notify = true}) {
    // A camera that moved is a scene that changed.
    //
    // Without this, the frame loop's idle branch (`if (!_sceneDirty) return`) meant
    // a camera change updated the mirrored values and then nothing was drawn: the
    // minimap, which reads those values, tracked the zoom perfectly while the
    // battlefield stayed frozen on the old frame. The loop only marks itself dirty
    // from `engine.tick()`, which runs while playing -- so on a paused view, which
    // is exactly where a player zooms in to inspect something, zoom did nothing.
    final moved = camX != m.x ||
        camY != m.y ||
        camZoom != m.zoom ||
        camHalfExtent != m.halfExtent;
    camX = m.x;
    camY = m.y;
    camZoom = m.zoom;
    camHalfExtent = m.halfExtent;
    // Only when it actually moved: `syncCamera` runs on the status tick, and
    // marking the scene dirty on an unchanged camera would spend a render on
    // every tick of an idle view for no change.
    if (moved) _sceneDirty = true;
    if (notify) notifyStateChanged();
  }

  /// Pull the authoritative camera.
  ///
  /// Called at startup, after a scene load, and on every status tick. The
  /// notify is suppressed on the tick because the caller is already inside a
  /// `notifyListeners`; firing again would double the rebuilds at 5 Hz for no
  /// change.
  Future<void> syncCamera({bool notify = true}) async {
    _adoptCamera(await engine.camera(), notify: notify);
  }

  /// World units per second for keyboard panning. Scaled with zoom so panning
  /// feels the same at every magnification.
  double get _panSpeed => 0.9 * camHalfExtent;

  void holdCameraKey(int keyCode) {
    if (StudioController.panKeys.containsKey(keyCode)) {
      _heldCameraKeys.add(keyCode);
    }
  }

  void releaseCameraKey(int keyCode) => _heldCameraKeys.remove(keyCode);

  void releaseAllCameraKeys() => _heldCameraKeys.clear();

  /// Applies held pan keys for one frame.
  Future<void> applyHeldCameraPan() async {
    if (_heldCameraKeys.isEmpty) return;
    var dx = 0.0;
    var dy = 0.0;
    for (final code in _heldCameraKeys) {
      final dir = StudioController.panKeys[code];
      if (dir == null) continue;
      dx += dir.dx;
      dy += dir.dy;
    }
    if (dx == 0 && dy == 0) return;
    final length = dx.abs() + dy.abs();
    if (length > 1) {
      dx /= length;
      dy /= length;
    }
    await panCamera(dx * _panSpeed / 60.0, dy * _panSpeed / 60.0);
  }

  /// Pan by a world-space delta. Used by keyboard, middle-drag and edge scroll.
  Future<void> panCamera(double dx, double dy) async {
    if (dx == 0 && dy == 0) return;
    _adoptCamera(await engine.panCamera(dx, dy));
  }

  /// Zoom toward a world point, so the position under the cursor stays put.
  Future<void> zoomCamera(double factor, double focusX, double focusY) async {
    _adoptCamera(await engine.zoomCamera(factor, focusX, focusY));
  }

  /// Centre the view on a world point. Minimap clicks and "jump to base".
  Future<void> focusCamera(double x, double y, {double? zoom}) async {
    _adoptCamera(await engine.focusCamera(x, y, zoom ?? camZoom));
  }

  /// Snap between whole-map and a working zoom level.
  Future<void> toggleMaxZoom() async {
    if (camZoom > 1.05) {
      await focusCamera(0, 0, zoom: 1.0);
    } else {
      await focusCamera(camX, camY, zoom: 4.0);
    }
    log(camZoom <= 1.05 ? 'Whole map.' : 'Working zoom.');
  }

  // --- orders ------------------------------------------------------------

  /// How many units an order reached, so a no-op is reported rather than
  /// silently swallowed.
  Future<void> commandStop() async {
    final n = await engine.orderStop();
    log(n == 0 ? 'Stop: nothing selected.' : 'Stop: $n unit(s).');
    _sceneDirty = true;
    notifyStateChanged();
  }

  Future<void> commandHold() async {
    final n = await engine.orderHold();
    log(n == 0 ? 'Hold: nothing selected.' : 'Hold: $n unit(s).');
    _sceneDirty = true;
    notifyStateChanged();
  }

  Future<void> commandAttackMove(double x, double y) async {
    final n = await engine.orderAttackMove(x, y);
    log(n == 0 ? 'Attack-move: nothing selected.' : 'Attack-move: $n unit(s).');
    _sceneDirty = true;
    notifyStateChanged();
  }

  // --- selection modifiers ----------------------------------------------

  Future<void> selectAddAt(double x, double y) async {
    await engine.selectAddAt(x, y);
    _sceneDirty = true;
    notifyStateChanged();
  }

  Future<void> selectRemoveAt(double x, double y) async {
    await engine.selectRemoveAt(x, y);
    _sceneDirty = true;
    notifyStateChanged();
  }

  Future<void> selectAddArea(double x1, double y1, double x2, double y2) async {
    await engine.selectAddArea(x1, y1, x2, y2);
    _sceneDirty = true;
    notifyStateChanged();
  }

  Future<void> selectSameTypeAt(double x, double y) async {
    await engine.selectSameTypeAt(x, y);
    _sceneDirty = true;
    notifyStateChanged();
  }

  /// Arm attack-move: the next canvas click issues it at that point.
  ///
  /// Split into arm-then-click because the destination is wherever the player
  /// clicks, and a command card button has no idea where that will be.
  void armAttackMove() {
    armedAttackMove = true;
    log('Attack-move armed — click a destination.');
    notifyStateChanged();
  }

  void disarmAttackMove() {
    if (!armedAttackMove) return;
    armedAttackMove = false;
    notifyStateChanged();
  }

  // --- missions ----------------------------------------------------------

  void showBriefing(bool visible) {
    briefingVisible = visible;
    if (visible) {
      isPlaying = false;
      objectives = const [];
      missionMessage = null;
    }
    notifyStateChanged();
  }

  /// Load a mission and start playing it.
  /// Centre of the player's starting force, or the map centre if it cannot be
  /// read. A mission that hands the player nothing to look at is a broken
  /// mission, not a camera problem, so this falls back rather than throwing.
  Future<(double, double)> _homeBase() async {
    try {
      final units = await engine.unitList();
      final mine = units.where((u) => u.alliance == 0 && u.hp > 0).toList();
      if (mine.isEmpty) return (0.0, 0.0);
      final sx = mine.fold<double>(0, (a, u) => a + u.x);
      final sy = mine.fold<double>(0, (a, u) => a + u.y);
      return (sx / mine.length, sy / mine.length);
    } catch (_) {
      return (0.0, 0.0);
    }
  }

  Future<void> startMission(int index) async {
    // Read the catalogue first so the HUD can be titled from the document
    // rather than from whatever the editor dropdown happened to hold.
    final List<MissionBrief> missions;
    try {
      missions = await engine.missionList();
      if (index < 0 || index >= missions.length) {
        throw StateError('no mission at index $index');
      }
      await engine.loadMission(index);
    } catch (e) {
      log('Mission ${index + 1} failed to load: $e');
      notifyStateChanged();
      return;
    }
    missionTitle = missions[index].name;
    missionId = missions[index].id;
    objectives = await engine.objectives();
    missionMessage = null;
    briefingVisible = false;
    isGameMode = true;
    isPlaying = true;

    // Open on the player's own force, not on the middle of the map.
    //
    // The camera defaulted to (0,0) at whole-map zoom, so a mission opened on
    // empty terrain with the player's army off in a corner and the enemy visible.
    // That is the worst possible first frame: it teaches a new player that the
    // game is about someone else's army. Framed on the force the mission actually
    // hands you, at a zoom where a unit is big enough to read.
    final home = await _homeBase();
    // 2.5 rather than 1.0: at whole-map zoom on a 64x64 grid a unit is a handful
    // of pixels, which is why the battlefield read as terrain with no units on it.
    await focusCamera(home.$1, home.$2, zoom: 2.5);

    invalidateScene(map: true);
    _sceneDirty = true;
    _statusStale = true;
    log('Mission ${index + 1} started.');
    notifyStateChanged();
  }

  /// Leave the mission and go back to the studio editor.
  void exitMission() {
    isPlaying = false;
    isGameMode = false;
    objectives = const [];
    missionMessage = null;
    missionId = '';
    missionTitle = '';
    briefingVisible = true;
    invalidateScene(map: true);
    notifyStateChanged();
  }

  // --- campaign progression ---------------------------------------------

  /// Is this mission available given what has been completed?
  ///
  /// Decided by the mission's declared requirements rather than its position,
  /// so inserting a mission does not silently rewrite the progression rules.
  bool isUnlocked(MissionBrief mission) {
    if (mission.requires.isEmpty) return true;
    final done = project.campaignCompleted;
    return mission.requires.every(done.contains);
  }

  Future<void> refreshCampaign() async {
    _missionCache = await engine.missionList();
  }

  /// Record a victory: mark the mission done and put the summary up.
  void onMissionVictory() {
    if (missionId.isNotEmpty && !project.campaignCompleted.contains(missionId)) {
      project.campaignCompleted = [...project.campaignCompleted, missionId];
      project.persistCampaign();
    }
    missionComplete = true;
    isPlaying = false;
    log('Mission complete.');
    notifyStateChanged();
  }

  /// Dismiss the summary and open the next available mission, if any.
  Future<void> advanceCampaign() async {
    missionComplete = false;
    final next = _missionCache.where((m) {
      if (_missionCache.indexOf(m) <=
          _missionCache.indexWhere((x) => x.id == missionId)) {
        return false;
      }
      return isUnlocked(m);
    });
    if (next.isEmpty) {
      showBriefing(true);
      return;
    }
    await startMission(_missionCache.indexOf(next.first));
  }

  void dismissCompletion() {
    missionComplete = false;
    showBriefing(true);
  }
}
