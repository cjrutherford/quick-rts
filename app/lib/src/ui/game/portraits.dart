import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../../state/radio.dart';

/// Each panel is a 16:9 painting. Crop inside the panel to exclude seam pixels.
class ChapterArt extends StatelessWidget {
  const ChapterArt(this.chapter, {super.key});
  final int chapter;

  @override
  Widget build(BuildContext context) {
    final cell = chapter - 2;
    return ClipRect(
      child: FittedBox(
        fit: BoxFit.cover,
        clipBehavior: Clip.hardEdge,
        child: SizedBox(
          width: 548,
          height: 305,
          child: OverflowBox(
            alignment: Alignment(cell % 3 - 1.0, cell ~/ 3 - 1.0),
            minWidth: 1644,
            maxWidth: 1644,
            minHeight: 915,
            maxHeight: 915,
            child: Transform.scale(
              scale: 1.017,
              alignment: Alignment(cell % 3 - 1.0, cell ~/ 3 - 1.0),
              child: Image.asset('assets/campaign/chapters.webp', fit: BoxFit.fill),
            ),
          ),
        ),
      ),
    );
  }
}

class Portrait extends StatelessWidget {
  const Portrait({
    required this.speaker,
    required this.uniform,
    this.size = 64,
    this.illustrated = false,
    super.key,
  });

  final String speaker;
  final Color uniform;
  final double size;
  final bool illustrated;
  static const _cast = [
    'Commander Vance',
    'Scout Lyric',
    'Chief Rowan',
    'Convoy Lead',
    'Archon Kael',
    'Lieutenant Goose',
  ];

  @override
  Widget build(BuildContext context) {
    if (illustrated && speaker == 'Brood-Seer') {
      return ClipRRect(
        borderRadius: BorderRadius.circular(4),
        child: SizedBox.square(dimension: size, child: const ChapterArt(6)),
      );
    }
    final cell = illustrated ? _cast.indexOf(speaker) : -1;
    final fallback = CustomPaint(
      size: Size.square(size),
      painter: _PortraitPainter(speaker, uniform),
    );
    return ClipRRect(
      borderRadius: BorderRadius.circular(4),
      child: cell < 0
          ? fallback
          : SizedBox.square(
              dimension: size,
              child: OverflowBox(
                minWidth: size * 3,
                maxWidth: size * 3,
                minHeight: size * 2,
                maxHeight: size * 2,
                alignment: Alignment((cell % 3) - 1.0, cell < 3 ? -1 : 1),
                child: Image.asset(
                  'assets/campaign/dispatch.webp',
                  cacheWidth: (size * 3 * MediaQuery.devicePixelRatioOf(context)).round(),
                  fit: BoxFit.fill,
                  filterQuality: FilterQuality.medium,
                ),
              ),
            ),
    );
  }
}

/// The colour a speaker's card is edged with.
Color speakerColour(RadioCall call) => switch (call.speaker) {
  'Archon Kael' => const Color(0xffffb545),
  'Brood-Seer' => const Color(0xffff5a5a),
  'Scout Lyric' => const Color(0xff7ee08a),
  'Chief Rowan' => const Color(0xffffa24d),
  'Convoy Lead' => const Color(0xff9ecbff),
  RadioCall.headquarters => const Color(0xfffbbf24),
  _ => const Color(0xff58d9d1),
};

/// Drawn on a 100 x 100 field, lit from the upper left like the battlefield.
class _PortraitPainter extends CustomPainter {
  const _PortraitPainter(this.speaker, this.uniform);

  final String speaker;
  final Color uniform;

  static Color _dark(Color c, [double by = .45]) => Color.lerp(c, Colors.black, by)!;
  static Color _light(Color c, [double by = .3]) => Color.lerp(c, Colors.white, by)!;

  @override
  void paint(Canvas canvas, Size size) {
    canvas.save();
    canvas.scale(size.width / 100, size.height / 100);
    canvas.clipRect(const Rect.fromLTWH(0, 0, 100, 100));
    switch (speaker) {
      case 'Scout Lyric':
        _lyric(canvas);
      case 'Commander Vance':
        _vance(canvas);
      case 'Chief Rowan':
        _rowan(canvas);
      case 'Archon Kael':
        _kael(canvas);
      case 'Brood-Seer':
        _seer(canvas);
      case 'Convoy Lead':
        _convoy(canvas);
      default:
        _signal(canvas);
    }
    // The set is old and the signal is worse.
    final scan = Paint()..color = const Color(0x16000000);
    for (var y = 0.0; y < 100; y += 4) {
      canvas.drawRect(Rect.fromLTWH(0, y, 100, 1.6), scan);
    }
    canvas.drawRect(
      const Rect.fromLTWH(0, 0, 100, 100),
      Paint()
        ..shader = const RadialGradient(
          colors: [Color(0x00000000), Color(0x8a000000)],
          stops: [.62, 1],
          radius: .8,
        ).createShader(const Rect.fromLTWH(0, 0, 100, 100)),
    );
    canvas.restore();
  }

