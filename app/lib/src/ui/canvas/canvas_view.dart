import 'dart:async';

import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../../coords.dart';
import '../../data/authoring_models.dart';
import '../../engine/game_engine.dart';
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

  final StudioController controller;

  @override
  State<CanvasView> createState() => _CanvasViewState();
}

class _CanvasViewState extends State<CanvasView> {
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
    _lastRequestedW = c.engine.viewportWidth;
    _lastRequestedH = c.engine.viewportHeight;
  }

  @override
  void dispose() {
    _resizeTimer?.cancel();
    super.dispose();
  }

  /// Schedules a debounced GPU render target resize matching the pane aspect
  /// ratio (capped to 1024x768 with 64px width alignment for fast readback).
  void _scheduleRendererResize(Size paneSize) {
    if (paneSize.width < 64 || paneSize.height < 64) return;
    var w = paneSize.width;
    var h = paneSize.height;
    const maxW = 1024.0;
    const maxH = 768.0;
    if (w > maxW || h > maxH) {
      final scale = (maxW / w) < (maxH / h) ? (maxW / w) : (maxH / h);
      w *= scale;
      h *= scale;
    }
    final targetW = ((w / 64.0).round() * 64).clamp(320, 1024);
    final targetH = ((h / 8.0).round() * 8).clamp(240, 768);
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

  /// Middle-drag anchor, so the map tracks the cursor 1:1.
  Offset? _panAnchor;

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

  double _worldX(double localX) => WorldCoords.pixelToWorld(
    Offset(localX, 0),
    _canvasSize,
    Offset(c.camX, c.camY),
    c.camHalfExtent,
  ).dx;

  double _worldY(double localY) => WorldCoords.pixelToWorld(
    Offset(0, localY),
    _canvasSize,
    Offset(c.camX, c.camY),
    c.camHalfExtent,
  ).dy;

  Future<void> _onPointerDown(PointerDownEvent e) async {
    final x = _worldX(e.localPosition.dx);
    final y = _worldY(e.localPosition.dy);

    // Placement mode takes the whole left button, so it cannot be confused with
    // selection or painting. Validity comes from the engine, never from a
    // guess made here, so the ghost and the committed result cannot disagree.
    if (c.isPlacingStructure) {
      await c.commitPlacement(x, y);
      return;
    }

    // An armed attack-move consumes this click, whatever tool is active.
    if (c.armedAttackMove) {
      c.disarmAttackMove();
      await c.commandAttackMove(x, y);
      return;
    }

    // Middle button always pans, in every tool, so navigation never depends on
    // which tool happens to be active.
    if (e.buttons == kMiddleMouseButton ||
        (e.buttons == kPrimaryMouseButton && _spaceIsDown)) {
      c.panningCamera = true;
      c.panAnchor = e.localPosition;
      setState(() => _panAnchor = e.localPosition);
      return;
    }

    if (e.buttons == kSecondaryMouseButton) {
      await c.moveSelected(x, y);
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
      final anchor = _panAnchor ?? e.localPosition;
      final anchorWorld = Offset(_worldX(anchor.dx), _worldY(anchor.dy));
      final cursorWorld = Offset(
        _worldX(e.localPosition.dx),
        _worldY(e.localPosition.dy),
      );
      await c.panCamera(anchorWorld.dx - cursorWorld.dx, anchorWorld.dy - cursorWorld.dy);
      return;
    }

    if (c.isPlacingStructure && e.buttons == 0) {
      setState(() => _placementPointer = e.localPosition);
      await c.updatePlacementPreview(
        _worldX(e.localPosition.dx),
        _worldY(e.localPosition.dy),
      );
      return;
    }
    if (c.activeTool == EditorTool.select && _dragStart != null) {
      setState(() => _dragEnd = e.localPosition);
      return;
    }
    // Terrain brushes paint continuously while the button is held.
    if (e.buttons != kPrimaryMouseButton) return;
    final x = _worldX(e.localPosition.dx);
    final y = _worldY(e.localPosition.dy);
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

  /// Whether space is currently held.
  ///
  /// Tracked from real key events rather than read once on pointer-down, because
  /// the cursor has to change *while* space is held. Without the grab cursor the
  /// shortcut is invisible: nothing on screen says the left button will pan
  /// instead of select.
  bool _spaceHeld = false;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    // Kept in step with the hardware state for the cursor only. The pan itself
    // reads the hardware state at pointer-down, so it does not depend on this
    // staying accurate.
    final held = _spaceIsDown;
    if (held != _spaceHeld) _spaceHeld = held;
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

  /// Wheel zooms toward the cursor, so the point being inspected stays put.
  ///
  /// Each notch is a fixed ratio rather than a fixed step, so zoom feels the
  /// same whether the multiplier is 0.9 or 1.1.
  void _onWheel(PointerSignalEvent e) {
    if (e is! PointerScrollEvent) return;
    final factor = e.scrollDelta.dy > 0 ? 0.88 : 1.14;
    final p = e.localPosition;
    c.zoomCamera(factor, _worldX(p.dx), _worldY(p.dy));
  }

  /// Double-click selects every unit sharing the clicked unit's type.
  ///
  /// Sampled from the release position with a time window, because a synthetic
  /// double-click cannot be told apart from two slow clicks without one.
  Future<void> _maybeSelectSameType(PointerUpEvent e) async {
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

    if (isDouble && c.activeTool == EditorTool.select) {
      await c.selectSameTypeAt(_worldX(e.localPosition.dx), _worldY(e.localPosition.dy));
    }
  }

  Future<void> _onPointerUp(PointerUpEvent e) async {
    if (c.panningCamera) {
      c.panningCamera = false;
      c.panAnchor = null;
      setState(() => _panAnchor = null);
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

    await _maybeSelectSameType(e);

    final ax = _worldX(start.dx);
    final ay = _worldY(start.dy);
    final additive = _shiftHeld || _ctrlHeld;
    final removing = _ctrlHeld && !_shiftHeld;

    if (wasClick) {
      if (removing) {
        await c.selectRemoveAt(ax, ay);
      } else if (additive) {
        await c.selectAddAt(ax, ay);
      } else {
        await c.selectAt(ax, ay);
      }
    } else if (additive) {
      await c.selectAddArea(ax, ay, _worldX(end.dx), _worldY(end.dy));
    } else {
      await c.selectArea(Offset2D(ax, ay), Offset2D(_worldX(end.dx), _worldY(end.dy)));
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
        _scheduleRendererResize(liveSize);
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
    const margin = 22.0;
    double dx = 0;
    double dy = 0;
    if (localPos.dx <= margin) {
      dx = -1;
    } else if (localPos.dx >= size.width - margin) {
      dx = 1;
    }
    if (localPos.dy <= margin) {
      dy = 1; // world +Y is north / top of screen
    } else if (localPos.dy >= size.height - margin) {
      dy = -1;
    }
    c.edgePanDir = Offset(dx, dy);
  }

  /// Renders the responsive WGPU battlefield, tactical overlays, and selection box.
  Widget _buildViewport(BuildContext context, Size liveSize) {
    return ListenableBuilder(
      listenable: c.frame,
      builder: (context, _) {
        return ListenableBuilder(
          listenable: c,
          builder: (context, _) {
            return MouseRegion(
              onHover: (e) => _updateEdgePan(e.localPosition, liveSize),
              onExit: (_) => c.edgePanDir = Offset.zero,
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
                          child: ClipRect(
                            child: CustomPaint(
                              size: liveSize,
                              painter: _TacticalOverlayPainter(
                                units: c.units,
                                buildingNames: {
                                  for (final b in c.buildings)
                                    b.entityBits: b.name.replaceFirst('Vanguard ', ''),
                                },
                                markers: c.isGameMode ? c.missionMarkers : const [],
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
    final image = c.pixelImage;
    if (image == null) {
      return const SizedBox.expand();
    }
    return RawImage(image: image, fit: BoxFit.fill, filterQuality: FilterQuality.medium);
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
    final footprintPx = ((0.08 / controller.camHalfExtent) * (canvasSize.width * 0.5))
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
                left: center.dx - 90,
                top: center.dy + footprintPx + 4,
                width: 180,
                child: Text(
                  reason,
                  textAlign: TextAlign.center,
                  style: const TextStyle(
                    fontSize: 11,
                    color: StudioColors.crimson,
                    fontWeight: FontWeight.bold,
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
  const _TacticalOverlayPainter({
    required this.units,
    required this.buildingNames,
    required this.markers,
    required this.draftObjectives,
    required this.draftTriggers,
    required this.orderPing,
    required this.camX,
    required this.camY,
    required this.camHalfExtent,
  });

  final List<UnitBridge> units;
  final Map<BigInt, String> buildingNames;
  final List<MissionMarker> markers;
  final List<MissionObjectiveDraft> draftObjectives;
  final List<MissionTriggerDraft> draftTriggers;
  final OrderPing? orderPing;
  final double camX;
  final double camY;
  final double camHalfExtent;

  Offset _toPx(double wx, double wy, Size size) =>
      WorldCoords.worldToPixel(Offset(wx, wy), size, Offset(camX, camY), camHalfExtent);

  @override
  void paint(Canvas canvas, Size size) {
    // 1. Live mission objective zones & beacons
    for (final m in markers) {
      if (m.kind == 'hold_zone') {
        _drawZone(canvas, size, m.x0, m.y0, m.x1, m.y1, m.label, StudioColors.teal);
      } else if (m.kind == 'reach' || m.kind == 'escort') {
        _drawBeacon(canvas, size, m.x, m.y, m.label, StudioColors.emerald);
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
        _drawBeacon(
          canvas,
          size,
          trig.x,
          trig.y,
          '${trig.label.isEmpty ? "Wave" : trig.label} (${trig.atSecond.round()}s)',
          StudioColors.crimson,
        );
      }
    }

    // 3. Unit HP bars (shown for selected or damaged combatants)
    for (final u in units) {
      if (u.alliance == 3 || u.alliance == 4 || u.maxHp <= 1) continue;
      final name = buildingNames[u.id];
      final showHealth = u.isSelected || u.hp < u.maxHp;
      if (name == null && !showHealth) continue;
      final p = _toPx(u.x, u.y, size);
      if (p.dx < -20 || p.dx > size.width + 20 || p.dy < -20 || p.dy > size.height + 20) {
        continue;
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
      const barW = 24.0;
      const barH = 3.5;
      final ratio = (u.hp / u.maxHp).clamp(0.0, 1.0);
      final bg = Rect.fromLTWH(p.dx - barW / 2, p.dy - 16, barW, barH);
      canvas.drawRect(bg, Paint()..color = const Color(0xCC09090B));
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
    _drawLabel(canvas, rect.topLeft + const Offset(4, 3), label, color);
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
    _drawLabel(canvas, p + const Offset(14, -6), label, color);
  }

  void _drawLabel(Canvas canvas, Offset pos, String text, Color color) {
    if (text.isEmpty) return;
    final tp = TextPainter(
      text: TextSpan(
        text: text,
        style: TextStyle(
          color: color,
          fontSize: 10,
          fontWeight: FontWeight.bold,
          shadows: const [Shadow(color: Colors.black, blurRadius: 3)],
        ),
      ),
      textDirection: TextDirection.ltr,
    )..layout(maxWidth: 200);
    tp.paint(canvas, pos);
  }

  @override
  bool shouldRepaint(_TacticalOverlayPainter old) => true;
}
