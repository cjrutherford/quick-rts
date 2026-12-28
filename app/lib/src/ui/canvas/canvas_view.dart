import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter/scheduler.dart';

import '../../coords.dart';
import '../../data/authoring_models.dart';
import '../../engine/game_engine.dart';
import '../../engine/engine_bootstrap.dart' show hasGameSurface;
import '../../rust/bridge.dart/api.dart' show UnitBridge;
import '../../state/studio_controller.dart';
import '../shared.dart';
import 'webgpu_walkthrough.dart';

/// The battlefield viewport.
///
/// Repaints at 60 Hz via [StudioController.frame] so motion is smooth, and also
/// listens to the controller itself: the camera lives there, so a zoom or pan
/// has to rebuild this subtree or the view would lag a frame behind the world.
/// It deliberately does not listen
/// to the controller, so a 5 Hz status refresh cannot rebuild it and the panels
/// cannot rebuild it at 60 Hz.
class CanvasView extends StatefulWidget {
  const CanvasView({required this.controller, super.key});

  static final cameraKeys = {
    LogicalKeyboardKey.keyW: 87,
    LogicalKeyboardKey.keyS: 83,
    LogicalKeyboardKey.keyA: 65,
    LogicalKeyboardKey.keyD: 68,
    LogicalKeyboardKey.arrowUp: 38,
    LogicalKeyboardKey.arrowDown: 40,
    LogicalKeyboardKey.arrowLeft: 37,
    LogicalKeyboardKey.arrowRight: 39,
  };

  final StudioController controller;

  @override
  State<CanvasView> createState() => _CanvasViewState();
}

