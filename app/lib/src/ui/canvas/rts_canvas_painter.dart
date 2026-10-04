import 'package:flutter/material.dart';

import '../../coords.dart';
import '../../state/studio_controller.dart';
import '../../rust/bridge.dart/api.dart';

/// 2D battlefield painter.
///
/// Reads the same row-major grid and elevation arrays the engine produces (see
/// `MapGrid` in `coords.dart`). This is the only renderer on web, where the
/// WGPU pixel-readback path is not used.
class RtsCanvasPainter extends CustomPainter {
  RtsCanvasPainter({
    required this.units,
    required this.mapGrid,
    required this.mapElevation,
    required this.camX,
    required this.camY,
    required this.camHalfExtent,
    required this.showSelection,
    this.orderPing,
  });

  final List<UnitBridge> units;
  final List<bool> mapGrid;
  final List<double> mapElevation;
  final double camX;
  final double camY;

  /// Half the visible world extent. The painter scales the world into this
  /// rather than assuming the whole map, which is what makes zoom real.
  final double camHalfExtent;

  /// Selected units get a ring, matching the desktop renderer's `RT_RING`.
  final bool showSelection;

  /// Transient marker confirming a move order was accepted.
  final OrderPing? orderPing;

  @override
  void paint(Canvas canvas, Size size) {
    canvas.drawRect(Offset.zero & size, Paint()..color = const Color(0xFF14191E));
    _paintTerrain(canvas, size);
    for (final unit in units) {
      // Elevation has to be passed explicitly: the tilt lifts a point by its
      // height, so a unit on a hill drawn at z=0 would sit visibly below where the
      // desktop renderer puts it.
      final center = WorldCoords.worldToPixel(
        Offset(unit.x, unit.y),
        size,
        Offset(camX, camY),
        camHalfExtent,
        z: _elevationAt(unit.x, unit.y),
      );
      final color = Color.fromRGBO(
        (unit.colorR * 255).clamp(0, 255).toInt(),
        (unit.colorG * 255).clamp(0, 255).toInt(),
        (unit.colorB * 255).clamp(0, 255).toInt(),
        1.0,
      );
      if (unit.alliance == 3 || unit.alliance == 4) {
        _paintResource(canvas, center, color, unit);
      } else {
        _paintUnit(canvas, center, color, unit);
      }
    }
    final ping = orderPing;
    if (ping != null) _paintOrderPing(canvas, size, ping);
  }

  /// Ground height at a world position, from the same row-major grid the engine
  /// renders. Nearest-cell rather than interpolated, matching the engine's own
  /// `get_elevation_at`.
  double _elevationAt(double wx, double wy) {
    if (mapElevation.isEmpty || mapGrid.isEmpty) return 0.0;
    final cols = _cols;
    final rows = _rows;
    final c = (((wx + 1.0) / 2.0) * cols).floor().clamp(0, cols - 1);
    final r = (((1.0 - wy) / 2.0) * rows).floor().clamp(0, rows - 1);
    final idx = r * cols + c;
    return idx < mapElevation.length ? mapElevation[idx] : 0.0;
  }

  int get _cols => _isqrt(mapGrid.length);
  int get _rows => _isqrt(mapElevation.length);

  /// Integer square root, for deriving grid dimensions from a flat cell count.
  static int _isqrt(int n) {
    var x = n;
    var y = 1;
    while (y * y <= x) {
      y++;
    }
    return y - 1;
  }

  /// Concentric rings at the order destination, fading out.
  void _paintOrderPing(Canvas canvas, Size size, OrderPing ping) {
    final centre = WorldCoords.worldToPixel(
      Offset(ping.x, ping.y),
      size,
      Offset(camX, camY),
      camHalfExtent,
    );
    final fade = ping.opacityAt(DateTime.now());
    if (fade <= 0) return;

    for (var ring = 0; ring < 3; ring++) {
      final radius = 14.0 + ring * 9.0;
      canvas.drawCircle(
        centre,
        radius,
        Paint()
          ..color = const Color(0xFF00FFCC).withValues(alpha: fade * (0.9 - ring * 0.25))
          ..style = PaintingStyle.stroke
          ..strokeWidth = 2.0,
      );
    }
  }

