import 'dart:ui';

/// World coordinate mapping for canonical orthographic space [-1.0, 1.0].
class WorldCoords {
  static const double mapMin = -1.0;
  static const double mapMax = 1.0;

  /// Maps canvas pixel coordinates to world space given canvas size and 2D camera offset.
  static Offset pixelToWorld(Offset pixel, Size canvas, Offset camera) {
    final ndcX = (pixel.dx / canvas.width) * 2.0 - 1.0;
    final ndcY = 1.0 - (pixel.dy / canvas.height) * 2.0;
    return Offset(camera.dx + ndcX, camera.dy + ndcY);
  }

  /// Maps world coordinates to canvas pixel space.
  static Offset worldToPixel(Offset world, Size canvas, Offset camera) {
    final ndcX = world.dx - camera.dx;
    final ndcY = world.dy - camera.dy;
    final px = (ndcX + 1.0) * 0.5 * canvas.width;
    final py = (1.0 - ndcY) * 0.5 * canvas.height;
    return Offset(px, py);
  }
}