class _CanvasViewState extends State<CanvasView> with WidgetsBindingObserver {
  Timer? _resizeTimer;
  int _lastRequestedW = GameEngine.canvasWidth;
  int _lastRequestedH = GameEngine.canvasHeight;
  Size _canvasSize = Size(
    GameEngine.canvasWidth.toDouble(),
    GameEngine.canvasHeight.toDouble(),
  );

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    HardwareKeyboard.instance.addHandler(_keyboard);
    _lastRequestedW = c.engine.viewportWidth;
    _lastRequestedH = c.engine.viewportHeight;
  }

  @override
  void dispose() {
    HardwareKeyboard.instance.removeHandler(_keyboard);
    WidgetsBinding.instance.removeObserver(this);
    c.releaseAllCameraKeys();
    _resizeTimer?.cancel();
    if (_wheelFrame != null) {
      SchedulerBinding.instance.cancelFrameCallbackWithId(_wheelFrame!);
    }
    _markerHover.dispose();
    super.dispose();
  }

  /// Schedules a debounced GPU render target resize matching the pane aspect
  /// ratio, accounting for display density and aligned GPU readback rows.
  void _scheduleRendererResize(Size paneSize) {
    if (paneSize.width < 64 || paneSize.height < 64) return;
    c.canvasSize = paneSize;
    final density = MediaQuery.devicePixelRatioOf(context);
    var w = paneSize.width * density;
    var h = paneSize.height * density;
    final maxW = c.isWeb ? c.webFrameBudget.maxWidth.toDouble() : 1920.0;
    final maxH = c.isWeb ? maxW * .625 : 1200.0;
    if (w > maxW || h > maxH) {
      final scale = (maxW / w) < (maxH / h) ? (maxW / w) : (maxH / h);
      w *= scale;
      h *= scale;
    }
    // WebGPU pads staging rows internally and strips padding on readback.
    // Matching the physical pane exactly avoids resampling the entire image.
    final targetW = c.isWeb
        ? w.round().clamp(64, 1920) + 2 * c.frameMargin
        : ((w / 64.0).ceil() * 64).clamp(320, 1920);
    final targetH = c.isWeb
        ? h.round().clamp(64, 1200) + 2 * c.frameMargin
        : ((targetW * paneSize.height / paneSize.width / 8.0).round() * 8).clamp(
            240,
            1240,
          );
    if (targetW == _lastRequestedW && targetH == _lastRequestedH) return;
    _lastRequestedW = targetW;
    _lastRequestedH = targetH;
    _resizeTimer?.cancel();
    _resizeTimer = Timer(const Duration(milliseconds: 90), () {
      if (mounted) {
        c.resizeViewport(targetW, targetH);
      }
    });
  }

  /// Where the placement ghost sits, in canvas-local pixels.
  Offset? _placementPointer;
  final _markerHover = ValueNotifier<Offset?>(null);

  /// Middle-drag anchor, so the map tracks the cursor 1:1.
  Offset? _panAnchor;
  int? _panPointer;

  /// Modifier keys are sampled from the keyboard at the moment of the event.
  /// Reading them live rather than tracking key events keeps this correct when
  /// the window loses focus mid-drag, which is exactly when stale state lies.
  bool get _shiftHeld =>
      HardwareKeyboard.instance.logicalKeysPressed.contains(LogicalKeyboardKey.shift) ||
      HardwareKeyboard.instance.logicalKeysPressed.contains(
        LogicalKeyboardKey.shiftLeft,
      ) ||
      HardwareKeyboard.instance.logicalKeysPressed.contains(
        LogicalKeyboardKey.shiftRight,
      );

  bool get _ctrlHeld =>
      HardwareKeyboard.instance.logicalKeysPressed.contains(LogicalKeyboardKey.control) ||
      HardwareKeyboard.instance.logicalKeysPressed.contains(
        LogicalKeyboardKey.controlLeft,
      ) ||
      HardwareKeyboard.instance.logicalKeysPressed.contains(
        LogicalKeyboardKey.controlRight,
      );

  DateTime? _lastClickAt;
  Offset? _lastClickAtPos;

  Offset? _dragStart;
  Offset? _dragEnd;

  StudioController get c => widget.controller;

  Offset _flat(Offset pixel) => WorldCoords.pixelToWorld(
    pixel,
    _canvasSize,
    Offset(c.camX, c.camY),
    c.camHalfExtent,
  );

  Offset _world(Offset pixel) => WorldCoords.terrainPoint(_flat(pixel), c.mapElevation);

  void _hover(PointerHoverEvent event, Size size) {
    _updateEdgePan(event.localPosition, size);
    _markerHover.value = c.isGameMode && !c.isPlacingStructure
        ? event.localPosition
        : null;
    if (!c.isPlacingStructure) return;
    final point = _world(event.localPosition);
    setState(() => _placementPointer = event.localPosition);
    unawaited(c.updatePlacementPreview(point.dx, point.dy));
  }

  Future<void> _onPointerDown(PointerDownEvent e) async {
    // A tab returning from a suspended state may need a fresh user gesture.
    c.sound.unlock();
    c.edgePanDir = Offset.zero;
    final point = _world(e.localPosition);
    final x = point.dx;
    final y = point.dy;

    // Middle button always pans, in every tool, so navigation never depends on
    // which tool happens to be active.
    if (e.buttons == kMiddleMouseButton ||
        (e.buttons == kPrimaryMouseButton && _spaceIsDown)) {
      c.panningCamera = true;
      c.alertJumpPending = false;
      _panPointer = e.pointer;
      setState(() => _panAnchor = e.localPosition);
      return;
    }

    if (e.buttons == kSecondaryMouseButton) {
      if (c.isPlacingStructure) {
        c.cancelPlacingStructure();
      } else if (c.armedAttackMove) {
        c.disarmAttackMove();
      } else {
        await c.moveSelected(x, y);
      }
      return;
    }
    if (e.buttons != kPrimaryMouseButton) return;
    if (c.isPlacingStructure) {
      await c.commitPlacement(x, y);
      return;
    }
    if (c.armedAttackMove) {
      c.disarmAttackMove();
      await c.commandAttackMove(x, y);
      return;
    }

    switch (c.activeTool) {
      case EditorTool.select:
        setState(() {
          _dragStart = e.localPosition;
          _dragEnd = e.localPosition;
        });
      case EditorTool.placeUnit:
        await c.placeSelectedUnitAt(x, y);
      case EditorTool.spawnPlayer:
        await c.spawnUnit(x, y, 0);
      case EditorTool.spawnEnemy:
        await c.spawnUnit(x, y, 1);
      case EditorTool.spawnResource:
        await c.spawnUnit(x, y, 3);
      case EditorTool.spawnAether:
        await c.spawnUnit(x, y, 4);
      case EditorTool.paintObstacle:
        c.pushUndoSnapshot();
        await c.paintObstacle(x, y, true);
        c.log('Painted obstacle at (${x.toStringAsFixed(2)}, ${y.toStringAsFixed(2)})');
      case EditorTool.eraseObstacle:
        c.pushUndoSnapshot();
        await c.paintObstacle(x, y, false);
        c.log('Cleared obstacle at (${x.toStringAsFixed(2)}, ${y.toStringAsFixed(2)})');
      case EditorTool.raiseElevation:
        c.pushUndoSnapshot();
        await c.paintElevation(x, y, c.brushStrength);
      case EditorTool.lowerElevation:
        c.pushUndoSnapshot();
        await c.paintElevation(x, y, -c.brushStrength);
      case EditorTool.paintWater:
        c.pushUndoSnapshot();
        await c.paintWater(x, y, c.brushRadius, true);
      case EditorTool.eraseWater:
        c.pushUndoSnapshot();
        await c.paintWater(x, y, c.brushRadius, false);
    }
  }

  Future<void> _onPointerMove(PointerMoveEvent e) async {
    // Placement follows the pointer with no button held, so the ghost is
    // visible before the player commits.
    if (c.panningCamera) {
      if (_panPointer != e.pointer) return;
      final anchor = _panAnchor ?? e.localPosition;
      // Consume each segment exactly once, before awaiting the bridge.
      _panAnchor = e.localPosition;
      final anchorWorld = _flat(anchor);
      final cursorWorld = _flat(e.localPosition);
      await c.panCamera(anchorWorld.dx - cursorWorld.dx, anchorWorld.dy - cursorWorld.dy);
      return;
    }

    if (c.activeTool == EditorTool.select && _dragStart != null) {
      setState(() => _dragEnd = e.localPosition);
      return;
    }
    // Terrain brushes paint continuously while the button is held.
    if (e.buttons != kPrimaryMouseButton) return;
    final point = _world(e.localPosition);
    final x = point.dx;
    final y = point.dy;
    switch (c.activeTool) {
      case EditorTool.paintObstacle:
        await c.paintObstacle(x, y, true);
      case EditorTool.eraseObstacle:
        await c.paintObstacle(x, y, false);
      case EditorTool.raiseElevation:
        await c.paintElevation(x, y, c.brushStrength);
      case EditorTool.lowerElevation:
        await c.paintElevation(x, y, -c.brushStrength);
      case EditorTool.paintWater:
        await c.paintWater(x, y, c.brushRadius, true);
      case EditorTool.eraseWater:
        await c.paintWater(x, y, c.brushRadius, false);
      default:
        break;
    }
  }

  bool _spaceHeld = false;

  bool _keyboard(KeyEvent event) {
    if (event is KeyUpEvent) {
      final code = CanvasView.cameraKeys[event.logicalKey];
      if (code != null) c.releaseCameraKey(code);
      if (event.logicalKey == LogicalKeyboardKey.space && c.alertJumpPending) {
        c.alertJumpPending = false;
        if (!event.synthesized && c.isGameMode) unawaited(c.jumpToLastAlert());
      }
    }
    if (event.logicalKey == LogicalKeyboardKey.space && _spaceHeld != _spaceIsDown) {
      setState(() => _spaceHeld = _spaceIsDown);
    }
    return false;
  }

  void _cancelGesture() {
    c.panningCamera = false;
    c.edgePanDir = Offset.zero;
    setState(() {
      _panAnchor = null;
      _panPointer = null;
      _dragStart = _dragEnd = null;
    });
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (state == AppLifecycleState.resumed) return;
    c.releaseAllCameraKeys();
    _spaceHeld = false;
    _cancelGesture();
  }

  /// Space-drag pans, the way it does in Photoshop and Figma.
  ///
  /// Middle-drag stays bound as well. Both are honoured because they come from
  /// different vocabularies -- middle-drag is what an RTS muscle memory reaches
  /// for, space-drag is what anyone arriving from a design tool reaches for --
  /// and there is no reason to make a player learn which one this game picked.
  ///
  /// Tracked through [HardwareKeyboard] rather than a `KeyboardListener`. A
  /// `FocusNode` that nothing focuses never sees a key event, which is exactly
  /// what happened first: the shortcut compiled, analysed and tested clean, and
  /// did nothing, because the widget was never given focus. The hardware
  /// keyboard is a global singleton and needs none.
  bool get _spaceIsDown =>
      HardwareKeyboard.instance.logicalKeysPressed.contains(LogicalKeyboardKey.space);

  int? _wheelFrame;
  double _scrollPixels = 0;
  Offset _wheelFocus = Offset.zero;

  // Browser trackpads stream fractional pixel deltas. Integrate those pixels
  // once per display frame, with no animation backlog after the wheel stops.
  void _flushWheel(Duration _) {
    _wheelFrame = null;
    final pixels = _scrollPixels.clamp(-160.0, 160.0);
    _scrollPixels = 0;
    if (!mounted || pixels == 0) return;
    final focus = _flat(_wheelFocus);
    unawaited(c.zoomCamera(math.exp(-pixels * .0012), focus.dx, focus.dy));
  }

  void _onWheel(PointerSignalEvent e) {
    if (e is! PointerScrollEvent) return;
    if (e.scrollDelta.dx.abs() > e.scrollDelta.dy.abs()) {
      unawaited(
        c.panCamera(
          2 *
              WorldCoords.viewHalfExtents(c.camHalfExtent, _canvasSize).width *
              e.scrollDelta.dx /
              _canvasSize.width,
          0,
        ),
      );
      return;
    }
    if (e.scrollDelta.dy == 0) return;
    if (c.isWeb) {
      GestureBinding.instance.pointerSignalResolver.register(e, (_) {
        _scrollPixels += e.scrollDelta.dy;
        _wheelFocus = e.localPosition;
        _wheelFrame ??= SchedulerBinding.instance.scheduleFrameCallback(_flushWheel);
      });
      return;
    }
    final factor = e.scrollDelta.dy > 0 ? 0.88 : 1.14;
    final p = _flat(e.localPosition);
    c.zoomCamera(factor, p.dx, p.dy);
  }

  /// Double-click selects every unit sharing the clicked unit's type.
  ///
  /// Sampled from the release position with a time window, because a synthetic
  /// double-click cannot be told apart from two slow clicks without one.
  bool _isDoubleClick(PointerUpEvent e) {
    final now = DateTime.now();
    final previousTime = _lastClickAt;
    final previousPos = _lastClickAtPos;
    _lastClickAt = now;
    _lastClickAtPos = e.localPosition;

    final isDouble =
        previousTime != null &&
        previousPos != null &&
        now.difference(previousTime) < const Duration(milliseconds: 350) &&
        (e.localPosition - previousPos).distance < 6;

    if (isDouble) _lastClickAt = null;
    return isDouble;
  }

  Future<void> _onPointerUp(PointerUpEvent e) async {
    if (c.panningCamera) {
      if (e.pointer == _panPointer) _cancelGesture();
      return;
    }

    if (c.activeTool != EditorTool.select || _dragStart == null || _dragEnd == null) {
      return;
    }
    final start = _dragStart!;
    final end = _dragEnd!;
    final wasClick = (end - start).distance < 5.0;
    setState(() {
      _dragStart = null;
      _dragEnd = null;
    });

    final from = _world(start);
    final to = _world(end);
    final ax = from.dx;
    final ay = from.dy;
    final additive = _shiftHeld || _ctrlHeld;
    final removing = _ctrlHeld && !_shiftHeld;

    if (wasClick) {
      if (removing) {
        await c.selectRemoveAt(ax, ay);
      } else if (additive) {
        await c.selectAddAt(ax, ay);
      } else if (_isDoubleClick(e)) {
        await c.selectSameTypeAt(ax, ay);
      } else {
        await c.selectAt(ax, ay);
      }
    } else if (additive) {
      await c.selectAddArea(ax, ay, to.dx, to.dy);
    } else {
      await c.selectArea(Offset2D(ax, ay), Offset2D(to.dx, to.dy));
    }
  }

  @override
  Widget build(BuildContext context) {
    if (!c.initialized) {
      // A renderer failure with no WebGPU adapter has a known remedy, so it gets
      // the remedy rather than a spinner that never resolves.
      if (c.needsWebgpuHelp) {
        return ListenableBuilder(
          listenable: c,
          builder: (context, _) => WebgpuWalkthrough(
            support: c.engine.webgpu,
            failure: c.rendererFailure ?? 'unknown',
            rechecking: c.recheckingWebgpu,
            onRecheck: () async {
              c.beginWebgpuRecheck();
              await c.recheckWebgpu();
              c.endWebgpuRecheck();
            },
          ),
        );
      }
      return const Center(child: CircularProgressIndicator());
    }

    // Two nested builders rather than one `Listenable.merge`. Constructing a
    // fresh merge on every build re-subscribes the entire subtree each time,
    // and a canvas that stops hearing the controller silently stops
    // repainting -- which is what produced a set of byte-identical screenshots.
    return LayoutBuilder(
      builder: (context, constraints) {
        final liveSize = Size(
          constraints.maxWidth.isFinite && constraints.maxWidth > 0
              ? constraints.maxWidth
              : GameEngine.canvasWidth.toDouble(),
          constraints.maxHeight.isFinite && constraints.maxHeight > 0
              ? constraints.maxHeight
              : GameEngine.canvasHeight.toDouble(),
        );
        _canvasSize = liveSize;
        return _buildViewport(context, liveSize);
      },
    );
  }

  /// Updates classic RTS screen-edge scroll vector when hovering near canvas borders.
  void _updateEdgePan(Offset localPos, Size size) {
    if (!c.isGameMode || c.panningCamera || _dragStart != null) {
      if (c.edgePanDir != Offset.zero) c.edgePanDir = Offset.zero;
      return;
    }
    // A broad approach strip gives the pointer room before it enters the
    // command panel. Ease in, then reach full speed in the outer 12 pixels.
    final margin = math.min(40.0, size.shortestSide * 0.12);
    double axis(double position, double extent) {
      final distance = math.min(position, extent - position);
      if (distance >= margin) return 0;
      final speed = ((margin - distance) / (margin * 0.7)).clamp(0.0, 1.0);
      return position < extent / 2 ? -speed : speed;
    }

    c.edgePanDir = Offset(axis(localPos.dx, size.width), -axis(localPos.dy, size.height));
  }

  /// Renders the responsive WGPU battlefield, tactical overlays, and selection box.
  Widget _buildViewport(BuildContext context, Size liveSize) {
    return ListenableBuilder(
      listenable: c.frame,
      builder: (context, _) {
        _scheduleRendererResize(liveSize);
        return ListenableBuilder(
          listenable: c,
          builder: (context, _) {
            return MouseRegion(
              onEnter: (e) => _updateEdgePan(e.localPosition, liveSize),
              onHover: (e) => _hover(e, liveSize),
              onExit: (_) {
                _markerHover.value = null;
                c.edgePanDir = Offset.zero;
                if (mounted && _placementPointer != null) {
                  setState(() => _placementPointer = null);
                }
              },
              cursor: c.panningCamera
                  ? SystemMouseCursors.grabbing
                  : _spaceHeld
                  ? SystemMouseCursors.grab
                  : SystemMouseCursors.precise,
              child: Listener(
                onPointerSignal: _onWheel,
                onPointerDown: _onPointerDown,
                onPointerMove: _onPointerMove,
                onPointerUp: _onPointerUp,
                onPointerCancel: (_) => _cancelGesture(),
                behavior: HitTestBehavior.opaque,
                child: SizedBox(
                  width: liveSize.width,
                  height: liveSize.height,
                  child: Stack(
                    fit: StackFit.expand,
                    children: [
                      // Hard clip. At high zoom overlays can project outside
                      // the canvas box, so clipping keeps panels clean.
                      ClipRect(
                        child: DecoratedBox(
                          position: DecorationPosition.foreground,
                          decoration: BoxDecoration(
                            border: Border.all(color: StudioColors.border, width: 1),
                          ),
                          child: ColoredBox(color: Colors.black, child: _surface()),
                        ),
                      ),
                      Positioned.fill(
                        child: IgnorePointer(
                          // Moving health bars should not repaint the command deck
                          // or the browser platform view behind them.
                          child: RepaintBoundary(
                            child: ClipRect(
                              child: CustomPaint(
                                size: liveSize,
                                painter: _TacticalOverlayPainter(
                                  ironPass: c.ironPassPilot,
                                  fieldScale: c.fieldScale,
                                  units: c.units,
                                  placingRefinery:
                                      c.pendingStructure?.defId == 'vanguard_refinery',
                                  heights: c.mapElevation,
                                  rallies: {
                                    for (final b in c.selectedProducers)
                                      if (b.rallyX != null && b.rallyY != null)
                                        b.entityBits: Offset(b.rallyX!, b.rallyY!),
                                  },
                                  buildingNames: {
                                    for (final b in c.buildings)
                                      b.entityBits: b.name.replaceFirst('Vanguard ', ''),
                                  },
                                  markerHover: _markerHover,
                                  markers: c.pendingMarkers,
                                  world: c.isGameMode ? const {} : c.missionDraft.world,
                                  draftObjectives: c.isGameMode
                                      ? const []
                                      : c.missionDraft.objectives,
                                  draftTriggers: c.isGameMode
                                      ? const []
                                      : c.missionDraft.triggers,
                                  orderPing: c.orderPing,
                                  camX: c.camX,
                                  camY: c.camY,
                                  camHalfExtent: c.camHalfExtent,
                                ),
                              ),
                            ),
                          ),
                        ),
                      ),
                      if (c.isPlacingStructure && _placementPointer != null)
                        _PlacementGhost(
                          controller: c,
                          center: _placementPointer!,
                          canvasSize: liveSize,
                        ),
                      if (_dragStart != null && _dragEnd != null)
                        Positioned.fromRect(
                          rect: Rect.fromPoints(_dragStart!, _dragEnd!),
                          child: Container(
                            decoration: BoxDecoration(
                              color: const Color(0x338B5CF6),
                              border: Border.all(color: StudioColors.violet, width: 1.5),
                            ),
                          ),
                        ),
                    ],
                  ),
                ),
              ),
            );
          },
        );
      },
    );
  }

  /// The battlefield surface: a frame from the Rust renderer, and nothing else.
  ///
  /// Scales cleanly to fill the responsive workspace pane while preserving 1:1
  /// alignment with [WorldCoords] and tactical overlays.
  Widget _surface() {
    if (hasGameSurface) {
      return const IgnorePointer(child: HtmlElementView(viewType: 'rts-battlefield'));
    }
    final image = c.pixelImage;
    if (image == null) {
      return const SizedBox.expand();
    }
    final density = MediaQuery.devicePixelRatioOf(context);
    final innerW = image.width - 2 * c.presentedMargin;
    final innerH = image.height - 2 * c.presentedMargin;
    final exact =
        innerW == (_canvasSize.width * density).round() &&
        innerH == (_canvasSize.height * density).round();
    Widget pixels = RawImage(
      image: image,
      fit: BoxFit.fill,
      filterQuality: !c.isWeb
          ? FilterQuality.medium
          : exact
          ? FilterQuality.none
          : FilterQuality.low,
    );
    if (c.presentedMargin > 0) {
      // Keep the extra terrain outside the clip until the camera moves.
      final width = _canvasSize.width * image.width / innerW;
      final height = _canvasSize.height * image.height / innerH;
      pixels = OverflowBox(
        minWidth: width,
        maxWidth: width,
        minHeight: height,
        maxHeight: height,
        child: pixels,
      );
    }
    // Reproject the last completed frame while the GPU is drawing the new
    // view. Orthographic projection makes this exact even on elevated land.
    final source = c.presentedCamera;
    if (!c.isWeb ||
        source == null ||
        (source.halfExtent == c.camHalfExtent &&
            source.x == c.camX &&
            source.y == c.camY)) {
      return pixels;
    }
    final scale = source.halfExtent / c.camHalfExtent;
    final center = WorldCoords.worldToPixel(
      Offset(source.x, source.y),
      _canvasSize,
      Offset(c.camX, c.camY),
      c.camHalfExtent,
    );
    final offset = center - _canvasSize.center(Offset.zero) * scale;
    return Transform.translate(
      offset: offset,
      child: Transform.scale(scale: scale, alignment: Alignment.topLeft, child: pixels),
    );
  }
}

