import 'dart:math' as math;

import '../data/authoring_models.dart';

/// Order kinds a unit can have barks for, in editor order.
const List<String> kBarkKinds = ['move', 'attack', 'gather', 'stop', 'hold', 'select'];

/// Maps an engine / UI cue kind to the bark key it triggers, or null when the
/// cue is not an order acknowledgement.
String? barkKeyForCue(String cueKind) => switch (cueKind) {
  'order_move' => 'move',
  'order_attack' => 'attack',
  'order_gather' => 'gather',
  'order_stop' => 'stop',
  'order_hold' => 'hold',
  'ui_select' => 'select',
  _ => null,
};

/// Splits editor text into bark lines: one per line, blanks dropped.
List<String> parseBarkLines(String text) => text
    .split('\n')
    .map((l) => l.trim())
    .where((l) => l.isNotEmpty)
    .toList(growable: false);

/// Chooses which bark to show for a unit and order.
///
/// Pure presentation logic. It uses its own [math.Random], never the engine's,
/// so picking a line cannot influence the simulation. The clock and random are
/// injectable for tests.
class BarkPicker {
  BarkPicker({
    math.Random? random,
    DateTime Function()? clock,
    this.cooldown = const Duration(milliseconds: 2500),
  }) : _random = random ?? math.Random(),
       _clock = clock ?? DateTime.now;

  final math.Random _random;
  final DateTime Function() _clock;

  /// Minimum gap between any two barks.
  final Duration cooldown;

  DateTime? _lastShownAt;
  final Map<String, String> _lastLine = <String, String>{};

  /// Returns a formatted line like `Vanguard Infantry: Moving out.`, or null
  /// when the def has no barks for [barkKey] or the global cooldown is active.
  /// A returned line starts the cooldown; a null one does not.
  String? pick(UnitDefModel? def, String barkKey) {
    if (def == null) return null;
    final lines = def.barks[barkKey];
    if (lines == null || lines.isEmpty) return null;
    final now = _clock();
    final last = _lastShownAt;
    if (last != null && now.difference(last) < cooldown) return null;

    final memoKey = '${def.id}/$barkKey';
    final previous = _lastLine[memoKey];
    final candidates = lines.length > 1 && previous != null
        ? lines.where((l) => l != previous).toList(growable: false)
        : lines;
    final line = candidates[_random.nextInt(candidates.length)];

    _lastLine[memoKey] = line;
    _lastShownAt = now;
    return '${def.name}: $line';
  }
}