  static void _backdrop(Canvas canvas, Color top, Color bottom) {
    const all = Rect.fromLTWH(0, 0, 100, 100);
    canvas.drawRect(
      all,
      Paint()
        ..shader = LinearGradient(
          begin: Alignment.topLeft,
          end: Alignment.bottomRight,
          colors: [top, bottom],
        ).createShader(all),
    );
  }

  static void _fill(Canvas canvas, List<double> xy, Color color) {
    final path = Path()..moveTo(xy[0], xy[1]);
    for (var i = 2; i < xy.length; i += 2) {
      path.lineTo(xy[i], xy[i + 1]);
    }
    canvas.drawPath(path..close(), Paint()..color = color);
  }

  static void _lit(Canvas canvas, Path path, Color color) {
    canvas.drawPath(
      path,
      Paint()
        ..shader = LinearGradient(
          begin: Alignment.topLeft,
          end: Alignment.bottomRight,
          colors: [_light(color, .22), color, _dark(color, .5)],
          stops: const [0, .45, 1],
        ).createShader(path.getBounds()),
    );
  }

  static void _stroke(Canvas canvas, Path path, Color color, double width) =>
      canvas.drawPath(
        path,
        Paint()
          ..color = color
          ..style = PaintingStyle.stroke
          ..strokeCap = StrokeCap.round
          ..strokeJoin = StrokeJoin.round
          ..strokeWidth = width,
      );

  static void _line(
    Canvas c,
    double x,
    double y,
    double x2,
    double y2,
    Color color,
    double w,
  ) => _stroke(
    c,
    Path()
      ..moveTo(x, y)
      ..lineTo(x2, y2),
    color,
    w,
  );

  /// Armoured shoulders and collar in the player's colours.
  void _shoulders(Canvas canvas, Color cloth) {
    _lit(
      canvas,
      Path()
        ..moveTo(2, 100)
        ..quadraticBezierTo(4, 78, 30, 73)
        ..lineTo(70, 73)
        ..quadraticBezierTo(96, 78, 98, 100)
        ..close(),
      cloth,
    );
    for (final flip in [1.0, -1.0]) {
      double x(double v) => 50 + (v - 50) * flip;
      _lit(
        canvas,
        Path()
          ..moveTo(x(3), 100)
          ..quadraticBezierTo(x(3), 80, x(22), 76)
          ..lineTo(x(31), 82)
          ..lineTo(x(26), 100)
          ..close(),
        uniform,
      );
    }
  }

  static void _head(Canvas canvas, Color skin, {double jaw = 13}) {
    _fill(canvas, [41, 62, 59, 62, 61, 80, 50, 86, 39, 80], _dark(skin, .4));
    _lit(
      canvas,
      Path()
        ..moveTo(31, 40)
        ..quadraticBezierTo(31, 20, 50, 20)
        ..quadraticBezierTo(69, 20, 69, 40)
        ..lineTo(67, 54)
        ..quadraticBezierTo(64, 66, 50 + jaw * .6, 72)
        ..lineTo(50 - jaw * .6, 72)
        ..quadraticBezierTo(36, 66, 33, 54)
        ..close(),
      skin,
    );
  }

  static void _face(
    Canvas canvas,
    Color skin,
    Color iris,
    Color brow, {
    double mouth = 0,
  }) {
    for (final x in [41.5, 58.5]) {
      canvas.drawOval(
        Rect.fromCenter(center: Offset(x, 45), width: 9, height: 5),
        Paint()..color = const Color(0xfff2efe8),
      );
      canvas.drawCircle(Offset(x, 45), 2.4, Paint()..color = iris);
      canvas.drawCircle(Offset(x, 45), 1.1, Paint()..color = Colors.black);
      final out = x < 50 ? -1 : 1;
      _line(canvas, x + out * 5.5, 39.5, x - out * 4, 40.5, brow, 2.4);
    }
    _stroke(
      canvas,
      Path()
        ..moveTo(51, 45)
        ..lineTo(53.5, 54)
        ..lineTo(49, 55.5),
      _dark(skin, .35),
      1.6,
    );
    _stroke(
      canvas,
      Path()
        ..moveTo(43.5, 62)
        ..quadraticBezierTo(50, 62 + mouth, 56.5, 62),
      const Color(0xff6a2f2c),
      2,
    );
  }