/// Preview of where a pending structure would land.
///
/// Green when the engine says the footprint is legal, red when not, with the
/// engine's own reason underneath. The colour is driven by [placementAllowed]
/// rather than recomputed here, so the preview can never claim a build is legal
/// that the engine will then refuse.
class _PlacementGhost extends StatelessWidget {
  const _PlacementGhost({
    required this.controller,
    required this.center,
    required this.canvasSize,
  });

  final StudioController controller;
  final Offset center;
  final Size canvasSize;

  @override
  Widget build(BuildContext context) {
    final allowed = controller.placementAllowed;
    final color = allowed ? StudioColors.emerald : StudioColors.crimson;
    final reason = controller.placementReason;
    // Scale footprint dynamically to match real world radius (0.08 world units)
    // at any camera zoom level.
    final footprintPx =
        ((0.08 /
                    controller.fieldScale /
                    WorldCoords.viewHalfExtents(
                      controller.camHalfExtent,
                      canvasSize,
                    ).width) *
                (canvasSize.width * 0.5))
            .clamp(12.0, 96.0);

    return Positioned.fill(
      child: IgnorePointer(
        child: Stack(
          children: [
            Positioned(
              left: center.dx - footprintPx,
              top: center.dy - footprintPx,
              width: footprintPx * 2,
              height: footprintPx * 2,
              child: Container(
                decoration: BoxDecoration(
                  color: color.withValues(alpha: 0.18),
                  border: Border.all(color: color, width: 2),
                  borderRadius: BorderRadius.circular(3),
                ),
              ),
            ),
            if (reason.isNotEmpty)
              Positioned(
                left: (center.dx - 98).clamp(0.0, math.max(0.0, canvasSize.width - 196)),
                top: (center.dy + footprintPx + 4).clamp(
                  0.0,
                  math.max(0.0, canvasSize.height - 48),
                ),
                width: 196,
                child: ColoredBox(
                  color: const Color(0xe5091018),
                  child: Padding(
                    padding: const EdgeInsets.all(5),
                    child: Text(
                      reason,
                      textAlign: TextAlign.center,
                      style: TextStyle(
                        fontSize: 11,
                        color: color,
                        fontWeight: FontWeight.bold,
                      ),
                    ),
                  ),
                ),
              ),
          ],
        ),
      ),
    );
  }
}

