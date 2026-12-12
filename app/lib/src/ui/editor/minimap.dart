import 'dart:typed_data';

import 'package:flutter/material.dart';

import '../../coords.dart';
import '../../rust/bridge.dart/api.dart' show UnitBridge;
import '../../state/studio_controller.dart';
import '../../state/tutorial.dart';
import '../shared.dart';

/// Navigable minimap.
///
/// Always shows the whole map regardless of zoom -- that is the entire reason it
/// can navigate. Left-drag centres the camera on whatever is under the cursor;
/// right-click issues the same order as the battlefield, so the minimap is a control surface and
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
                  visibility: controller.fogOfWarEnabled
                      ? controller.visibilityGrid
                      : Uint8List(0),
                  units: controller.units,
                  alert: controller.lastAlert,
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
    controller.tutorial.observe(TutorialEvent.minimapJump);
  }

  void _orderTo(Offset local, Size box) {
    final world = WorldCoords.mapToWorld(local, box);
    controller.moveSelected(world.dx, world.dy);
  }
}

class _MinimapPainter extends CustomPainter {
  _MinimapPainter({
    required this.grid,
    required this.appearance,
    required this.visibility,
    required this.units,
    required this.alert,
    required this.camX,
    required this.camY,
    required this.camHalfExtent,
  });

  final List<bool> grid;

  /// Per-cell RGB from the engine. See [StudioController.mapAppearance].
  final List<({int r, int g, int b})> appearance;

  /// Per-cell Fog of War visibility (`0` shroud, `1` explored, `2` active).
  final Uint8List visibility;
  final List<UnitBridge> units;
  final ({double x, double y})? alert;
  final double camX;
  final double camY;
  final double camHalfExtent;

  /// Dot radius in minimap pixels. Chosen so 200px / 20 cells = 10px per cell
  /// still leaves room for a readable dot with a one-pixel outline.
  static const double _dotRadius = 2.2;

  @override
  void paint(Canvas canvas, Size size) {
    final cellWidth = size.width / MapGrid.size;
    final cellHeight = size.height / MapGrid.size;
    final paint = Paint()..style = PaintingStyle.fill;

    final hasFog = visibility.length == MapGrid.size * MapGrid.size;

    for (var x = 0; x < MapGrid.size; x++) {
      for (var row = 0; row < MapGrid.size; row++) {
        // Grid row zero is south. Canvas row zero is north.
        final y = MapGrid.size - 1 - row;
        final index = MapGrid.indexOf(x, y);
        final vis = hasFog ? visibility[index] : 2;
        if (vis == 0) {
          paint.color = const Color(0xFF0A0D14);
        } else if (index < appearance.length) {
          final c = appearance[index];
          if (vis == 1) {
            paint.color = Color.fromARGB(
              255,
              (c.r * 0.40).round(),
              (c.g * 0.43).round(),
              (c.b * 0.50).round(),
            );
          } else {
            paint.color = Color.fromARGB(255, c.r, c.g, c.b);
          }
        } else {
          paint.color = const Color(0xFF3A3F46);
        }
        // +0.5 closes the hairline gaps a fractional cell would otherwise leave.
        canvas.drawRect(
          Rect.fromLTWH(
            x * cellWidth,
            row * cellHeight,
            cellWidth + 0.5,
            cellHeight + 0.5,
          ),
          paint,
        );
      }
    }

    // Unit dots, coloured by alliance so territory reads at a glance.
    // Under Fog of War, hide unseen enemy mobile units outside active sight.
    for (final unit in units) {
      if (hasFog && (unit.alliance == 1 || unit.alliance == 2)) {
        final gx = (((unit.x + 1.0) * 0.5) * MapGrid.size).floor().clamp(
          0,
          MapGrid.size - 1,
        );
        final gy = (((unit.y + 1.0) * 0.5) * MapGrid.size).floor().clamp(
          0,
          MapGrid.size - 1,
        );
        final vis = visibility[MapGrid.indexOf(gx, gy)];
        final requiredVis = unit.speed > 0.0 ? 2 : 1;
        if (vis < requiredVis) continue;
      }
      final p = WorldCoords.worldToMap(Offset(unit.x, unit.y), size);
      paint.color = _factionColor(unit.alliance, unit.isSelected);
      canvas.drawCircle(p, _dotRadius, paint);
    }

    // Latest battlefield alert indicator ring.
    if (alert != null) {
      final ap = WorldCoords.worldToMap(Offset(alert!.x, alert!.y), size);
      canvas.drawCircle(
        ap,
        6.0,
        Paint()
          ..style = PaintingStyle.stroke
          ..strokeWidth = 1.6
          ..color = const Color(0xFFF87171),
      );
    }

    // Camera rectangle: the visible world extent, in minimap space.
    // Project the same tilted ground plane used for battlefield clicks.
    Offset corner(Offset pixel) => WorldCoords.worldToMap(
      WorldCoords.pixelToWorld(pixel, size, Offset(camX, camY), camHalfExtent),
      size,
    );
    final topLeft = corner(Offset.zero);
    final bottomRight = corner(size.bottomRight(Offset.zero));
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
      old.units != units ||
      old.appearance != appearance ||
      old.visibility != visibility ||
      old.alert != alert ||
      old.grid != grid;
}
