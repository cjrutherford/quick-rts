import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../../state/liveries.dart';
import '../../state/studio_controller.dart';
import '../shared.dart';

/// Opens the paint shop, and saves whatever was left on when it closes.
Future<void> showLiveryPicker(BuildContext context, StudioController controller) async {
  await showDialog<void>(
    context: context,
    // The battlefield behind is the best preview there is.
    barrierColor: Colors.black38,
    builder: (_) => LiveryPicker(rack: controller.liveries),
  );
  await controller.liveries.save();
}

enum _Channel { primary, hull, trim }

class LiveryPicker extends StatefulWidget {
  const LiveryPicker({required this.rack, super.key});
  final LiveryRack rack;

  @override
  State<LiveryPicker> createState() => _LiveryPickerState();
}

class _LiveryPickerState extends State<LiveryPicker> {
  int _side = 0;

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: widget.rack,
    builder: (context, _) {
      final rack = widget.rack;
      return Dialog(
        backgroundColor: StudioColors.panel,
        insetPadding: const EdgeInsets.all(20),
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(8),
          side: const BorderSide(color: StudioColors.borderStrong),
        ),
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 780, maxHeight: 620),
          child: Padding(
            padding: const EdgeInsets.all(18),
            child: rack.ready
                ? _body(rack)
                : const Text('Army skins need the game engine, which is not running.'),
          ),
        ),
      );
    },
  );

  Widget _body(LiveryRack rack) {
    final worn = rack.worn[_side];
    final clash = rack.clash(_side);
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Row(
          children: [
            const Expanded(
              child: Text(
                'Army skins',
                style: TextStyle(
                  fontFamily: 'PlexCondensed',
                  fontSize: 22,
                  color: Colors.white,
                ),
              ),
            ),
            SegmentedButton<int>(
              showSelectedIcon: false,
              style: const ButtonStyle(visualDensity: VisualDensity.compact),
              segments: [
                for (final (i, name) in LiveryRack.sides.indexed)
                  ButtonSegment(value: i, label: Text(name)),
              ],
              selected: {_side},
              onSelectionChanged: (s) => setState(() => _side = s.first),
            ),
            const SizedBox(width: 8),
            IconButton(
              tooltip: 'Close',
              onPressed: () => Navigator.pop(context),
              icon: const Icon(Icons.close, size: 18),
            ),
          ],
        ),
        const SizedBox(height: 12),
        Flexible(
          child: SingleChildScrollView(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Wrap(
                  spacing: 10,
                  runSpacing: 10,
                  children: [
                    for (final livery in rack.choices(_side))
                      _Swatch(
                        livery: livery,
                        selected: livery.id == worn.id,
                        onTap: () => rack.wear(_side, livery),
                      ),
                  ],
                ),
                const SizedBox(height: 14),
                if (worn.isCustom)
                  _Editor(
                    key: ValueKey('$_side ${worn.id}'),
                    livery: worn,
                    onChanged: (l) => rack.edit(_side, l),
                    onRemove: () => rack.remove(_side, worn),
                  )
                else
                  Text(
                    worn.story,
                    style: const TextStyle(
                      fontSize: 13.5,
                      height: 1.4,
                      color: StudioColors.textPrimary,
                    ),
                  ),
                if (clash != null)
                  Padding(
                    padding: const EdgeInsets.only(top: 10),
                    child: Row(
                      children: [
                        const Icon(
                          Icons.warning_amber,
                          size: 16,
                          color: StudioColors.amber,
                        ),
                        const SizedBox(width: 6),
                        Expanded(
                          child: Text(
                            'Very close to the $clash colour. Units will be hard to tell apart in a fight.',
                            style: const TextStyle(
                              fontSize: 12.5,
                              color: StudioColors.amber,
                            ),
                          ),
                        ),
                      ],
                    ),
                  ),
              ],
            ),
          ),
        ),
        const SizedBox(height: 12),
        Row(
          children: [
            OutlinedButton.icon(
              onPressed: () => rack.customise(_side),
              style: OutlinedButton.styleFrom(
                foregroundColor: StudioColors.teal,
                side: const BorderSide(color: StudioColors.borderStrong),
              ),
              icon: const Icon(Icons.format_paint, size: 16),
              label: Text(worn.isCustom ? 'Copy as new skin' : 'Customise this skin'),
            ),
            const Spacer(),
            FilledButton(
              onPressed: () => Navigator.pop(context),
              style: FilledButton.styleFrom(
                backgroundColor: StudioColors.teal,
                foregroundColor: StudioColors.sunken,
              ),
              child: const Text('Done'),
            ),
          ],
        ),
      ],
    );
  }
}