/// Tactical HUD overlay painted cleanly above the WGPU battlefield:
/// - Mission objective zones (Hold Zone rects, Reach & Escort target beacons)
/// - Authored wave spawn beacons while editing in Studio
/// - Transient order ping confirmation ring
/// - Crisp HP bars for selected or damaged units
class _TacticalOverlayPainter extends CustomPainter {
  final bool ironPass;
  _TacticalOverlayPainter({
    required this.ironPass,
    required this.markerHover,
    required this.units,
    required this.fieldScale,
    required this.placingRefinery,
    required this.buildingNames,
    required this.heights,
    required this.rallies,
    required this.markers,
    required this.world,
    required this.draftObjectives,
    required this.draftTriggers,
    required this.orderPing,
    required this.camX,
    required this.camY,
    required this.camHalfExtent,
  }) : super(repaint: markerHover);

  final ValueNotifier<Offset?> markerHover;
  final List<UnitBridge> units;
  final double fieldScale;
  final bool placingRefinery;
  final Map<BigInt, String> buildingNames;
  final List<double> heights;
  final Map<BigInt, Offset> rallies;
  final List<MissionMarker> markers;
  final Map<String, dynamic> world;
  final List<MissionObjectiveDraft> draftObjectives;
  final List<MissionTriggerDraft> draftTriggers;
  final OrderPing? orderPing;
  final double camX;
  final double camY;
  final double camHalfExtent;