  void _paintTerrain(Canvas canvas, Size size) {
    final cols = MapGrid.size;
    final rows = MapGrid.size;
    for (var r = 0; r < rows; r++) {
      for (var c = 0; c < cols; c++) {
        final idx = MapGrid.indexOf(c, r);
        final walkable = idx < mapGrid.length ? mapGrid[idx] : true;
        final elev = idx < mapElevation.length ? mapElevation[idx] : 0.0;

        final topLeft = WorldCoords.worldToPixel(
          Offset((c / cols) * 2.0 - 1.0, 1.0 - (r / rows) * 2.0),
          size,
          Offset(camX, camY),
          camHalfExtent,
          z: elev,
        );
        final bottomRight = WorldCoords.worldToPixel(
          Offset(((c + 1) / cols) * 2.0 - 1.0, 1.0 - ((r + 1) / rows) * 2.0),
          size,
          Offset(camX, camY),
          camHalfExtent,
          z: elev,
        );
        final tile = Rect.fromPoints(topLeft, bottomRight);

        canvas.drawRect(tile, Paint()..color = _terrainColor(walkable, elev));
        canvas.drawRect(
          tile,
          Paint()
            ..color = const Color(0x1AFFFFFF)
            ..style = PaintingStyle.stroke
            ..strokeWidth = 0.5,
        );
      }
    }
  }

  static Color _terrainColor(bool walkable, double elev) {
    if (!walkable) return const Color(0xFF374151);
    if (elev > 0.05) {
      final i = (elev * 35).clamp(0, 90).toInt();
      return Color.fromARGB(255, 30 + i, 65 + i, 40 + i);
    }
    return const Color(0xFF1C2B21);
  }

  void _paintResource(Canvas canvas, Offset center, Color color, UnitBridge unit) {
    const radius = 11.0;
    final path = Path()
      ..moveTo(center.dx, center.dy - radius)
      ..lineTo(center.dx + radius, center.dy)
      ..lineTo(center.dx, center.dy + radius)
      ..lineTo(center.dx - radius, center.dy)
      ..close();
    canvas.drawPath(path, Paint()..color = color);
    canvas.drawPath(
      path,
      Paint()
        ..color = Colors.white70
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.5,
    );

    final label = unit.resourceType == 1 ? 'GOLD' : 'AETHER';
    final painter = TextPainter(
      text: TextSpan(
        text: label,
        style: const TextStyle(
          color: Colors.white,
          fontSize: 8,
          fontWeight: FontWeight.bold,
        ),
      ),
      textDirection: TextDirection.ltr,
    )..layout();
    painter.paint(canvas, Offset(center.dx - painter.width / 2, center.dy - radius - 11));
  }

  void _paintUnit(Canvas canvas, Offset center, Color color, UnitBridge unit) {
    const radius = 9.0;
    canvas.drawCircle(center, radius, Paint()..color = color);
    canvas.drawCircle(
      center,
      radius,
      Paint()
        ..color = Colors.black54
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.5,
    );

    if (unit.isSelected && showSelection) {
      canvas.drawCircle(
        center,
        radius + 3.5,
        Paint()
          ..color = const Color(0xFF00FFCC)
          ..style = PaintingStyle.stroke
          ..strokeWidth = 2.0,
      );
    }

    const barWidth = 22.0;
    const barHeight = 3.0;
    final top = center.dy - radius - 6;
    canvas.drawRect(
      Rect.fromLTWH(center.dx - barWidth / 2, top, barWidth, barHeight),
      Paint()..color = Colors.black87,
    );
    final ratio = (unit.maxHp > 0 ? unit.hp / unit.maxHp : 1.0).clamp(0.0, 1.0);
    canvas.drawRect(
      Rect.fromLTWH(center.dx - barWidth / 2, top, barWidth * ratio, barHeight),
      Paint()..color = ratio > 0.3 ? const Color(0xFF22C55E) : const Color(0xFFEF4444),
    );
  }

  @override
  bool shouldRepaint(covariant RtsCanvasPainter oldDelegate) => true;
}