class _Swatch extends StatelessWidget {
  const _Swatch({required this.livery, required this.selected, required this.onTap});

  final Livery livery;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) => Semantics(
    selected: selected,
    button: true,
    child: Material(
      color: StudioColors.sunken,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(6),
        side: BorderSide(
          color: selected ? StudioColors.teal : StudioColors.border,
          width: selected ? 2 : 1,
        ),
      ),
      clipBehavior: Clip.antiAlias,
      child: InkWell(
        onTap: onTap,
        child: SizedBox(
          width: 140,
          child: Column(
            children: [
              SizedBox(
                height: 82,
                width: 140,
                child: CustomPaint(painter: LiveryPainter(livery)),
              ),
              Padding(
                padding: const EdgeInsets.fromLTRB(6, 2, 6, 7),
                child: Text(
                  livery.name,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: const TextStyle(
                    fontSize: 12,
                    fontWeight: FontWeight.w600,
                    color: StudioColors.textPrimary,
                  ),
                ),
              ),
            ],
          ),
        ),
      ),
    ),
  );
}

class _Editor extends StatefulWidget {
  const _Editor({
    required this.livery,
    required this.onChanged,
    required this.onRemove,
    super.key,
  });

  final Livery livery;
  final ValueChanged<Livery> onChanged;
  final VoidCallback onRemove;

  @override
  State<_Editor> createState() => _EditorState();
}

class _EditorState extends State<_Editor> {
  _Channel _channel = _Channel.primary;
  late HSVColor _hsv = HSVColor.fromColor(_colour(_channel));
  late final _hex = TextEditingController(text: Livery.hex(_colour(_channel)));

  Livery get _livery => widget.livery;

  @override
  void dispose() {
    _hex.dispose();
    super.dispose();
  }

  Color _colour(_Channel channel) => switch (channel) {
    _Channel.primary => _livery.primary,
    _Channel.hull => _livery.hull,
    _Channel.trim => _livery.trim,
  };

  void _paint(Color c) => widget.onChanged(switch (_channel) {
    _Channel.primary => _livery.copyWith(primary: c),
    _Channel.hull => _livery.copyWith(hull: c),
    _Channel.trim => _livery.copyWith(trim: c),
  });

  // The sliders keep their own HSV: grey has no hue, so reading it back from the
  // colour would throw the hue slider to zero.
  void _slide(HSVColor next) {
    setState(() => _hsv = next);
    _hex.text = Livery.hex(next.toColor());
    _paint(next.toColor());
  }

  Widget _slider(String label, double value, double max, HSVColor Function(double) to) =>
      SizedBox(
        height: 30,
        child: Row(
          children: [
            SizedBox(width: 76, child: Text(label, style: const TextStyle(fontSize: 12))),
            Expanded(
              child: Slider(
                value: value.clamp(0, max),
                max: max,
                activeColor: _hsv.toColor(),
                label: label,
                onChanged: (v) => _slide(to(v)),
              ),
            ),
          ],
        ),
      );