  Offset _toPx(double wx, double wy, Size size) => WorldCoords.worldToPixel(
    Offset(wx, wy),
    size,
    Offset(camX, camY),
    camHalfExtent,
    z: WorldCoords.terrainZ(heights, wx, wy),
  );

  @override
  void paint(Canvas canvas, Size size) {
    Offset at(List p) => _toPx((p[0] as num).toDouble(), (p[1] as num).toDouble(), size);
    for (final f in world['features'] ?? []) {
      final ink = Paint()
        ..strokeWidth = 3
        ..color = switch (f['kind']) {
          'river' => Colors.lightBlue,
          'forest' => Colors.green,
          'ridge' || 'ruins' => Colors.blueGrey,
          _ => Colors.amber,
        };
      canvas.drawLine(at(f['a']), at(f['b']), ink);
    }
    for (final b in world['bases'] ?? []) {
      final home = at(b['home']);
      final ink = Paint()
        ..strokeWidth = 2
        ..color = Colors.redAccent;
      var prev = home;
      for (final p in b['patrol']) {
        canvas.drawLine(prev, at(p), ink);
        prev = at(p);
        canvas.drawCircle(prev, 4, ink);
      }
      canvas.drawLine(prev, home, ink);
      _drawLabel(canvas, home, 'CAMP', Colors.redAccent);
      _drawLabel(canvas, at(b['mine']), 'GOLD', StudioColors.amber);
      if (b['expansion'] != null) {
        _drawLabel(canvas, at(b['expansion']), 'OUTPOST', Colors.redAccent);
      }
    }
    // Keep map symbols visible. Only the closest hovered objective gets
    // a text plate, so an offscreen anchor can never leave a clipped label.
    final cursor = markerHover.value;
    (Offset, String, Color)? hovered;
    var nearest = 22.0;
    for (final m in markers) {
      final zone = m.kind == 'hold_zone';
      final color = zone || m.optional ? StudioColors.teal : StudioColors.amber;
      final Offset anchor;
      if (zone) {
        _drawZone(canvas, size, m.x0, m.y0, m.x1, m.y1, '', color);
        anchor = _toPx((m.x0 + m.x1) / 2, (m.y0 + m.y1) / 2, size);
      } else if (m.kind == 'reach' || m.kind == 'escort') {
        anchor = _toPx(m.x, m.y, size);
        if (ironPass && m.label == StudioController.escortSix) {
          // Ground projection of the moving escort radius. Leave the cab
          // visible so the player can issue a follow order directly on Six.
          final ring = Path();
          for (var i = 0; i < 32; i++) {
            final a = i * math.pi / 16;
            final p = _toPx(m.x + .12 * math.cos(a), m.y + .12 * math.sin(a), size);
            if (i == 0) {
              ring.moveTo(p.dx, p.dy);
            } else {
              ring.lineTo(p.dx, p.dy);
            }
          }
          ring.close();
          canvas.drawPath(
            ring,
            Paint()
              ..style = PaintingStyle.stroke
              ..color = const Color(0x990a1929)
              ..strokeWidth = 3,
          );
          canvas.drawPath(
            ring,
            Paint()
              ..style = PaintingStyle.stroke
              ..color = color
              ..strokeWidth = 1.5,
          );
          continue;
        }
      } else {
        continue;
      }
      if (!(Offset.zero & size).contains(anchor) || size.shortestSide < 32) continue;
      final symbol = Offset(
        anchor.dx.clamp(16.0, size.width - 16),
        anchor.dy.clamp(16.0, size.height - 16),
      );
      _drawSymbol(canvas, symbol, color);
      if (cursor != null) {
        final distance = (cursor - symbol).distance;
        if (distance < nearest) {
          nearest = distance;
          hovered = (symbol, m.label, color);
        }
      }
    }

    // 2. Editor preview of authored mission zones & wave spawn points
    for (final obj in draftObjectives) {
      if (obj.type == 'hold_zone') {
        _drawZone(
          canvas,
          size,
          obj.x0,
          obj.y0,
          obj.x1,
          obj.y1,
          obj.label,
          StudioColors.violetSoft,
        );
      } else if (obj.type == 'reach' || obj.type == 'escort') {
        _drawBeacon(canvas, size, obj.x, obj.y, obj.label, StudioColors.violetSoft);
      }
    }
    for (final trig in draftTriggers) {
      if (trig.action == 'spawn_wave') {
        for (final group in trig.groups) {
          _drawBeacon(
            canvas,
            size,
            group.x,
            group.y,
            '${trig.label.isEmpty ? "Wave" : trig.label} (${trig.atSecond.round()}s)',
            StudioColors.crimson,
          );
        }
      }
    }

    // Show the full role for a single selection. At strategic zoom use
    // compact insignia, suppressing duplicates where squads overlap.
    final single = units.where((u) => u.isSelected).take(2).length == 1;
    final view = WorldCoords.viewHalfExtents(camHalfExtent, size);
    final scale = size.height / (2 * view.height * fieldScale);
    final overview = scale < 250;
    final compact = scale < 480;
    final badges = <Offset>[];
    // Leave the map clear at distance. One tooltip shares the objective
    // hover layer so nearby structures and resources cannot stack labels.
    void inspect(Offset anchor, String text, Color color) {
      if (cursor == null) return;
      final distance = (anchor - cursor).distance;
      if (distance < nearest) {
        nearest = distance;
        hovered = (anchor, text, color);
      }
    }

    const roles = {
      'vanguard_worker': ('Harvester · Repair', Icons.build),
      'vanguard_commander': ('Commander', Icons.star),
      'vanguard_scout': ('Recon Scout', Icons.double_arrow),
      'vanguard_infantry': ('Infantry', Icons.keyboard_arrow_up),
      'vanguard_tech_weapon': ('Tech Weapon', Icons.bolt),
      'vanguard_tank': ('Ironclad Siege Tank', Icons.shield),
      'vanguard_howitzer': ('Longbow Artillery', Icons.gps_fixed),
      'vanguard_paladin': ('Solar Paladin', Icons.add),
    };
    for (final u in units) {
      if ((u.alliance == 3 || u.alliance == 4) &&
          !u.defId.startsWith('terrain_') &&
          !u.defId.startsWith('obsidian_')) {
        final p = _toPx(u.x, u.y, size);
        if (!(Offset.zero & size).inflate(40).contains(p)) continue;
        if (u.resourceRemaining <= 0) continue;
        final aether = u.alliance == 4;
        if (aether && placingRefinery && u.resourceRemaining > 0) {
          _drawBeacon(
            canvas,
            size,
            u.x,
            u.y,
            'Build Refinery here · ${u.resourceRemaining} Aether',
            StudioColors.cyan,
          );
          continue;
        }
        final resource = aether
            ? 'Aether Rift · ${u.resourceRemaining}'
            : 'Gold · ${u.resourceRemaining}';
        final color = aether ? StudioColors.cyan : StudioColors.amber;
        if (compact && !u.isSelected) {
          inspect(p, resource, color);
        } else {
          _drawLabel(canvas, p + const Offset(8, -18), resource, color, viewport: size);
        }
        continue;
      }
      if (u.maxHp <= 1) continue;
      if (u.isSelected && u.defId == 'vanguard_worker') {
        // Project the repair perimeter onto the same terrain as the units.
        final ring = Path();
        for (var i = 0; i < 48; i++) {
          final angle = i * math.pi / 24;
          final point = _toPx(
            u.x + .22 / fieldScale * math.cos(angle),
            u.y + .22 / fieldScale * math.sin(angle),
            size,
          );
          if (i == 0) {
            ring.moveTo(point.dx, point.dy);
          } else {
            ring.lineTo(point.dx, point.dy);
          }
        }
        ring.close();
        canvas.drawPath(ring, Paint()..color = StudioColors.teal.withValues(alpha: .04));
        canvas.drawPath(
          ring,
          Paint()
            ..color = StudioColors.teal.withValues(alpha: .46)
            ..style = PaintingStyle.stroke
            ..strokeWidth = 1.2,
        );
      }
      final rally = rallies[u.id];
      if (rally != null) {
        final flag = _toPx(rally.dx, rally.dy, size);
        final start = _toPx(u.x, u.y, size);
        final ink = Paint()
          ..color = StudioColors.amber
          ..strokeWidth = 2;
        canvas.drawLine(
          start,
          flag,
          Paint()
            ..color = StudioColors.amber.withValues(alpha: .58)
            ..strokeWidth = 1.5,
        );
        canvas.drawCircle(flag, 4, ink);
        canvas.drawLine(flag, flag - const Offset(0, 26), ink);
        canvas.drawPath(
          Path()
            ..moveTo(flag.dx, flag.dy - 26)
            ..relativeLineTo(18, 6)
            ..relativeLineTo(-18, 6)
            ..close(),
          ink,
        );
        _drawLabel(canvas, flag + const Offset(7, -12), 'RALLY', StudioColors.amber);
      }
      final role = u.alliance == 0 ? roles[u.defId] : null;
      final selectedName = single && u.isSelected ? role?.$1 : null;
      final building = buildingNames[u.id];
      if (compact && building != null && !u.isSelected) {
        inspect(_toPx(u.x, u.y, size), building, Colors.white);
      }
      final name = u.defId == 'vanguard_supply_truck'
          ? (ironPass ? '✚  SIX  •  HOSPITAL' : 'RELIEF CONVOY')
          : (compact && !u.isSelected ? null : building) ?? selectedName;
      final showHealth =
          u.defId == "vanguard_supply_truck" || u.isSelected || u.hp < u.maxHp;
      final badge =
          role != null &&
          scale < 535 &&
          selectedName == null &&
          (!overview || u.isSelected || u.defId == 'vanguard_commander');
      if (name == null && !showHealth && !badge) continue;
      final p = _toPx(u.x, u.y, size);
      if (p.dx < -20 || p.dx > size.width + 20 || p.dy < -20 || p.dy > size.height + 20) {
        continue;
      }
      if (badge && !badges.any((q) => (p - q).distanceSquared < 18 * 18)) {
        badges.add(p);
        final icon = role.$2;
        final center = p + Offset(0, (scale * .029).clamp(11, 16));
        canvas.drawCircle(center, 8, Paint()..color = const Color(0xE5091423));
        final glyph = TextPainter(
          text: TextSpan(
            text: String.fromCharCode(icon.codePoint),
            style: TextStyle(
              fontFamily: icon.fontFamily,
              fontSize: 13,
              color: u.defId == 'vanguard_worker'
                  ? StudioColors.amber
                  : StudioColors.cyan,
            ),
          ),
          textDirection: TextDirection.ltr,
        )..layout();
        glyph.paint(canvas, center - Offset(glyph.width / 2, glyph.height / 2));
        glyph.dispose();
      }
      if (name != null) {
        final label = TextPainter(
          text: TextSpan(
            text: name,
            style: TextStyle(
              color: u.isSelected ? StudioColors.teal : Colors.white,
              fontSize: 11,
              fontWeight: FontWeight.w600,
            ),
          ),
          textDirection: TextDirection.ltr,
        )..layout();
        final origin = p + Offset(-label.width / 2, 18);
        canvas.drawRRect(
          RRect.fromRectAndRadius(
            (origin & label.size).inflate(3),
            const Radius.circular(4),
          ),
          Paint()..color = const Color(0xDD09090B),
        );
        label.paint(canvas, origin);
        label.dispose();
      }
      if (!showHealth) continue;
      final height = name != null && selectedName == null
          ? .115
          : u.defId.contains('commander')
          ? .058
          : .039;
      final lift = (scale * height).clamp(14.0, 110.0);
      final barW = name != null ? 52.0 : (scale * .042).clamp(22.0, 40.0);
      final barH = u.isSelected ? 4.0 : 3.0;
      final ratio = (u.hp / u.maxHp).clamp(0.0, 1.0);
      final bg = Rect.fromLTWH(p.dx - barW / 2, p.dy - lift, barW, barH);
      canvas.drawRRect(
        RRect.fromRectAndRadius(bg.inflate(1.5), const Radius.circular(2)),
        Paint()..color = const Color(0xED080F16),
      );
      final fillColor = ratio > 0.5
          ? StudioColors.emerald
          : (ratio > 0.25 ? StudioColors.amber : StudioColors.crimson);
      canvas.drawRect(
        Rect.fromLTWH(bg.left, bg.top, barW * ratio, barH),
        Paint()..color = fillColor,
      );
    }

    // 4. Order ping confirmation ring
    final ping = orderPing;
    if (ping != null) {
      final alpha = ping.opacityAt(DateTime.now());
      if (alpha > 0.02) {
        final p = _toPx(ping.x, ping.y, size);
        final radius = 6.0 + (1.0 - alpha) * 18.0;
        canvas.drawCircle(
          p,
          radius,
          Paint()
            ..style = PaintingStyle.stroke
            ..strokeWidth = 2.0
            ..color = StudioColors.emerald.withValues(alpha: alpha),
        );
      }
    }
    final tooltip = hovered;
    if (tooltip != null) {
      _drawLabel(canvas, tooltip.$1, tooltip.$2, tooltip.$3, viewport: size);
    }
  }