  /// Young, sharp, hooded, always has the headset on.
  void _lyric(Canvas canvas) {
    _backdrop(canvas, const Color(0xff4d7a5c), const Color(0xff12241d));
    const hood = Color(0xff52623f);
    const skin = Color(0xffc98d63);
    _lit(
      canvas,
      Path()
        ..moveTo(18, 88)
        ..quadraticBezierTo(16, 12, 50, 9)
        ..quadraticBezierTo(84, 12, 82, 88)
        ..close(),
      hood,
    );
    _shoulders(canvas, hood);
    _head(canvas, skin, jaw: 10);
    // Copper fringe, swept across.
    _lit(
      canvas,
      Path()
        ..moveTo(29, 50)
        ..quadraticBezierTo(26, 17, 52, 17)
        ..quadraticBezierTo(74, 18, 71, 50)
        ..quadraticBezierTo(69, 34, 58, 30)
        ..quadraticBezierTo(44, 42, 33, 38)
        ..close(),
      const Color(0xffb5502a),
    );
    _face(canvas, skin, const Color(0xff3f9b62), const Color(0xff6e2f18), mouth: 3);
    _line(canvas, 36, 53, 42, 54, uniform, 2.4);
    _line(canvas, 58, 54, 64, 53, uniform, 2.4);
    _lit(
      canvas,
      Path()..addRRect(RRect.fromLTRBR(66, 38, 75, 56, const Radius.circular(4))),
      const Color(0xff3a444c),
    );
    _stroke(
      canvas,
      Path()
        ..moveTo(70, 55)
        ..quadraticBezierTo(69, 66, 58, 66),
      const Color(0xff20282e),
      2.2,
    );
    canvas.drawCircle(
      const Offset(70.5, 43),
      1.8,
      Paint()..color = const Color(0xff7ef0a0),
    );
  }

  /// Grey at the temples, officer's cap, has not slept.
  void _vance(Canvas canvas) {
    _backdrop(canvas, const Color(0xff3f6d86), const Color(0xff0c1a26));
    const skin = Color(0xff8a5a3c);
    const cloth = Color(0xff2a3846);
    _shoulders(canvas, cloth);
    _head(canvas, skin, jaw: 17);
    _fill(canvas, [31, 34, 36, 34, 34, 52, 31, 50], const Color(0xffb9bfc4));
    _fill(canvas, [69, 34, 64, 34, 66, 52, 69, 50], const Color(0xff8b9298));
    _face(canvas, skin, const Color(0xff4a3020), const Color(0xffa9afb4), mouth: -2);
    _line(canvas, 60, 49, 65, 57, _light(skin, .35), 1.4);
    _line(canvas, 37, 50, 44, 51, _dark(skin, .3), 1.3);
    _lit(
      canvas,
      Path()
        ..moveTo(24, 31)
        ..quadraticBezierTo(22, 10, 50, 8)
        ..quadraticBezierTo(78, 10, 76, 31)
        ..close(),
      cloth,
    );
    _fill(canvas, [26, 27, 74, 27, 73, 33, 27, 33], uniform);
    _fill(canvas, [27, 33, 73, 33, 66, 38.5, 34, 38.5], const Color(0xff0d141a));
    _fill(canvas, [50, 12, 55, 18, 50, 25, 45, 18], const Color(0xffffd36a));
    _fill(canvas, [38, 78, 50, 88, 62, 78, 58, 100, 42, 100], const Color(0xff16202a));
    for (final y in [90.0, 96.0]) {
      canvas.drawCircle(Offset(50, y), 1.6, Paint()..color = const Color(0xffffd36a));
    }
  }