  Widget _chips(
    String title,
    List<String> values,
    String current,
    ValueChanged<String> pick,
  ) => Padding(
    padding: const EdgeInsets.only(top: 8),
    child: Row(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        SizedBox(
          width: 76,
          child: Padding(
            padding: const EdgeInsets.only(top: 7),
            child: Text(title, style: const TextStyle(fontSize: 12)),
          ),
        ),
        Expanded(
          child: Wrap(
            spacing: 6,
            runSpacing: 6,
            children: [
              for (final v in values)
                ChoiceChip(
                  label: Text('${v[0].toUpperCase()}${v.substring(1)}'),
                  labelStyle: const TextStyle(fontSize: 12),
                  visualDensity: VisualDensity.compact,
                  selected: v == current,
                  onSelected: (_) => pick(v),
                ),
            ],
          ),
        ),
      ],
    ),
  );

  @override
  Widget build(BuildContext context) => Column(
    crossAxisAlignment: CrossAxisAlignment.stretch,
    children: [
      Row(
        children: [
          Expanded(
            child: TextFormField(
              initialValue: _livery.name,
              maxLength: 28,
              style: const TextStyle(fontSize: 14),
              decoration: const InputDecoration(
                labelText: 'Name',
                counterText: '',
                isDense: true,
              ),
              onChanged: (v) {
                if (v.trim().isNotEmpty) {
                  widget.onChanged(_livery.copyWith(name: v.trim()));
                }
              },
            ),
          ),
          const SizedBox(width: 12),
          TextButton.icon(
            onPressed: widget.onRemove,
            style: TextButton.styleFrom(foregroundColor: StudioColors.textMuted),
            icon: const Icon(Icons.delete_outline, size: 16),
            label: const Text('Delete skin'),
          ),
        ],
      ),
      const SizedBox(height: 10),
      Row(
        children: [
          for (final (channel, name) in [
            (_Channel.primary, 'Team colour'),
            (_Channel.hull, 'Armour'),
            (_Channel.trim, 'Trim'),
          ])
            Padding(
              padding: const EdgeInsets.only(right: 6),
              child: ChoiceChip(
                avatar: CircleAvatar(backgroundColor: _colour(channel)),
                label: Text(name),
                showCheckmark: false,
                selected: channel == _channel,
                onSelected: (_) => setState(() {
                  _channel = channel;
                  _hsv = HSVColor.fromColor(_colour(channel));
                  _hex.text = Livery.hex(_colour(channel));
                }),
              ),
            ),
          const Spacer(),
          SizedBox(
            width: 96,
            child: TextField(
              controller: _hex,
              style: const TextStyle(fontSize: 13, fontFamily: 'monospace'),
              decoration: const InputDecoration(labelText: 'Hex', isDense: true),
              onChanged: (v) {
                final c = Livery.parseHex(v);
                if (c == null) return;
                setState(() => _hsv = HSVColor.fromColor(c));
                _paint(c);
              },
            ),
          ),
        ],
      ),
      const SizedBox(height: 6),
      _slider('Hue', _hsv.hue, 359.9, _hsv.withHue),
      _slider('Saturation', _hsv.saturation, 1, _hsv.withSaturation),
      _slider('Brightness', _hsv.value, 1, _hsv.withValue),
      _chips(
        'Pattern',
        Livery.patterns,
        _livery.pattern,
        (v) => widget.onChanged(_livery.copyWith(pattern: v)),
      ),
      _chips(
        'Finish',
        Livery.finishes,
        _livery.finish,
        (v) => widget.onChanged(_livery.copyWith(finish: v)),
      ),
    ],
  );
}

/// A tank in the livery, drawn with the same light as the battlefield. A stand-in
/// for places with no battlefield behind them, such as the briefing.
class LiveryPainter extends CustomPainter {
  const LiveryPainter(this.livery);
  final Livery livery;

  static Color _mix(Color a, Color b, double t) => Color.lerp(a, b, t)!;