  void _drawZone(
    Canvas canvas,
    Size size,
    double x0,
    double y0,
    double x1,
    double y1,
    String label,
    Color color,
  ) {
    final a = _toPx(x0, y0, size);
    final b = _toPx(x1, y1, size);
    final rect = Rect.fromPoints(a, b);
    canvas.drawRect(rect, Paint()..color = color.withValues(alpha: 0.10));
    canvas.drawRect(
      rect,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.6
        ..color = color.withValues(alpha: 0.8),
    );
    final edge = (rect.shortestSide / 3).clamp(0.0, 14.0);
    final corners = Paint()
      ..color = color
      ..strokeWidth = 3;
    for (final corner in [
      rect.topLeft,
      rect.topRight,
      rect.bottomLeft,
      rect.bottomRight,
    ]) {
      canvas.drawLine(
        corner,
        corner + Offset(corner.dx == rect.left ? edge : -edge, 0),
        corners,
      );
      canvas.drawLine(
        corner,
        corner + Offset(0, corner.dy == rect.top ? edge : -edge),
        corners,
      );
    }
    _drawLabel(canvas, rect.topLeft + const Offset(10, 8), label, color);
  }

  void _drawBeacon(
    Canvas canvas,
    Size size,
    double wx,
    double wy,
    String label,
    Color color,
  ) {
    final p = _toPx(wx, wy, size);
    _drawSymbol(canvas, p, color);
    _drawLabel(canvas, p + const Offset(14, -6), label, color);
  }

