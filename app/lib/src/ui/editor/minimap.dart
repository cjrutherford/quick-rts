import 'dart:typed_data';

import 'package:flutter/material.dart';

import '../../coords.dart';
import '../../data/authoring_models.dart' show MissionMarker;
import '../../rust/bridge.dart/api.dart' show UnitBridge;
import '../../state/liveries.dart';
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
  const Minimap({required this.controller, this.side = 200, super.key});

  final StudioController controller;

  final double side;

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
        width: side,
        height: side,
        child: LayoutBuilder(
          builder: (context, constraints) {
            final box = Size(constraints.maxWidth, constraints.maxHeight);
            return GestureDetector(
              behavior: HitTestBehavior.opaque,
              onTapDown: (d) => _centreOn(d.localPosition, box),
              onSecondaryTapDown: (d) => _orderTo(d.localPosition, box),
              onPanStart: (d) => _centreOn(d.localPosition, box),
              onPanUpdate: (d) => _centreOn(d.localPosition, box),
              child: RepaintBoundary(
                child: CustomPaint(
                  size: box,
                  painter: _MinimapPainter(
                    grid: grid,
                    appearance: appearance,
                    visibility: controller.fogOfWarEnabled
                        ? controller.visibilityGrid
                        : Uint8List(0),
                    units: controller.units,
                    liveries: controller.liveries,
                    markers: controller.pendingMarkers,
                    alert: controller.lastAlert,
                    heights: controller.mapElevation,
                    camX: controller.camX,
                    camY: controller.camY,
                    camHalfExtent: controller.camHalfExtent,
                    canvasSize: controller.canvasSize,
                  ),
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
    required this.liveries,
    required this.markers,
    required this.alert,
    required this.heights,
    required this.camX,
    required this.camY,
    required this.camHalfExtent,
    this.canvasSize = const Size(1, 1),
  }) : _worn = liveries.worn;

  final List<bool> grid;
  final LiveryRack liveries;
  final List<Livery> _worn;

  /// Per-cell RGB from the engine. See [StudioController.mapAppearance].
  final List<({int r, int g, int b})> appearance;

  /// Per-cell Fog of War visibility (`0` shroud, `1` explored, `2` active).
  final Uint8List visibility;
  final List<UnitBridge> units;
  final List<MissionMarker> markers;
  final ({double x, double y})? alert;
  final List<double> heights;
  final double camX;
  final double camY;
  final double camHalfExtent;
  final Size canvasSize;

  /// Dot radius in minimap pixels. Chosen so 200px / 20 cells = 10px per cell
  /// still leaves room for a readable dot with a one-pixel outline.
  static const double _dotRadius = 2.2;

  @override
  void paint(Canvas canvas, Size size) {
    final cellWidth = size.width / MapGrid.size;
    final cellHeight = size.height / MapGrid.size;
    final paint = Paint()
      ..style = PaintingStyle.fill
      ..isAntiAlias = false;

    final hasFog = visibility.length == MapGrid.size * MapGrid.size;

    if (hasFog) {
      canvas.drawRect(Offset.zero & size, paint..color = const Color(0xFF0A0D14));
    }
    final stride = (MapGrid.size / size.width.clamp(96, 192)).ceil();
    for (var x = 0; x < MapGrid.size; x += stride) {
      for (var row = 0; row < MapGrid.size; row += stride) {
        // Grid row zero is south. Canvas row zero is north.
        final y = MapGrid.size - 1 - row;
        final index = MapGrid.indexOf(x, y);
        final vis = hasFog ? visibility[index] : 2;
        if (vis == 0) continue;
        if (index < appearance.length) {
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
            cellWidth * stride + 0.5,
            cellHeight * stride + 0.5,
          ),
          paint,
        );
      }
    }

    // Unit dots, coloured by alliance so territory reads at a glance.
    // Under Fog of War, hide unseen enemy mobile units outside active sight.
    for (final unit in units) {
      if (unit.defId.startsWith('terrain_')) continue;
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
      if (unit.alliance == 4 && unit.resourceRemaining > 0) {
        canvas.drawPath(
          Path()
            ..moveTo(p.dx, p.dy - 5)
            ..relativeLineTo(5, 5)
            ..relativeLineTo(-5, 5)
            ..relativeLineTo(-5, -5)
            ..close(),
          Paint()
            ..color = const Color(0xff66e7ff)
            ..style = PaintingStyle.stroke
            ..strokeWidth = 1.5,
        );
      }
      if (const {
        'swarm_hive',
        'obsidian_obelisk',
        'vanguard_headquarters',
      }.contains(unit.defId)) {
        canvas.drawRect(Rect.fromCenter(center: p, width: 8, height: 8), paint);
        canvas.drawRect(
          Rect.fromCenter(center: p, width: 8, height: 8),
          Paint()
            ..style = PaintingStyle.stroke
            ..color = Colors.white70,
        );
      } else if (unit.defId == 'vanguard_supply_truck') {
        canvas.drawCircle(
          p,
          5,
          Paint()
            ..color = Colors.amber
            ..style = PaintingStyle.stroke
            ..strokeWidth = 2,
        );
      } else {
        canvas.drawCircle(p, _dotRadius, paint);
      }
    }

    // Mission destinations are known even before scouts uncover the terrain.
    final objectiveInk = Paint()..style = PaintingStyle.stroke;
    for (final marker in markers) {
      final outline = Path();
      if (marker.kind == 'hold_zone') {
        outline.addRect(
          Rect.fromPoints(
            WorldCoords.worldToMap(Offset(marker.x0, marker.y0), size),
            WorldCoords.worldToMap(Offset(marker.x1, marker.y1), size),
          ),
        );
      } else {
        final p = WorldCoords.worldToMap(Offset(marker.x, marker.y), size);
        outline.moveTo(p.dx, p.dy - 6);
        outline.relativeLineTo(6, 6);
        outline.relativeLineTo(-6, 6);
        outline.relativeLineTo(-6, -6);
        outline.close();
      }
      canvas.drawPath(
        outline,
        objectiveInk
          ..color = StudioColors.sunken
          ..strokeWidth = 3.5,
      );
      canvas.drawPath(
        outline,
        objectiveInk
          ..color = marker.optional ? StudioColors.teal : StudioColors.amber
          ..strokeWidth = 1.7,
      );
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
    final ground = WorldCoords.terrainPoint(Offset(camX, camY), heights);
    final center = Offset(ground.dx, ground.dy.clamp(-1.0, 1.0));
    Offset corner(Offset pixel) => WorldCoords.worldToMap(
      WorldCoords.pixelToWorld(pixel, canvasSize, center, camHalfExtent),
      size,
    );
    final topLeft = corner(Offset.zero);
    final bottomRight = corner(canvasSize.bottomRight(Offset.zero));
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

  Color _factionColor(int alliance, bool selected) {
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
    return selected ? Colors.white : liveries.colour(alliance, base);
  }

  @override
  bool shouldRepaint(_MinimapPainter old) =>
      old._worn != _worn ||
      old.heights != heights ||
      old.camX != camX ||
      old.camY != camY ||
      old.camHalfExtent != camHalfExtent ||
      old.canvasSize != canvasSize ||
      old.units != units ||
      old.markers != markers ||
      old.appearance != appearance ||
      old.visibility != visibility ||
      old.alert != alert ||
      old.grid != grid;
}