  @override
  void paint(Canvas canvas, Size size) {
    final box = Offset.zero & size;
    canvas.drawRect(
      box,
      Paint()
        ..shader = const LinearGradient(
          begin: Alignment.topCenter,
          end: Alignment.bottomCenter,
          colors: [Color(0xff24333c), Color(0xff0b151c)],
        ).createShader(box),
    );
    canvas.save();
    canvas.translate(size.width / 2, size.height * .6);
    canvas.scale(size.height / 82);

    // x runs right-down, y runs left-down, z is up.
    Offset p(double x, double y, double z) => Offset((x - y) * .86, (x + y) * .42 - z);
    Path face(List<Offset> points) => Path()..addPolygon(points, true);
    void block(
      double x0,
      double y0,
      double x1,
      double y1,
      double z0,
      double z1,
      Color c, {
      bool painted = false,
      double taper = 0,
    }) {
      final t = taper;
      final top = face([
        p(x0 + t, y0 + t, z1),
        p(x1 - t, y0 + t, z1),
        p(x1 - t, y1 - t, z1),
        p(x0 + t, y1 - t, z1),
      ]);
      final left = face([
        p(x0, y1, z0),
        p(x1, y1, z0),
        p(x1 - t, y1 - t, z1),
        p(x0 + t, y1 - t, z1),
      ]);
      final right = face([
        p(x1, y0, z0),
        p(x1, y1, z0),
        p(x1 - t, y1 - t, z1),
        p(x1 - t, y0 + t, z1),
      ]);
      canvas.drawPath(left, Paint()..color = _mix(c, Colors.black, .28));
      canvas.drawPath(right, Paint()..color = _mix(c, Colors.black, .55));
      canvas.drawPath(top, Paint()..color = _mix(c, Colors.white, .1));
      if (painted) {
        canvas.save();
        canvas.clipPath(top);
        _pattern(canvas, top.getBounds());
        canvas.restore();
      }
      final gloss = switch (livery.finish) {
        'polished' => .55,
        'satin' => .22,
        _ => .05,
      };
      canvas.drawPath(
        top,
        Paint()
          ..shader = LinearGradient(
            begin: Alignment.topLeft,
            end: Alignment.bottomRight,
            colors: [
              Colors.white.withValues(alpha: gloss),
              Colors.white.withValues(alpha: 0),
            ],
            stops: const [0, .55],
          ).createShader(top.getBounds()),
      );
      canvas.drawPath(
        top,
        Paint()
          ..style = PaintingStyle.stroke
          ..strokeWidth = .8
          ..color = _mix(c, Colors.white, .45),
      );
    }

    canvas.drawOval(
      Rect.fromCenter(center: const Offset(6, 12), width: 112, height: 44),
      Paint()
        ..color = Colors.black54
        ..maskFilter = const MaskFilter.blur(BlurStyle.normal, 5),
    );
    const tread = Color(0xff2b3136);
    block(-34, -24, 34, -14, 0, 9, tread);
    block(-32, -17, 32, 17, 4, 17, livery.hull, painted: true, taper: 3);
    block(-34, 14, 34, 24, 0, 9, tread);
    block(-34, 13, 34, 25, 9, 11, livery.primary);
    block(-15, -11, 13, 11, 17, 28, livery.primary, painted: false, taper: 3);
    final barrel = Paint()
      ..strokeWidth = 5
      ..strokeCap = StrokeCap.round
      ..color = _mix(livery.trim, Colors.black, .35);
    canvas.drawLine(p(12, 0, 23), p(46, 0, 23), barrel);
    canvas.drawLine(
      p(12, 0, 24.5),
      p(46, 0, 24.5),
      barrel
        ..strokeWidth = 2
        ..color = _mix(livery.trim, Colors.white, .25),
    );
    block(-9, -5, 1, 5, 28, 31, livery.trim);
    canvas.restore();
  }

  void _pattern(Canvas canvas, Rect r) {
    final ink = Paint()..color = livery.primary.withValues(alpha: .9);
    final line = Paint()
      ..color = livery.primary
      ..style = PaintingStyle.stroke
      ..strokeWidth = 2;
    // Seeded: the swatch must not shimmer when it repaints.
    final dice = math.Random(7);
    Offset spot() => Offset(
      r.left + dice.nextDouble() * r.width,
      r.top + dice.nextDouble() * r.height,
    );
    switch (livery.pattern) {
      case 'camo' || 'hide':
        for (var i = 0; i < 9; i++) {
          canvas.drawOval(
            Rect.fromCenter(
              center: spot(),
              width: 20,
              height: livery.pattern == 'hide' ? 5 : 9,
            ),
            ink,
          );
        }
      case 'digital':
        for (var i = 0; i < 38; i++) {
          final at = spot();
          canvas.drawRect(
            Rect.fromLTWH((at.dx / 5).floor() * 5, (at.dy / 4).floor() * 4, 5, 4),
            ink,
          );
        }
      case 'splinter' || 'facets':
        for (var i = 0; i < 8; i++) {
          final at = spot();
          canvas.drawPath(
            Path()..addPolygon([at, at.translate(20, 3), at.translate(7, 13)], true),
            ink,
          );
        }
      case 'chevrons':
        for (var x = r.left; x < r.right; x += 15) {
          canvas.drawPath(
            Path()
              ..moveTo(x, r.top)
              ..lineTo(x + 14, r.center.dy)
              ..lineTo(x, r.bottom),
            line..strokeWidth = 4,
          );
        }
      case 'circuit':
        for (var i = 0; i < 9; i++) {
          final at = spot();
          canvas.drawPath(
            Path()
              ..moveTo(at.dx, at.dy)
              ..relativeLineTo(12, 0)
              ..relativeLineTo(5, 5)
              ..relativeLineTo(8, 0),
            line..strokeWidth = 1.4,
          );
          canvas.drawCircle(at, 1.8, ink);
        }
      case 'hazard':
        for (var x = r.left - r.height; x < r.right; x += 14) {
          canvas.drawLine(
            Offset(x, r.bottom),
            Offset(x + r.height, r.top),
            line..strokeWidth = 5,
          );
        }
      default:
        canvas.drawRect(
          Rect.fromLTRB(r.left, r.center.dy - 3, r.right, r.center.dy + 3),
          ink,
        );
    }
  }

  @override
  bool shouldRepaint(LiveryPainter old) => old.livery != livery;
}