  void _drawSymbol(Canvas canvas, Offset p, Color color) {
    canvas.drawCircle(p, 12, Paint()..color = color.withValues(alpha: 0.16));
    canvas.drawCircle(
      p,
      12,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.6
        ..color = color.withValues(alpha: 0.88),
    );
    canvas.drawCircle(p, 3, Paint()..color = color);
  }

  void _drawLabel(Canvas canvas, Offset pos, String text, Color color, {Size? viewport}) {
    if (text.isEmpty) return;
    final tp = TextPainter(
      text: TextSpan(
        text: text,
        style: TextStyle(
          color: color,
          fontSize: 11,
          fontWeight: FontWeight.bold,
          shadows: const [Shadow(color: Colors.black, blurRadius: 3)],
        ),
      ),
      maxLines: 2,
      ellipsis: '…',
      textDirection: TextDirection.ltr,
    )..layout(maxWidth: 200);
    if (viewport != null) {
      final left = pos.dx + tp.width + 36 <= viewport.width
          ? pos.dx + 22
          : pos.dx - tp.width - 22;
      if (viewport.width < tp.width + 32 || viewport.height < tp.height + 32) {
        tp.dispose();
        return;
      }
      pos = Offset(
        left.clamp(16, viewport.width - tp.width - 16),
        (pos.dy - tp.height / 2).clamp(16, viewport.height - tp.height - 16),
      );
    }
    final plate = Rect.fromLTWH(pos.dx - 5, pos.dy - 3, tp.width + 10, tp.height + 6);
    canvas.drawRRect(
      RRect.fromRectAndRadius(plate, const Radius.circular(4)),
      Paint()..color = const Color(0xE0101821),
    );
    tp.paint(canvas, pos);
    tp.dispose();
  }

  @override
  bool shouldRepaint(_TacticalOverlayPainter old) => true;
}
