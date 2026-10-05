import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../../coords.dart';
import '../../engine/game_engine.dart';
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
  @override
  void initState() {
    super.initState();
  }

  @override
  void dispose() {
    super.dispose();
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

  Size get _canvasSize =>
      Size(GameEngine.canvasWidth.toDouble(), GameEngine.canvasHeight.toDouble());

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
      case EditorTool.spawnPlayer:
        await c.spawnUnit(x, y, 0);
      case EditorTool.spawnEnemy:
        await c.spawnUnit(x, y, 1);
      case EditorTool.spawnResource:
        await c.spawnUnit(x, y, 3);
      case EditorTool.spawnAether:
        await c.spawnUnit(x, y, 4);
      case EditorTool.paintObstacle:
        await c.paintObstacle(x, y, true);
        c.log('Painted obstacle at (${x.toStringAsFixed(2)}, ${y.toStringAsFixed(2)})');
      case EditorTool.eraseObstacle:
        await c.paintObstacle(x, y, false);
        c.log('Cleared obstacle at (${x.toStringAsFixed(2)}, ${y.toStringAsFixed(2)})');
      case EditorTool.raiseElevation:
        await c.paintElevation(x, y, c.brushStrength);
      case EditorTool.lowerElevation:
        await c.paintElevation(x, y, -c.brushStrength);
      case EditorTool.paintWater:
        await c.paintWater(x, y, c.brushRadius, true);
      case EditorTool.eraseWater:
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
  bool get _spaceIsDown => HardwareKeyboard.instance.logicalKeysPressed
      .contains(LogicalKeyboardKey.space);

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
    return ListenableBuilder(
      listenable: c.frame,
      builder: (context, _) {
        return ListenableBuilder(
          listenable: c,
          builder: (context, _) {
            return MouseRegion(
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
                child: Stack(
                  children: [
                    // Hard clip. At high zoom the painter places cells far
                    // outside the canvas box, and CustomPaint does not clip, so
                    // the battlefield bled across the panels and toolbar and
                    // hid them. Zoom is what exposed it.
                    ClipRect(
                      child: Container(
                        width: _canvasSize.width,
                        height: _canvasSize.height,
                        decoration: BoxDecoration(
                          color: Colors.black,
                          border: Border.all(color: StudioColors.border, width: 2),
                          boxShadow: const [
                            BoxShadow(
                              color: Color(0x80000000),
                              blurRadius: 10,
                              offset: Offset(0, 4),
                            ),
                          ],
                        ),
                        child: _surface(),
                      ),
                    ),
                    if (c.isPlacingStructure && _placementPointer != null)
                      _PlacementGhost(controller: c, center: _placementPointer!),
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
            );
          },
        );
      },
    );
  }

  /// The battlefield surface: a frame from the Rust renderer, and nothing else.
  ///
  /// The `CustomPaint`/`RtsCanvasPainter` branch that used to live here is gone.
  /// It was a second renderer -- its own terrain palette, its own elevation
  /// projection, its own idea of what a unit looks like -- and it meant the web
  /// build never showed the GPU art pass at all. One renderer now, on both targets.
  ///
  /// Shows nothing until the first frame arrives rather than falling back to a
  /// second renderer: a brief blank is honest, a silently different picture is not.
  Widget _surface() {
    final image = c.pixelImage;
    if (image == null) {
      return SizedBox(
        width: GameEngine.canvasWidth.toDouble(),
        height: GameEngine.canvasHeight.toDouble(),
      );
    }
    return RawImage(image: image, filterQuality: FilterQuality.none);
  }
}

/// Preview of where a pending structure would land.
///
/// Green when the engine says the footprint is legal, red when not, with the
/// engine's own reason underneath. The colour is driven by [placementAllowed]
/// rather than recomputed here, so the preview can never claim a build is legal
/// that the engine will then refuse.
class _PlacementGhost extends StatelessWidget {
  const _PlacementGhost({required this.controller, required this.center});

  final StudioController controller;
  final Offset center;

  @override
  Widget build(BuildContext context) {
    final allowed = controller.placementAllowed;
    final color = allowed ? StudioColors.emerald : StudioColors.crimson;
    final reason = controller.placementReason;

    return Positioned.fill(
      child: IgnorePointer(
        child: Stack(
          children: [
            Positioned(
              left: center.dx - _footprintPx,
              top: center.dy - _footprintPx,
              width: _footprintPx * 2,
              height: _footprintPx * 2,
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
                top: center.dy + _footprintPx + 4,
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

  /// Half the footprint in canvas pixels. Matches the largest structure radius
  /// (0.18 world units) at the canvas scale, so the ghost is never smaller than
  /// the thing it previews.
  static const double _footprintPx = 22;
}