  /// Welding goggles up, beard, soot.
  void _rowan(Canvas canvas) {
    _backdrop(canvas, const Color(0xffa3602c), const Color(0xff23130c));
    const skin = Color(0xffd9a07c);
    const beard = Color(0xff7d3c1c);
    _shoulders(canvas, const Color(0xff6a5638));
    _head(canvas, skin, jaw: 18);
    _face(canvas, skin, const Color(0xff4a6f8a), beard, mouth: 2);
    _lit(
      canvas,
      Path()
        ..moveTo(31, 46)
        ..lineTo(35, 57)
        ..quadraticBezierTo(42, 55, 50, 58)
        ..quadraticBezierTo(58, 55, 65, 57)
        ..lineTo(69, 46)
        ..quadraticBezierTo(73, 72, 60, 82)
        ..lineTo(50, 88)
        ..lineTo(40, 82)
        ..quadraticBezierTo(27, 72, 31, 46)
        ..close(),
      beard,
    );
    _stroke(
      canvas,
      Path()
        ..moveTo(44, 64)
        ..quadraticBezierTo(50, 67, 56, 64),
      const Color(0xff3a1610),
      2.4,
    );
    _lit(
      canvas,
      Path()
        ..moveTo(27, 36)
        ..quadraticBezierTo(24, 10, 50, 9)
        ..quadraticBezierTo(76, 10, 73, 36)
        ..quadraticBezierTo(50, 28, 27, 36)
        ..close(),
      const Color(0xffe8b23a),
    );
    _line(canvas, 50, 10, 50, 28, const Color(0xffb17f1c), 3);
    for (final x in [40.0, 60.0]) {
      canvas.drawCircle(Offset(x, 29), 8.5, Paint()..color = const Color(0xff2b2622));
      canvas.drawCircle(
        Offset(x, 29),
        5.8,
        Paint()
          ..shader = const LinearGradient(
            begin: Alignment.topLeft,
            end: Alignment.bottomRight,
            colors: [Color(0xffb7f2ff), Color(0xff1c5668)],
          ).createShader(Rect.fromCircle(center: Offset(x, 29), radius: 6)),
      );
    }
    _line(canvas, 60, 51, 66, 49, const Color(0x99332a24), 3);
  }

  /// A face cut from crystal, wearing the crown it came to collect.
  void _kael(Canvas canvas) {
    _backdrop(canvas, const Color(0xff4a2f6e), const Color(0xff120a20));
    const gold = Color(0xffffb545);
    const stone = Color(0xff57467a);
    _fill(canvas, [
      4,
      100,
      18,
      70,
      38,
      78,
      50,
      92,
      62,
      78,
      82,
      70,
      96,
      100,
    ], const Color(0xff2a1e42));
    _fill(canvas, [4, 100, 18, 62, 32, 78, 26, 100], stone);
    _fill(canvas, [96, 100, 82, 62, 68, 78, 74, 100], _dark(stone));
    for (final (x, top) in [
      (30.0, 14.0),
      (40.0, 5.0),
      (50.0, 0.0),
      (60.0, 5.0),
      (70.0, 14.0),
    ]) {
      _fill(canvas, [x - 5, 32, x, top, x, 32], _light(gold, .35));
      _fill(canvas, [x, 32, x, top, x + 5, 32], _dark(gold, .35));
    }
    _fill(canvas, [30, 30, 50, 24, 50, 84, 38, 70, 30, 50], _light(stone, .2));
    _fill(canvas, [70, 30, 50, 24, 50, 84, 62, 70, 70, 50], _dark(stone, .3));
    _fill(canvas, [30, 30, 50, 24, 50, 42], _light(stone, .42));
    _fill(canvas, [38, 70, 50, 58, 50, 84], stone);
    _fill(canvas, [62, 70, 50, 58, 50, 84], _dark(stone, .5));
    _fill(canvas, [35, 44, 47, 49, 46, 52, 37, 49], gold);
    _fill(canvas, [65, 44, 53, 49, 54, 52, 63, 49], gold);
    canvas.drawCircle(
      const Offset(50, 47),
      22,
      Paint()
        ..color = gold.withValues(alpha: .16)
        ..maskFilter = const MaskFilter.blur(BlurStyle.normal, 8),
    );
    _line(canvas, 45, 69, 55, 69, const Color(0xff1a1028), 1.8);
    _line(canvas, 50, 26, 50, 36, gold, 1.8);
  }

