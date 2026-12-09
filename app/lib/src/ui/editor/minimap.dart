import 'package:flutter/material.dart';

import '../../coords.dart';
import '../../rust/bridge.dart/api.dart' show UnitBridge;
import '../../state/studio_controller.dart';
import '../shared.dart';

/// Navigable minimap.
///
/// Always shows the whole map regardless of zoom -- that is the entire reason it
/// can navigate. Left-drag centres the camera on whatever is under the cursor;
/// right-click issues an attack-move, so the minimap is a control surface and
/// not just a picture.
///
/// Unit dots and the camera rectangle are painted in world space and mapped
/// through [WorldCoords.worldToMap], the same transform the terrain grid uses,
/// so a dot cannot land on a different cell than the unit it represents.
class Minimap extends StatelessWidget {
  const Minimap({required this.controller, super.key});

  final StudioController controller;

  static const double _size = 200;

  @override
  Widget build(BuildContext context) {
    final grid = controller.mapGrid;
    final appearance = controller.mapAppearance;
    if (grid.isEmpty || appearance.isEmpty) return const SizedBox.shrink();

    return Container(
      margin: const EdgeInsets.symmetric(vertical: 8),
      decoration: BoxDecoration(
        color: Colors.black,
        border: Border.all(color: StudioColors.border),
        borderRadius: BorderRadius.circular(4),
      ),
      child: SizedBox(
        width: _size,
        height: _size,
        child: LayoutBuilder(
          builder: (context, constraints) {
            final box = Size(constraints.maxWidth, constraints.maxHeight);
            return GestureDetector(
              behavior: HitTestBehavior.opaque,
              onTapDown: (d) => _centreOn(d.localPosition, box),
              onSecondaryTapDown: (d) => _orderTo(d.localPosition, box),
              onPanStart: (d) => _centreOn(d.localPosition, box),
              onPanUpdate: (d) => _centreOn(d.localPosition, box),
              child: CustomPaint(
                size: box,
                painter: _MinimapPainter(
                  grid: grid,
                  appearance: appearance,
                  units: controller.units,
                  camX: controller.camX,
                  camY: controller.camY,
                  camHalfExtent: controller.camHalfExtent,
                ),
              ),
            );
          },
        ),
      ),
    );
  }

  void _centreOn(Offset local, Size box) {
    final world = WorldCoords.mapToWorld(local, box);
    controller.focusCamera(world.dx, world.dy);
  }

  void _orderTo(Offset local, Size box) {
    final world = WorldCoords.mapToWorld(local, box);
    controller.commandAttackMove(world.dx, world.dy);
  }
}

class _MinimapPainter extends CustomPainter {
  _MinimapPainter({
    required this.grid,
    required this.appearance,
    required this.units,
    required this.camX,
    required this.camY,
    required this.camHalfExtent,
  });

  final List<bool> grid;

  /// Per-cell RGB from the engine. See [StudioController.mapAppearance].
  final List<({int r, int g, int b})> appearance;
  final List<UnitBridge> units;
  final double camX;
  final double camY;
  final double camHalfExtent;

  /// Dot radius in minimap pixels. Chosen so 200px / 20 cells = 10px per cell
  /// still leaves room for a readable dot with a one-pixel outline.
  static const double _dotRadius = 2.2;

  @override
  void paint(Canvas canvas, Size size) {
    final cell = size.width / MapGrid.size;
    final paint = Paint()..style = PaintingStyle.fill;

    for (var x = 0; x < MapGrid.size; x++) {
      for (var y = 0; y < MapGrid.size; y++) {
        final index = MapGrid.indexOf(x, y);
        // The engine's colour, verbatim.
        //
        // This used to call a local `_colorFor` with four hardcoded elevation
        // bands. Two palettes in two languages do not stay in step, and the
        // symptom is a minimap that disagrees with the battlefield it is
        // navigating -- which is the only thing a minimap is for.
        if (index < appearance.length) {
          final c = appearance[index];
          paint.color = Color.fromARGB(255, c.r, c.g, c.b);
        } else {
          // A gap in the grid is a bug, but drawing a plausible colour would hide
          // it. Neutral grey says "unknown" without pretending.
          paint.color = const Color(0xFF3A3F46);
        }
        // +1 closes the hairline gaps a fractional cell would otherwise leave.
        canvas.drawRect(Rect.fromLTWH(x * cell, y * cell, cell + 0.5, cell + 0.5), paint);
      }
    }

    // Unit dots, coloured by alliance so territory reads at a glance.
    for (final unit in units) {
      final p = WorldCoords.worldToMap(Offset(unit.x, unit.y), size);
      paint.color = _factionColor(unit.alliance, unit.isSelected);
      canvas.drawCircle(p, _dotRadius, paint);
    }

    // Camera rectangle: the visible world extent, in minimap space.
    final h = camHalfExtent;
    final topLeft = WorldCoords.worldToMap(Offset(camX - h, camY + h), size);
    final bottomRight = WorldCoords.worldToMap(Offset(camX + h, camY - h), size);
    final view = Rect.fromPoints(topLeft, bottomRight).intersect(Offset.zero & size);
    if (view.width > 1 && view.height > 1) {
      canvas.drawRect(
        view,
        Paint()
          ..style = PaintingStyle.stroke
          ..strokeWidth = 1.5
          ..color = Colors.white.withValues(alpha: 0.9),
      );
    }
  }

  static Color _factionColor(int alliance, bool selected) {
    final Color base;
    switch (alliance) {
      case 0:
        base = const Color(0xFF34D399);
      case 1:
        base = const Color(0xFFEF4444);
      case 2:
        base = const Color(0xFFA855F7);
      default:
        base = const Color(0xFFFBBF24);
    }
    // Selection is a ring rather than a colour change, so a selected unit is
    // still identifiable as its faction at this size.
    return selected ? Colors.white : base;
  }

  @override
  bool shouldRepaint(_MinimapPainter old) =>
      old.camX != camX ||
      old.camY != camY ||
      old.camHalfExtent != camHalfExtent ||
      old.units.length != units.length ||
      old.grid != grid;
}
