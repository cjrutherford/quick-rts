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
    if (isGameMode && (briefingVisible || gameStatus != 'PLAYING')) return;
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
    updateFogOfWar(true);
    invalidateScene();
    log('Switched to standalone campaign mode.');
  }

  void exitGameMode() {
    missionVoice.stop();
    isGameMode = false;
    isPlaying = false;
    missionComplete = false;
    updateFogOfWar(false);
    engine.setSkirmishAi(false);
    controlGroups.clear();
    lastAlert = null;
    if (isPlaytestingCustomMission && _prePlaytestSceneSnapshot != null) {
      final snap = _prePlaytestSceneSnapshot!;
      _prePlaytestSceneSnapshot = null;
      _playtestDocument = null;
      gameStatus = _lastAudioGameStatus = 'PLAYING';
      isPlaytestingCustomMission = false;
      objectives = const [];
      radio.clear();
      if (engine.loadScene(snap)) fieldScale = engine.loadedSceneScale;
      invalidateScene(map: true);
      log('Returned to Studio editor (restored pre-playtest battlefield).');
      notifyStateChanged();
      return;
    }
    isPlaytestingCustomMission = false;
    invalidateScene(map: true);
    log('Returned to the Studio editor.');
  }

  /// Zoom a loaded map opens on.
  ///
  /// Calibrated for a large-scale RTS battlefield: at the default zoom roughly a
  /// quarter of the map's width (~6% of its total area) fills the viewport so
  /// bases have spacious courtyards and players naturally scroll across valleys,
  /// lakes, and forests to scout expansions and enemy strongholds.
  double get missionFramingZoom => 3.15 * (1 + fieldScale) / 2;

  /// Point the camera at the player's own force at a zoom where it reads.
  ///
  /// One rule for every path that puts a loaded map on screen. `loadScenario`
  /// and `startMission` are separate entry points into the same state -- the
  /// fresh-load path, the mission picker and the restart button all go through
  /// different ones -- and when only one of them framed the camera, the others
  /// left the view at whatever the engine happened to default to. Which one you
  /// clicked decided whether you could see your army.
  Future<void> _frameLoadedBattlefield() async {
    if (ironPassPilot) {
      // Keep the five parked trucks, the empty gate and the gold mine in the
      // opening shot, clear of the orders card on the left.
      await focusCamera(-.665, -.465, zoom: 4.15);
      return;
    }
    final home = await _homeBase();
    await focusCamera(home.$1, home.$2, zoom: missionFramingZoom);
  }

  Future<bool> loadScenario(String scenario) async {
    if (!await engine.loadScenario(scenario)) {
      log("Unknown scenario '$scenario'; state left unchanged.");
      return false;
    }
    missionVoice.stop();
    fieldScale = 1;
    selectedScenario = scenario;
    gameStatus = 'PLAYING';
    controlGroups.clear();
    lastAlert = null;
    engine.setSkirmishAi(scenario.toLowerCase() == 'skirmish');
    invalidateScene(map: true);
    // Loading a scenario rewrites the camera in the engine, so the mirror has to
    // come back with the rest of the state.
    await syncCamera(notify: false);
    await _frameLoadedBattlefield();
    await _refreshNow();
    log('Loaded scenario: $scenario.');
    notifyStateChanged();
    return true;
  }

  /// Pulls engine state immediately, used after a discrete action rather than
  /// waiting for the next frame.
  Future<void> _refreshNow() async {
    final direct = hasGameSurface && engine.rendererReady;
    units = direct
        ? presentGameFrame(isPlaying ? _tickCredit.clamp(0.0, 1.0) : 1)
        : await engine.unitList();
    mapGrid = await engine.mapGrid();
    if (mapGrid.isNotEmpty) MapGrid.size = math.sqrt(mapGrid.length).round();
    mapElevation = await engine.mapElevation();
    playerGold = await engine.playerGold();
    playerAether = await engine.playerAether();
    gameStatus = engine.gameStatus();
    simulationChecksum = await engine.simulationChecksum();
    _sceneDirty = false;
    _mapDirty = false;
    _syncInspectorFromSelection();
    if (engine.rendererReady && !direct) await _refreshPixelImage();
    frame.pulse();
  }

  Future<void> clearUnits() async {
    pushUndoSnapshot();
    await engine.clearUnits();
    invalidateScene();
    await _refreshNow();
    log('Despawned all units.');
  }

  Future<void> despawnSelected() async {
    pushUndoSnapshot();
    await engine.despawnSelected();
    invalidateScene();
    await _refreshNow();
    log('Despawned selected units.');
  }

  // Keep selection feedback synchronous with input. The next display
  // callback presents the scene and overlay together, without another map
  // transfer, checksum or full render inside the pointer handler.
  Future<void> _refreshSelection() async {
    if (!hasGameSurface || !isPlaying) {
      await _refreshNow();
      return;
    }
    units = await engine.unitList();
    _syncInspectorFromSelection();
  }

  Future<void> selectAt(double x, double y) async {
    if (!isGameMode && !isPlaying) {
      await engine.selectAnyAt(x, y);
    } else {
      await engine.handleInput('select', x, y);
    }
    invalidateScene();
    await _refreshSelection();
    if (selectedUnits.any((u) => u.alliance == 0)) {
      tutorial.observe(TutorialEvent.select);
    }
    if (isPlaying &&
        !isGameMode &&
        buildings.any(
          (b) =>
              selectedUnits.any((u) => u.id == b.entityBits) &&
              productionOptionsForDef(b.defId).isNotEmpty,
        )) {
      setRightPanelTab(1);
    }
    playSelectionFeedback();
    log('Selected at (${x.toStringAsFixed(2)}, ${y.toStringAsFixed(2)})');
  }

  Future<void> selectArea(Offset2D a, Offset2D b) async {
    if (!isGameMode && !isPlaying) {
      await engine.selectAnyArea(a.dx, a.dy, b.dx, b.dy);
    } else {
      await engine.selectArea(a.dx, a.dy, b.dx, b.dy);
    }
    invalidateScene();
    await _refreshSelection();
    if (selectedUnits.any((u) => u.alliance == 0)) {
      tutorial.observe(TutorialEvent.boxSelect);
    }
    playSelectionFeedback();
    log('Box selected ${selectedUnits.length} unit(s).');
  }

  // A box selection containing soldiers always orders the mobile units.
  List<BuildingState> get selectedProducers {
    final selection = selectedUnits;
    if (selection.isEmpty || selection.any((u) => u.speed > 0)) return const [];
    final ids = selection.map((u) => u.id).toSet();
    return buildings
        .where(
          (b) =>
              ids.contains(b.entityBits) && productionOptionsForDef(b.defId).isNotEmpty,
        )
        .toList();
  }

  Future<void> moveSelected(double x, double y) async {
    final producers = selectedProducers;
    if (producers.isNotEmpty) {
      for (final building in producers) {
        await setRally(building, x, y);
      }
      return;
    }
    // Classify the click from state before the order, for the tutorial only.
    final tutorialEvent = tutorial.active ? _classifyRightClick(x, y) : null;
    if (!selectedUnits.any((u) => u.alliance == 0)) playErrorFeedback();
    await engine.handleInput('move', x, y);
    if (tutorialEvent != null) tutorial.observe(tutorialEvent);
    orderPing = OrderPing(x, y, DateTime.now());
    invalidateScene();
    if (!hasGameSurface || !isPlaying) await _refreshNow();
    log('Issued move order to (${x.toStringAsFixed(2)}, ${y.toStringAsFixed(2)})');
  }

  Future<void> spawnUnit(double x, double y, int alliance) async {
    pushUndoSnapshot();
    await engine.spawnUnit(x, y, alliance);
    invalidateScene();
    await _refreshNow();
    log('Spawned unit at (${x.toStringAsFixed(2)}, ${y.toStringAsFixed(2)})');
  }

  /// Selects a unit definition from the palette and arms the Place Unit tool.
  void selectUnitToPlace(String defId) {
    selectedPlaceDefId = defId;
    activeTool = EditorTool.placeUnit;
    notifyStateChanged();
  }

  /// Places the active palette unit/structure/resource on the battlefield.
  Future<void> placeSelectedUnitAt(double x, double y) async {
    pushUndoSnapshot();
    final err = await engine.spawnUnitByDefId(selectedPlaceDefId, x, y);
    if (err.isNotEmpty) {
      log('Could not place $selectedPlaceDefId: $err');
      return;
    }
    invalidateScene(map: true);
    await _refreshNow();
    final label = unitDefById(selectedPlaceDefId)?.name ?? selectedPlaceDefId;
    log('Placed $label at (${x.toStringAsFixed(2)}, ${y.toStringAsFixed(2)}).');
  }

  // --- undo / redo -------------------------------------------------------

  /// Captures a scene snapshot before a destructive or authoring edit.
  void pushUndoSnapshot() {
    if (isGameMode || isPlaying) return;
    try {
      final snap = engine.saveScene();
      if (snap.isEmpty) return;
      _undoStack.add(snap);
      if (_undoStack.length > StudioController._maxUndoEntries) {
        _undoStack.removeAt(0);
      }
      _redoStack.clear();
    } catch (_) {
      // Ignore in mocked tests where saveScene may not be needed.
    }
  }

  Future<bool> undo() async {
    if (_undoStack.isEmpty) return false;
    final current = engine.saveScene();
    final previous = _undoStack.removeLast();
    if (!engine.loadScene(previous)) return false;
    fieldScale = engine.loadedSceneScale;
    if (current.isNotEmpty) _redoStack.add(current);
    invalidateScene(map: true);
    await _refreshNow();
    log('Undo (${_undoStack.length} left).');
    notifyStateChanged();
    return true;
  }

  Future<bool> redo() async {
    if (_redoStack.isEmpty) return false;
    final current = engine.saveScene();
    final next = _redoStack.removeLast();
    if (!engine.loadScene(next)) return false;
    fieldScale = engine.loadedSceneScale;
    if (current.isNotEmpty) _undoStack.add(current);
    invalidateScene(map: true);
    await _refreshNow();
    log('Redo (${_redoStack.length} left).');
    notifyStateChanged();
    return true;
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
    if (pendingStructure != structure) {
      return; // cancelled or changed while awaiting
    }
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
      playErrorFeedback();
      log('Cannot build ${structure.name}: $refusal.');
      notifyStateChanged();
      return false;
    }

    final paid = '${structure.costGold}g';
    if (structure.defId != 'vanguard_wall' || playerGold < 2 * structure.costGold) {
      pendingStructure = null;
    }
    placementAllowed = false;
    placementReason = '';
    log('Placed ${structure.name} for $paid.');
    tutorial.observe(TutorialEvent.placeStructure);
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
      playErrorFeedback();
      log('Cannot train ${unit.name}: $refusal.');
    } else {
      log('Queued ${unit.name} at ${building.name}.');
      tutorial.observe(TutorialEvent.trainUnit);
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
    if (!await engine.setRallyPoint(building.entityBits, x, y)) {
      playErrorFeedback();
      log('Choose open ground for the rally point.');
      return;
    }
    buildings = await engine.buildings();
    orderPing = OrderPing(x, y, DateTime.now());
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
    if (!ok) playErrorFeedback();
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
    final moved =
        camX != m.x || camY != m.y || camZoom != m.zoom || camHalfExtent != m.halfExtent;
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

  /// World units per second for keyboard and screen-edge panning. Scaled with
  /// zoom so panning crosses the large battlefield at a brisk, natural RTS pace.
  double get _panSpeed => 1.45 * camHalfExtent;

  void holdCameraKey(int keyCode) {
    if (StudioController.panKeys.containsKey(keyCode)) {
      _heldCameraKeys.add(keyCode);
    }
  }

  void releaseCameraKey(int keyCode) => _heldCameraKeys.remove(keyCode);

  void releaseAllCameraKeys() {
    _heldCameraKeys.clear();
    alertJumpPending = false;
    edgePanDir = ui.Offset.zero;
    panningCamera = false;
  }

  /// Applies held pan keys and Game Mode screen-edge scrolling for one frame.
  Future<void> applyHeldCameraPan(double seconds) async {
    if (panningCamera || briefingVisible) return;
    var dx = 0.0;
    var dy = 0.0;
    for (final code in _heldCameraKeys) {
      final dir = StudioController.panKeys[code];
      if (dir == null) continue;
      dx += dir.dx;
      dy += dir.dy;
    }
    if (_heldCameraKeys.isEmpty && isGameMode && edgePanDir != ui.Offset.zero) {
      dx += edgePanDir.dx;
      dy += edgePanDir.dy;
    }
    if (dx == 0 && dy == 0) return;
    final length = ui.Offset(dx, dy).distance;
    if (length > 1) {
      dx /= length;
      dy /= length;
    }
    await panCamera(dx * _panSpeed * seconds, dy * _panSpeed * seconds);
  }

  /// Pan by a world-space delta. Used by keyboard, middle-drag and edge scroll.
  Future<void> panCamera(double dx, double dy) async {
    if (dx == 0 && dy == 0) return;
    final camera = await engine.panCamera(dx, dy);
    if (_disposed) return;
    final canvasOnly = isWeb && isPlaying;
    _adoptCamera(camera, notify: !canvasOnly);
    if (canvasOnly) frame.pulse();
    tutorial.observe(TutorialEvent.cameraPan);
  }

  /// Zoom toward a world point, so the position under the cursor stays put.
  Future<void> zoomCamera(double factor, double focusX, double focusY) async {
    final camera = await engine.zoomCamera(factor, focusX, focusY);
    if (_disposed) return;
    // During play the HUD already refreshes on its status timer. Only the
    // battlefield needs to rebuild at wheel speed.
    final canvasOnly = isWeb && isPlaying;
    _adoptCamera(camera, notify: !canvasOnly);
    if (canvasOnly) frame.pulse();
    tutorial.observe(TutorialEvent.cameraZoom);
  }

  /// Centre the view on a world point. Minimap clicks and "jump to base".
  Future<void> focusCamera(double x, double y, {double? zoom}) async {
    _adoptCamera(await engine.focusCamera(x, y, zoom ?? camZoom));
  }

  /// Snap between whole-map overview and default gameplay zoom.
  Future<void> toggleMaxZoom() async {
    if (camZoom > 1.05) {
      _adoptCamera(await engine.setCamera(0, 0, 1.0));
    } else {
      _adoptCamera(await engine.setCamera(camX, camY, missionFramingZoom));
    }
    log(camZoom <= 1.05 ? 'Whole map.' : 'Gameplay zoom.');
  }

  // --- orders ------------------------------------------------------------

  /// How many units an order reached, so a no-op is reported rather than
  /// silently swallowed.
  Future<void> commandStop() async {
    final n = await engine.orderStop();
    if (n > 0) tutorial.observe(TutorialEvent.stop);
    if (n == 0) playErrorFeedback();
    log(n == 0 ? 'Stop: nothing selected.' : 'Stop: $n unit(s).');
    _sceneDirty = true;
    notifyStateChanged();
  }

  Future<void> commandHold() async {
    final n = await engine.orderHold();
    if (n > 0) tutorial.observe(TutorialEvent.hold);
    if (n == 0) playErrorFeedback();
    log(n == 0 ? 'Hold: nothing selected.' : 'Hold: $n unit(s).');
    _sceneDirty = true;
    notifyStateChanged();
  }

  Future<void> commandAttackMove(double x, double y) async {
    final n = await engine.orderAttackMove(x, y);
    if (n > 0) tutorial.observe(TutorialEvent.attackMove);
    if (n == 0) playErrorFeedback();
    log(n == 0 ? 'Attack-move: nothing selected.' : 'Attack-move: $n unit(s).');
    _sceneDirty = true;
    notifyStateChanged();
  }

  // --- selection modifiers ----------------------------------------------

  Future<void> selectAddAt(double x, double y) async {
    await engine.selectAddAt(x, y);
    units = await engine.unitList();
    playSelectionFeedback();
    tutorial.observe(TutorialEvent.select);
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
    units = await engine.unitList();
    playSelectionFeedback();
    tutorial.observe(TutorialEvent.boxSelect);
    _sceneDirty = true;
    notifyStateChanged();
  }

  Future<void> selectSameTypeAt(double x, double y) async {
    await engine.selectSameTypeAt(x, y);
    units = await engine.unitList();
    playSelectionFeedback();
    tutorial.observe(TutorialEvent.select);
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
      missionVoice.stop();
      isPlaying = false;
      objectives = const [];
      radio.clear();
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

  /// Restart Basic Training from step one (controls reference / HUD button).
  /// Only meaningful while a mission is running.
  void replayTutorial() {
    if (!isGameMode) return;
    tutorial.restart();
  }

  /// Which right-click order the tutorial should credit, judged from the
  /// current selection and what is under the cursor. Approximate on purpose:
  /// it only drives the coach, never the order itself.
  TutorialEvent? _classifyRightClick(double x, double y) {
    final selected = selectedUnits.where((u) => u.alliance == 0).toList();
    if (selected.isEmpty) return null;
    const reach2 = 0.07 * 0.07;
    bool near(UnitBridge u) => (u.x - x) * (u.x - x) + (u.y - y) * (u.y - y) <= reach2;
    final hasWorker = selected.any((u) => u.defId.contains('worker'));
    final hasRefinery = selected.any((u) => u.defId == 'vanguard_refinery');
    if ((hasWorker && units.any((u) => u.alliance == 3 && near(u))) ||
        (hasRefinery && units.any((u) => u.alliance == 4 && near(u)))) {
      return TutorialEvent.gather;
    }
    if (units.any((u) => (u.alliance == 1 || u.alliance == 2) && near(u))) {
      return TutorialEvent.attackOrder;
    }
    return TutorialEvent.move;
  }

  Future<void> startMission(int index) async {
    sound.unlock();
    // Read the catalogue first so the HUD can be titled from the document
    // rather than from whatever the editor dropdown happened to hold.
    final List<MissionBrief> missions;
    try {
      missions = await engine.missionList();
      if (index < 0 || index >= missions.length) {
        throw StateError('no mission at index $index');
      }
      final flags = project.save.veteranFlags(project.activeCampaignId);
      if (veteranWaves || missions[index].hasReturningCrew(flags)) {
        final doc =
            jsonDecode(await engine.missionDocumentJson(index)) as Map<String, dynamic>;
        missions[index].applyVeterans(doc, flags);
        if (veteranWaves) doc['veteran_waves'] = true;
        final reply = jsonDecode(await engine.playtestMissionJson(jsonEncode(doc)));
        if (reply['ok'] != true) throw StateError(reply['error'].toString());
      } else {
        await engine.loadMission(index);
      }
    } catch (e) {
      log('Mission ${index + 1} failed to load: $e');
      notifyStateChanged();
      return;
    }
    _missionCache = missions;
    fieldScale = missions[index].fieldScale;
    missionTitle = missions[index].name;
    missionId = missions[index].id;
    objectives = await engine.objectives();
    missionComplete = false;
    gameStatus = _lastAudioGameStatus = 'PLAYING';
    _missionTicks = 0;
    sound.beginMission(missions[index].theme);
    missionVoice.start(objectives);
    _openMission();
    missionMarkers = await _fetchMissionMarkers();
    units = await engine.unitList();
    playerGold = await engine.playerGold();
    playerAether = await engine.playerAether();
    supply = await engine.supplyState();
    buildings = await engine.buildings();
    mapGrid = await engine.mapGrid();
    if (mapGrid.isNotEmpty) MapGrid.size = math.sqrt(mapGrid.length).round();
    mapElevation = await engine.mapElevation();
    mapAppearance = _fetchAppearance();
    await _refreshProductionOptions();
    orderPing = null;
    briefingVisible = false;
    isGameMode = true;
    isPlaying = true;
    controlGroups.clear();
    lastAlert = null;
    engine.setSkirmishAi(false);
    updateFogOfWar(true);

    // Open on the player's own force, not on the middle of the map.
    await _frameLoadedBattlefield();

    invalidateScene(map: true);
    _lastStatusAt = DateTime.fromMillisecondsSinceEpoch(0);
    _sceneDirty = true;
    _statusStale = true;
    log('Mission ${index + 1} started.');
    if (index == 0 && guidedTutorial) {
      tutorial.restart();
    } else {
      tutorial.deactivate();
    }
    notifyStateChanged();
  }

  /// Leave the mission and go back to the studio editor.
  void exitMission() {
    tutorial.deactivate();
    isPlaying = false;
    missionVoice.stop();
    isGameMode = false;
    updateFogOfWar(false);
    engine.setSkirmishAi(false);
    controlGroups.clear();
    lastAlert = null;
    objectives = const [];
    radio.clear();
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
    if (demoUnlockAll || mission.requires.isEmpty) return true;
    final done = project.campaignCompleted;
    return mission.requires.every(done.contains);
  }

  void toggleDemoUnlockAll() {
    demoUnlockAll = !demoUnlockAll;
    notifyStateChanged();
  }

  Future<void> refreshCampaign() async {
    _missionCache = await engine.missionList();
  }

  /// Record a victory: mark the mission done and put the summary up.
  void onMissionVictory() {
    if (!isPlaytestingCustomMission && missionId.isNotEmpty) {
      final mission = _missionCache.where((m) => m.id == missionId).firstOrNull;
      project.campaignCompleted = {...project.campaignCompleted, missionId}.toList();
      project.save.rememberCrews(project.activeCampaignId, [
        for (final o in objectives)
          if (o.complete) mission?.operations[o.label]?['award'] as String? ?? '',
      ]);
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
    nextBriefingId = next.first.id;
    showBriefing(true);
  }

  void dismissCompletion() {
    missionComplete = false;
    showBriefing(true);
  }

  /// Restart the currently active mission or scenario cleanly.
  Future<void> retryCurrentMission() async {
    missionComplete = false;
    if (isPlaytestingCustomMission) {
      final original = _playtestDocument;
      if (original != null) await _launchPlaytest(original);
      return;
    }
    final idx = _missionCache.indexWhere((m) => m.id == missionId);
    if (idx >= 0) {
      await startMission(idx);
      return;
    }
    isPlaying = true;
    await loadScenario(selectedScenario);
  }

  // --- Unit Forge & Content Authoring ------------------------------------

  Future<void> refreshContentCatalog({bool notify = true}) async {
    try {
      final raw = await engine.contentJson();
      if (raw.isEmpty) return;
      final decoded = jsonDecode(raw) as Map<String, dynamic>;
      unitDefinitions = (decoded['units'] as List<dynamic>? ?? const [])
          .map((e) => UnitDefModel.fromJson(Map<String, dynamic>.from(e as Map)))
          .toList(growable: false);
      productionRules = (decoded['production'] as List<dynamic>? ?? const [])
          .map((e) => ProductionRuleModel.fromJson(Map<String, dynamic>.from(e as Map)))
          .toList(growable: false);
      _productionOptions.clear();
      if (unitDefinitions.isNotEmpty &&
          !unitDefinitions.any((u) => u.id == selectedPlaceDefId)) {
        selectedPlaceDefId = unitDefinitions.first.id;
      }
      if (notify) notifyStateChanged();
    } catch (e) {
      debugPrint('Content catalog unavailable: $e');
    }
  }

  /// Creates or updates a unit definition in the live Rust engine.
  /// Returns null on success, or an error string.
  Future<String?> saveUnitDefinition(UnitDefModel def) async {
    final err = await engine.upsertUnitDefinitionJson(jsonEncode(def.toJson()));
    if (err.isNotEmpty) {
      log('Unit save rejected: $err');
      return err;
    }
    await refreshContentCatalog(notify: false);
    selectedPlaceDefId = def.id;
    invalidateScene();
    log('Saved unit definition "${def.name}" (${def.id}).');
    notifyStateChanged();
    return null;
  }

  Future<String?> deleteUnitDef(String defId) async {
    final err = await engine.deleteUnitDefinition(defId);
    if (err.isNotEmpty) {
      log('Delete unit refused: $err');
      return err;
    }
    await refreshContentCatalog(notify: false);
    invalidateScene();
    log('Deleted unit definition "$defId".');
    notifyStateChanged();
    return null;
  }

  Future<String?> saveProductionRules(List<ProductionRuleModel> rules) async {
    final err = await engine.setProductionRulesJson(
      jsonEncode(rules.map((r) => r.toJson()).toList()),
    );
    if (err.isNotEmpty) {
      log('Production rules rejected: $err');
      return err;
    }
    await refreshContentCatalog(notify: false);
    invalidateScene();
    log('Updated production rules (${rules.length} links).');
    notifyStateChanged();
    return null;
  }

  Future<void> resetContentToDefaults() async {
    await engine.resetContentDefaults();
    await refreshContentCatalog(notify: false);
    invalidateScene();
    log('Restored default unit & production definitions.');
    notifyStateChanged();
  }

  Future<void> setStartingResources({int? gold, int? aether}) async {
    if (gold != null) {
      await engine.setPlayerGold(gold.clamp(0, 999999));
      playerGold = gold.clamp(0, 999999);
    }
    if (aether != null) {
      await engine.setPlayerAether(aether.clamp(0, 999999));
      playerAether = aether.clamp(0, 999999);
    }
    _statusStale = true;
    notifyStateChanged();
  }

  // --- Story, Mission Designer & Campaign Publisher ----------------------

  void updateMissionDraft(VoidCallback mutate) {
    mutate();
    notifyStateChanged();
  }

  void updateCampaignDraft(VoidCallback mutate) {
    mutate();
    unawaited(project.saveCampaignDraft(campaignDraft));
    notifyStateChanged();
  }

  /// Exports the live battlefield + [missionDraft] as a validated `RTSMISSION1`
  /// map. Returns `(missionMap, null)` on success or `(null, error)` on failure.
  Future<(Map<String, dynamic>?, String?)> exportCurrentMission() async {
    for (final objective in missionDraft.objectives) {
      if (objective.labelError != null) return (null, objective.labelError);
    }
    final raw = await engine.exportCurrentMissionJson(missionDraft.toMetaJson());
    final reply = jsonDecode(raw) as Map<String, dynamic>;
    if (reply['ok'] != true) {
      final err = reply['error']?.toString() ?? 'Unknown mission export error';
      log('Mission validation failed: $err');
      return (null, err);
    }
    final doc = jsonDecode(reply['data'] as String) as Map<String, dynamic>;
    return (doc, null);
  }

  /// Instant 1-click playtest of the currently authored battlefield + story.
  Future<String?> playtestCurrentMission() async {
    final (doc, err) = await exportCurrentMission();
    if (err != null || doc == null) return err ?? 'Export failed';

    if (previewVeterans) {
      for (final objective in doc['objectives'] as List) {
        final op = objective['operation'];
        if (op is Map && (op['veteran'] as String? ?? '').isNotEmpty) {
          op['veteran_present'] = true;
        }
      }
    }
    final snapshot = engine.saveScene();
    final document = jsonEncode(doc);
    final error = await _launchPlaytest(document);
    if (error == null) {
      _prePlaytestSceneSnapshot = snapshot;
      _playtestDocument = document;
    }
    return error;
  }

  // Retrying must never export casualties and spent resources as starting state.
  Future<String?> _launchPlaytest(String document) async {
    final doc = jsonDecode(document) as Map<String, dynamic>;
    final raw = await engine.playtestMissionJson(document);
    final reply = jsonDecode(raw) as Map<String, dynamic>;
    if (reply['ok'] != true) {
      final playErr = reply['error']?.toString() ?? 'Could not start playtest';
      log('Playtest failed: $playErr');
      return playErr;
    }

    missionId = doc['id'] as String? ?? missionDraft.id;
    fieldScale = (doc['field_scale'] as num?)?.toDouble() ?? 1.0;
    missionTitle = doc['name'] as String? ?? missionDraft.name;
    objectives = await engine.objectives();
    missionComplete = false;
    gameStatus = _lastAudioGameStatus = 'PLAYING';
    _missionTicks = 0;
    sound.beginMission(doc['terrain']?['theme'] as String? ?? 'temperate');
    missionVoice.start(objectives);
    _openMission();
    missionMarkers = await _fetchMissionMarkers();
    briefingVisible = false;
    controlGroups.clear();
    lastAlert = null;
    orderPing = null;
    isPlaytestingCustomMission = true;
    isGameMode = true;
    isPlaying = true;
    engine.setSkirmishAi(false);
    updateFogOfWar(true);
    await _frameLoadedBattlefield();
    invalidateScene(map: true);
    await _refreshNow();
    log('Playtesting custom mission "$missionTitle".');
    notifyStateChanged();
    return null;
  }

  /// Loads any `RTSMISSION1` document into the Studio editor (paused) and fills
  /// [missionDraft] so the author can visually modify its map, units, and story.
  Future<String?> loadMissionIntoEditor(Map<String, dynamic> doc) async {
    // Terrain strokes and camp previews are editable overlays. Baking them into
    // the source scene here would duplicate them on the next playtest.
    final source = {
      ...doc,
      if (doc['world'] is Map) 'world': {'size': doc['world']['size'] ?? 96},
    };
    final raw = await engine.playtestMissionJson(jsonEncode(source));
    final reply = jsonDecode(raw) as Map<String, dynamic>;
    if (reply['ok'] != true) {
      final err = reply['error']?.toString() ?? 'Could not load mission';
      log('Load mission into editor failed: $err');
      return err;
    }
    missionDraft = MissionDraft.fromMissionDocument(doc);
    fieldScale = missionDraft.fieldScale;
    isPlaytestingCustomMission = false;
    missionVoice.stop();
    isGameMode = false;
    isPlaying = false;
    briefingVisible = false;
    missionComplete = false;
    await _frameLoadedBattlefield();
    invalidateScene(map: true);
    await _refreshNow();
    log('Loaded "${missionDraft.name}" into Mission Designer.');
    notifyStateChanged();
    return null;
  }

  /// Pulls a built-in or active-campaign mission into the editor for remixing.
  Future<String?> remixCatalogueMission(int index) async {
    final raw = await engine.missionDocumentJson(index);
    if (raw.isEmpty) return 'Mission not found.';
    final doc = jsonDecode(raw) as Map<String, dynamic>;
    return loadMissionIntoEditor(doc);
  }

  /// Copy the full catalogue before committing anything to the project.
  Future<String?> copyCampaignChapters() async {
    final draft = campaignDraft;
    final source = activeCampaignMeta;
    if (draft.missions.isNotEmpty) return 'The draft already has chapters.';
    final chapters = <Map<String, dynamic>>[];
    try {
      for (var i = 0; i < source.missionCount; i++) {
        final raw = await engine.missionDocumentJson(i);
        if (raw.isEmpty) return 'Chapter ${i + 1} is unavailable.';
        chapters.add(jsonDecode(raw) as Map<String, dynamic>);
      }
    } on FormatException {
      return 'Could not read chapter ${chapters.length + 1}.';
    }
    if (source != activeCampaignMeta ||
        draft != campaignDraft ||
        draft.missions.isNotEmpty) {
      return 'The campaign changed while copying. Try again.';
    }
    draft.missions.addAll(chapters);
    final saved = await project.saveCampaignDraft(draft);
    notifyStateChanged();
    return !saved && project.isSupported
        ? 'Chapters copied in memory. Could not save the project.'
        : null;
  }

  /// Saves (or updates by ID) the current battlefield + story into the
  /// project's [campaignDraft].
  Future<String?> saveMissionToCampaign() async {
    final (doc, err) = await exportCurrentMission();
    if (err != null || doc == null) return err ?? 'Export failed';
    final id = doc['id'] as String;
    final idx = campaignDraft.missions.indexWhere((m) => m['id'] == id);
    if (idx >= 0) {
      campaignDraft.missions[idx] = doc;
      log('Updated mission "${doc['name']}" in campaign "${campaignDraft.title}".');
    } else {
      campaignDraft.missions.add(doc);
      log('Added mission "${doc['name']}" to campaign "${campaignDraft.title}".');
    }
    await project.saveCampaignDraft(campaignDraft);
    notifyStateChanged();
    return null;
  }

  void removeMissionFromCampaign(int index) {
    if (index < 0 || index >= campaignDraft.missions.length) return;
    final removed = campaignDraft.missions.removeAt(index);
    unawaited(project.saveCampaignDraft(campaignDraft));
    log('Removed "${removed['name']}" from campaign.');
    notifyStateChanged();
  }

  void moveCampaignMission(int oldIndex, int newIndex) {
    if (oldIndex < 0 ||
        oldIndex >= campaignDraft.missions.length ||
        newIndex < 0 ||
        newIndex >= campaignDraft.missions.length) {
      return;
    }
    final item = campaignDraft.missions.removeAt(oldIndex);
    campaignDraft.missions.insert(newIndex, item);
    unawaited(project.saveCampaignDraft(campaignDraft));
    notifyStateChanged();
  }

  /// Builds a validated `RTSCAMP1` JSON string from the current [campaignDraft]
  /// + active unit & production definitions.
  String buildCampaignPackageJson() {
    final pkg = campaignDraft.toPackageJson(
      units: unitDefinitions,
      production: productionRules,
    );
    return const JsonEncoder.withIndent('  ').convert(pkg);
  }

  /// Installs the project's [campaignDraft] into the engine and opens the
  /// Campaign Briefing Screen to play it end-to-end.
  Future<String?> playtestCustomCampaign() async {
    if (campaignDraft.missions.isEmpty) {
      final err = await saveMissionToCampaign();
      if (err != null) return err;
    }
    final bundleJson = buildCampaignPackageJson();
    final err = await engine.installCampaignJson(bundleJson);
    if (err.isNotEmpty) {
      log('Campaign validation failed: $err');
      return err;
    }
    await refreshCampaignMeta(notify: false);
    await refreshCampaign();
    showBriefing(true);
    log('Loaded custom campaign "${campaignDraft.title}" for playtest.');
    return null;
  }

  /// Validates and writes a self-contained `.rtscampaign` release bundle.
  /// Returns `(writtenPath, null)` on success or `(null, error)` on failure.
  Future<(String?, String?)> publishCampaignBundle() async {
    if (campaignDraft.missions.isEmpty) {
      final err = await saveMissionToCampaign();
      if (err != null) return (null, err);
    }
    final bundleJson = buildCampaignPackageJson();
    final err = await engine.installCampaignJson(bundleJson);
    if (err.isNotEmpty) {
      log('Campaign publish rejected: $err');
      return (null, err);
    }
    await refreshCampaignMeta(notify: false);
    await refreshCampaign();
    final path = await project.writeCampaignBundle(
      id: campaignDraft.id,
      bundleJson: bundleJson,
      stageForStandalone: true,
    );
    await refreshInstalledCampaigns(notify: false);
    notifyStateChanged();
    return (path ?? 'in-memory (${bundleJson.length} bytes)', null);
  }

  /// Loads a `.rtscampaign` file from disk into the active engine (used by both
  /// Studio and Standalone Game Mode).
  Future<String?> loadInstalledCampaign(String filePath) async {
    final raw = await project.readCampaignBundleFile(filePath);
    if (raw == null) return 'Could not read campaign file: $filePath';
    final err = await engine.installCampaignJson(raw);
    if (err.isNotEmpty) {
      log('Campaign load failed: $err');
      return err;
    }
    await refreshContentCatalog(notify: false);
    await refreshCampaignMeta(notify: false);
    await refreshCampaign();
    log('Activated campaign "${activeCampaignMeta.title}".');
    notifyStateChanged();
    return null;
  }

  Future<void> resetToBuiltInCampaign() async {
    await engine.resetCampaignToDefault();
    await refreshContentCatalog(notify: false);
    await refreshCampaignMeta(notify: false);
    await refreshCampaign();
    log('Switched back to built-in Vanguard Chronicles campaign.');
    notifyStateChanged();
  }

  Future<void> refreshCampaignMeta({bool notify = true}) async {
    try {
      final raw = await engine.activeCampaignMetaJson();
      if (raw.isEmpty) return;
      activeCampaignMeta = CampaignMeta.fromJson(jsonDecode(raw) as Map<String, dynamic>);
      project.activeCampaignId = activeCampaignMeta.id;
      if (notify) notifyStateChanged();
    } catch (_) {}
  }

  Future<void> refreshInstalledCampaigns({bool notify = true}) async {
    installedCampaigns = await project.discoverCampaignBundles();
    if (notify) notifyStateChanged();
  }
}
