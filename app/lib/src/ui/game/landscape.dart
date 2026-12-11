import 'dart:math' as math;

import 'package:flutter/material.dart';

/// Decorative regional skyline. Seeded so the ridges stay still on rebuild.
class MissionLandscape extends CustomPainter {
  const MissionLandscape(this.theme, this.index);

  final String theme;
  final int index;

  @override
  void paint(Canvas canvas, Size size) {
    final sky = switch (theme) {
      'badlands' => const Color(0xffed9555),
      'swamp' => const Color(0xff82ca95),
      'obsidian' => const Color(0xffb298eb),
      'frost' => const Color(0xff9aceff),
      'ashlands' => const Color(0xffec7263),
      _ => const Color(0xff61bfc5),
    };
    const ink = Color(0xff091620);
    final bounds = Offset.zero & size;
    final w = size.width;
    final h = size.height;
    final random = math.Random(index + 17);
    final paint = Paint();
    canvas.drawRect(
      bounds,
      paint
        ..shader = LinearGradient(
          begin: Alignment.topCenter,
          end: Alignment.bottomCenter,
          colors: [Color.lerp(ink, sky, .32)!, sky, const Color(0xffffd697)],
          stops: const [0, .55, .82],
        ).createShader(bounds),
    );
    paint.shader = null;
    final sun = Offset(w * .73, h * .45);
    canvas.drawCircle(sun, h * .27, paint..color = const Color(0xffffe7b4));
    for (final r in [.32, .38]) {
      canvas.drawCircle(
        sun,
        h * r,
        Paint()
          ..style = PaintingStyle.stroke
          ..color = Colors.white30,
      );
    }
    for (var i = 0; i < 36; i++) {
      final p = Offset(w * random.nextDouble(), h * random.nextDouble() * .6);
      canvas.drawLine(
        p,
        p + Offset(random.nextDouble() * 65, 0),
        paint..color = Colors.white24,
      );
    }
    for (var layer = 0; layer < 4; layer++) {
      final ridge = Path()..moveTo(0, h);
      final shade = Color.lerp(sky, ink, .39 + layer * .2)!;
      for (var x = 0.0; x < w + 7; x += 7) {
        final t = x / w;
        final peak =
            math.sin(t * 19 + layer * 2 + index) * .095 + math.sin(t * 39 + index) * .046;
        final y =
            h *
            (.41 +
                layer * .145 +
                peak +
                random.nextDouble() * .06 +
                .16 * math.exp(-math.pow((t - .71) * 10, 2)));
        ridge.lineTo(x, y);
        if (layer >= 2 && theme != 'badlands' && theme != 'ashlands') {
          final tip = y - random.nextDouble() * h * .19;
          ridge
            ..lineTo(x + 3, tip)
            ..lineTo(x + 6, y + 2);
        }
      }
      canvas.drawPath(
        ridge
          ..lineTo(w, h)
          ..close(),
        paint..color = shade,
      );
    }
    // Relay station on the near ridge.
    canvas.save();
    canvas.translate(w * .88, h * .84);
    canvas.scale(h / 160);
    paint.color = ink;
    canvas.drawRect(const Rect.fromLTRB(-32, -18, 35, 27), paint);
    canvas.drawRect(const Rect.fromLTRB(-14, -28, 24, 0), paint);
    for (final x in [-8.0, 12.0]) {
      final top = x < 0 ? -96.0 : -65.0;
      canvas.drawPath(
        Path()
          ..moveTo(x - 5, -25)
          ..lineTo(x, top)
          ..lineTo(x + 5, -25)
          ..close(),
        paint,
      );
      canvas.drawRect(Rect.fromLTWH(x - 6, top + 19, 12, 3), paint);
      canvas.drawCircle(Offset(x, top), 1.8, Paint()..color = const Color(0xffff8764));
    }
    for (var i = 0; i < 5; i++) {
      canvas.drawRect(
        Rect.fromLTWH(-22 + i * 10, -12, 5, 2),
        Paint()..color = const Color(0xffffca76),
      );
    }
    canvas.restore();
    canvas.drawRect(
      bounds,
      Paint()
        ..shader = const LinearGradient(
          colors: [ink, Color(0xda091620), Color(0x00091620)],
          stops: [0, .32, .78],
        ).createShader(bounds),
    );
  }

  @override
  bool shouldRepaint(MissionLandscape oldDelegate) =>
      theme != oldDelegate.theme || index != oldDelegate.index;
}
