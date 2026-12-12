import 'dart:math' as math;
import 'dart:ui';

/// World coordinate mapping for canonical orthographic space [-1.0, 1.0].
///
/// Every mapping here takes the camera's [halfExtent] rather than assuming the
/// full [-1, 1] range. That is the whole difference between a fixed view and a
/// zoomable one, and deriving the extent in one place is what stops the painter,
/// the minimap and hit-testing from disagreeing about where a unit is.
class WorldCoords {
  static const double mapMin = -1.0;
  static const double mapMax = 1.0;

  /// How far the camera tips away from straight-down, in degrees.
  ///
  /// Mirrors `TILT_DEGREES` in `native/src/coords.rs`; the two are asserted
  /// equal by `native/tests/format_parity.rs`. They must agree, because this
  /// painter is the *only* renderer on web -- if the constants drift, the same
  /// unit sits in two different places depending on which target it is running
  /// on.
  static const double tiltDegrees = 55.0;

  static double get _tiltSin => math.sin(tiltDegrees * math.pi / 180.0);

  static double get _tiltCos => math.cos(tiltDegrees * math.pi / 180.0);

  /// Applies the camera tilt to a world point.
  ///
  /// Mirrors the shear in `Renderer::tilt_matrix`:
  ///
  /// ```text
  /// screen_y = world_y * cos(t) + world_z * sin(t)
  /// ```
  ///
  /// [z] defaults to zero, which is the ground plane -- correct for hit-testing,
  /// wrong for anything standing on a hill.
  static Offset tilt(Offset world, {double z = 0.0}) {
    return Offset(world.dx, world.dy * _tiltCos + z * _tiltSin);
  }

  /// Maps canvas pixel coordinates to world space.
  ///
  /// [halfExtent] is half the visible world width; [camera] is its centre.
  ///
  /// The tilt is inverted assuming ground level (`z = 0`), because a click does
  /// not carry a height. Picking is done by the engine in world space, so the
  /// error this introduces is the same one a flat map would have.
  static Offset pixelToWorld(
    Offset pixel,
    Size canvas,
    Offset camera,
    double halfExtent,
  ) {
    final ndcX = (pixel.dx / canvas.width) * 2.0 - 1.0;
    final ndcY = 1.0 - (pixel.dy / canvas.height) * 2.0;
    // The shear compresses world y by cos(t) inside a square box, so the view
    // spans halfExtent / cos(t) of world y -- the ground receding. Inverting it
    // for hit-testing puts the click back on the ground plane it was aimed at.
    final worldY = ndcY * halfExtent / _tiltCos;
    return Offset(camera.dx + ndcX * halfExtent, camera.dy + worldY);
  }

  /// Maps world coordinates to canvas pixel space.
  ///
  /// [z] is the point's height, which the tilt needs: without it a unit standing
  /// on a hill draws at ground level and the browser view stops matching the
  /// desktop one.
  static Offset worldToPixel(
    Offset world,
    Size canvas,
    Offset camera,
    double halfExtent, {
    double z = 0.0,
  }) {
    final tilted = tilt(world, z: z);
    final ndcX = (tilted.dx - camera.dx) / halfExtent;
    // The camera centre has to be tilted too, or an off-centre view drifts: the
    // round-trip test caught exactly that.
    final ndcY = (tilted.dy - camera.dy * _tiltCos) / halfExtent;
    final px = (ndcX + 1.0) * 0.5 * canvas.width;
    final py = (1.0 - ndcY) * 0.5 * canvas.height;
    return Offset(px, py);
  }

  // Keep in sync with TERRAIN_Z_SCALE in the native renderer.
  static const terrainScale = 0.13;

  static int _cell(double value) =>
      ((value + 1) * MapGrid.size / 2).floor().clamp(0, MapGrid.size - 1);

  static double terrainZ(List<double> heights, double x, double y) =>
      heights.length == MapGrid.cellCount
      ? heights[MapGrid.indexOf(_cell(x), _cell(y))] * terrainScale
      : 0;

  /// Invert the tilted projection at the terrain surface. Scan from the near
  /// edge so a foreground ridge wins when two cells project to the same pixel.
  static Offset terrainPoint(Offset flat, List<double> heights) {
    if (heights.length != MapGrid.cellCount) return flat;
    final x = _cell(flat.dx);
    const step = 2 / MapGrid.size;
    var best = flat.dy;
    var error = double.infinity;
    for (var row = 0; row < MapGrid.size; row++) {
      final z = heights[MapGrid.indexOf(x, row)] * terrainScale;
      final y = flat.dy - z * _tiltSin / _tiltCos;
      final low = -1 + row * step;
      final candidate = y.clamp(low, low + step - 1e-8);
      final delta = (y - candidate).abs();
      if (delta < error) {
        best = candidate;
        error = delta;
        if (delta == 0) break;
      }
    }
    // Leave clicks beyond the map bounds outside for placement validation.
    return Offset(flat.dx, error > step ? flat.dy : best);
  }

  /// Maps world coordinates into a square [size] covering the whole map.
  ///
  /// Used by the minimap, which always shows the entire map regardless of
  /// zoom -- which is the only reason it can navigate.
  static Offset worldToMap(Offset world, Size size) {
    final px = (world.dx - mapMin) / (mapMax - mapMin) * size.width;
    final py = (mapMax - world.dy) / (mapMax - mapMin) * size.height;
    return Offset(px, py);
  }

  /// Inverse of [worldToMap].
  static Offset mapToWorld(Offset pixel, Size size) {
    final wx = pixel.dx / size.width * (mapMax - mapMin) + mapMin;
    final wy = mapMax - pixel.dy / size.height * (mapMax - mapMin);
    return Offset(wx, wy);
  }
}

/// Canonical row-major indexing for the MAP_SIZE x MAP_SIZE navigation grid.
///
/// The Rust engine serializes walkability and elevation in this order
/// (`get_map_grid`, `get_map_elevation`, `save_map`, `save_scene`). Every
/// Dart-side consumer — minimap and 2D canvas painter — must read it the same
/// way or the map is displayed transposed.
class MapGrid {
  const MapGrid._();

  /// Mirrors `MAP_SIZE` in `native/src/game.rs`. Keep the two in step: the
  /// minimap, the editor canvas and the Rust bridge all index the same cells,
  /// and a mismatch transposes or truncates the map rather than failing loudly.
  ///
  /// 64, not 20. At 20 a single cell was a fifth of the map's width, so the
  /// terrain read as large flat colour fields.
  static const int size = 64;
  static const int cellCount = size * size;

  /// Flat index for grid column [x] and row [y].
  static int indexOf(int x, int y) => y * size + x;

  /// Grid column for a flat [index].
  static int colOf(int index) => index % size;

  /// Grid row for a flat [index].
  static int rowOf(int index) => index ~/ size;
}