  /// Many-eyed, crested, and sorry about none of it.
  void _seer(Canvas canvas) {
    _backdrop(canvas, const Color(0xff6b1f28), const Color(0xff170709));
    const hide = Color(0xff7c2e35);
    const bone = Color(0xffdccba6);
    for (final flip in [1.0, -1.0]) {
      double x(double v) => 50 + (v - 50) * flip;
      for (final (sx, sy, tx, ty) in [
        (34.0, 34.0, 6.0, 8.0),
        (32.0, 46.0, 2.0, 36.0),
        (40.0, 26.0, 26.0, 0.0),
      ]) {
        _fill(canvas, [
          x(sx),
          sy - 5,
          x(tx),
          ty,
          x(sx + 1),
          sy + 6,
        ], flip > 0 ? bone : _dark(bone, .4));
      }
    }
    _lit(
      canvas,
      Path()
        ..moveTo(8, 100)
        ..quadraticBezierTo(20, 72, 50, 74)
        ..quadraticBezierTo(80, 72, 92, 100)
        ..close(),
      const Color(0xff4d1c22),
    );
    _lit(
      canvas,
      Path()
        ..moveTo(50, 14)
        ..quadraticBezierTo(76, 18, 72, 46)
        ..quadraticBezierTo(68, 64, 56, 84)
        ..lineTo(50, 78)
        ..lineTo(44, 84)
        ..quadraticBezierTo(32, 64, 28, 46)
        ..quadraticBezierTo(24, 18, 50, 14)
        ..close(),
      hide,
    );
    for (var i = 0; i < 4; i++) {
      _stroke(
        canvas,
        Path()
          ..moveTo(40 - i * 1.0, 18.0 + i * 5)
          ..quadraticBezierTo(50, 23.0 + i * 5, 60 + i * 1.0, 18.0 + i * 5),
        _dark(hide, .35),
        1.6,
      );
    }
    for (final (x, y, r) in [
      (39.0, 47.0, 5.0),
      (61.0, 47.0, 5.0),
      (34.5, 38.0, 2.6),
      (65.5, 38.0, 2.6),
      (45.0, 56.0, 2.4),
      (55.0, 56.0, 2.4),
    ]) {
      canvas.drawCircle(
        Offset(x, y),
        r * 1.9,
        Paint()
          ..color = const Color(0x66ff7a1a)
          ..maskFilter = const MaskFilter.blur(BlurStyle.normal, 3),
      );
      canvas.drawCircle(Offset(x, y), r, Paint()..color = const Color(0xffffc23d));
      canvas.drawOval(
        Rect.fromCenter(center: Offset(x, y), width: r * .5, height: r * 1.6),
        Paint()..color = const Color(0xff2a0508),
      );
    }
    _fill(canvas, [43, 68, 49, 66, 46, 84], bone);
    _fill(canvas, [57, 68, 51, 66, 54, 84], _dark(bone, .3));
  }

  /// Cap, scarf, stubble, eyes on the road.
  void _convoy(Canvas canvas) {
    _backdrop(canvas, const Color(0xff6f8ba3), const Color(0xff18222c));
    const skin = Color(0xffb27a55);
    _shoulders(canvas, const Color(0xff4b5a48));
    _head(canvas, skin, jaw: 14);
    _fill(canvas, [35, 58, 65, 58, 58, 71, 42, 71], const Color(0x44251a14));
    _face(canvas, skin, const Color(0xff5a4326), const Color(0xff2a1c14), mouth: 3);
    _lit(
      canvas,
      Path()
        ..moveTo(28, 34)
        ..quadraticBezierTo(28, 12, 52, 12)
        ..quadraticBezierTo(73, 13, 72, 34)
        ..close(),
      const Color(0xffa8472e),
    );
    _lit(
      canvas,
      Path()
        ..moveTo(26, 32)
        ..quadraticBezierTo(46, 27, 66, 32)
        ..lineTo(64, 37)
        ..quadraticBezierTo(38, 33, 18, 40)
        ..close(),
      const Color(0xff7a2f1e),
    );
    _lit(
      canvas,
      Path()
        ..moveTo(33, 72)
        ..quadraticBezierTo(50, 82, 67, 72)
        ..lineTo(72, 84)
        ..quadraticBezierTo(50, 96, 28, 84)
        ..close(),
      const Color(0xffd9b04a),
    );
  }

  /// No face: a carrier wave and the Vanguard chevron.
  void _signal(Canvas canvas) {
    _backdrop(canvas, const Color(0xff4a3b12), const Color(0xff120e06));
    const amber = Color(0xfffbbf24);
    final wave = Path()..moveTo(6, 72);
    for (var x = 6.0; x <= 94; x += 2) {
      final near = 1 - ((x - 50) / 46).abs();
      wave.lineTo(x, 72 + math.sin(x * .62) * 13 * near);
    }
    _stroke(canvas, wave, amber.withValues(alpha: .75), 2.2);
    _fill(canvas, [50, 14, 78, 50, 64, 50, 50, 32, 36, 50, 22, 50], amber);
    _fill(canvas, [50, 14, 50, 32, 36, 50, 22, 50], _light(amber, .4));
  }

  @override
  bool shouldRepaint(_PortraitPainter old) =>
      old.speaker != speaker || old.uniform != uniform;
}
