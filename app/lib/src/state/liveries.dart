import 'dart:convert';

import 'package:flutter/material.dart';

import '../data/project_store.dart';
import '../engine/game_engine.dart';

/// One army skin. The engine paints it; this mirrors its JSON for the picker.
@immutable
class Livery {
  const Livery({
    required this.id,
    required this.name,
    required this.side,
    required this.story,
    required this.primary,
    required this.hull,
    required this.trim,
    required this.pattern,
    required this.finish,
  });

  final String id;
  final String name;
  final int side;
  final String story;
  final Color primary;
  final Color hull;
  final Color trim;
  final String pattern;
  final String finish;

  static const patterns = [
    'plates',
    'camo',
    'digital',
    'splinter',
    'chevrons',
    'circuit',
    'hazard',
    'hide',
    'facets',
  ];
  static const finishes = ['matte', 'satin', 'polished'];

  bool get isCustom => id.startsWith('custom-');

  static Color? parseHex(String text) {
    final hex = text.trim().replaceFirst('#', '');
    if (hex.length != 6) return null;
    final value = int.tryParse(hex, radix: 16);
    return value == null ? null : Color(0xff000000 | value);
  }

  static String hex(Color c) =>
      '#${(c.toARGB32() & 0xffffff).toRadixString(16).padLeft(6, '0')}';

  /// Null when [json] is not a livery, so a damaged save costs only the skin.
  static Livery? tryParse(Object? json) {
    if (json is! Map) return null;
    final colours = [
      for (final key in ['primary', 'hull', 'trim']) parseHex('${json[key]}'),
    ];
    final id = json['id'];
    if (id is! String || colours.contains(null)) return null;
    String oneOf(String key, List<String> values, String fallback) =>
        values.contains(json[key]) ? json[key] as String : fallback;
    return Livery(
      id: id,
      name: json['name'] is String ? json['name'] as String : id,
      side: json['side'] is int ? json['side'] as int : 0,
      story: json['story'] is String ? json['story'] as String : '',
      primary: colours[0]!,
      hull: colours[1]!,
      trim: colours[2]!,
      pattern: oneOf('pattern', patterns, 'plates'),
      finish: oneOf('finish', finishes, 'satin'),
    );
  }

  Map<String, dynamic> toJson() => {
    'id': id,
    'name': name,
    'side': side,
    'story': story,
    'primary': hex(primary),
    'hull': hex(hull),
    'trim': hex(trim),
    'pattern': pattern,
    'finish': finish,
  };

  Livery copyWith({
    String? id,
    String? name,
    String? story,
    Color? primary,
    Color? hull,
    Color? trim,
    String? pattern,
    String? finish,
  }) => Livery(
    id: id ?? this.id,
    name: name ?? this.name,
    side: side,
    story: story ?? this.story,
    primary: primary ?? this.primary,
    hull: hull ?? this.hull,
    trim: trim ?? this.trim,
    pattern: pattern ?? this.pattern,
    finish: finish ?? this.finish,
  );

  /// True when units in these two would be hard to tell apart in a fight. The
  /// built-in liveries all clear this; see `livery.rs`.
  bool clashesWith(Livery other) {
    final gap =
        (primary.r - other.primary.r).abs() +
        (primary.g - other.primary.g).abs() +
        (primary.b - other.primary.b).abs();
    return gap <= 0.45;
  }
}

/// What each side is wearing, what it could wear, and what the player painted.
class LiveryRack extends ChangeNotifier {
  LiveryRack(this._engine, this._project);

  final GameEngine _engine;
  final ProjectStore Function() _project;

  static const sides = ['Vanguard', 'Swarm', 'Obsidian'];

  List<Livery> _book = const [];
  List<Livery> _custom = const [];
  List<Livery> worn = const [];

  bool get ready => worn.length == sides.length;

  List<Livery> choices(int side) => [
    ..._book.where((l) => l.side == side),
    ..._custom.where((l) => l.side == side),
  ];

  Color colour(int alliance, Color fallback) =>
      ready && alliance >= 0 && alliance < worn.length
      ? worn[alliance].primary
      : fallback;

  /// The enemy whose paint is too close to [side]'s, if there is one.
  String? clash(int side) {
    if (!ready) return null;
    for (var other = 0; other < worn.length; other++) {
      if (other != side && worn[side].clashesWith(worn[other])) {
        return sides[other];
      }
    }
    return null;
  }

  /// Reads the engine's book, then puts back on what the player last wore.
  void restore() {
    try {
      final data = jsonDecode(_engine.liveriesJson()) as Map;
      _book = _parse(data['book']);
      worn = _parse(data['worn']);
    } catch (_) {
      _book = worn = const [];
    }
    final settings = _project().save.settings;
    _custom = _parse(settings['customLiveries']);
    final saved = settings['liveries'];
    if (ready && saved is List) {
      for (final (side, id) in saved.take(sides.length).indexed) {
        final livery = choices(side).where((l) => l.id == id).firstOrNull;
        if (livery != null) _apply(side, livery);
      }
    }
    notifyListeners();
  }

  static List<Livery> _parse(Object? list) =>
      list is List ? list.map(Livery.tryParse).whereType<Livery>().toList() : const [];

  bool _apply(int side, Livery livery) {
    if (_engine.setLivery(side, jsonEncode(livery.toJson())).isNotEmpty) {
      return false;
    }
    worn = [...worn]..[side] = livery;
    return true;
  }

  void wear(int side, Livery livery) {
    if (!ready || !_apply(side, livery)) return;
    notifyListeners();
  }

  /// Starts a new custom livery from whatever [side] is wearing.
  void customise(int side) {
    if (!ready) return;
    var n = 1;
    while (_custom.any((l) => l.id == 'custom-$n')) {
      n++;
    }
    final fresh = worn[side].copyWith(
      id: 'custom-$n',
      name: 'My ${sides[side]} $n',
      story: 'Painted by hand.',
    );
    _custom = [
      ..._custom,
      Livery.tryParse({...fresh.toJson(), 'side': side})!,
    ];
    wear(side, _custom.last);
  }

  /// Repaints the custom livery [side] is wearing.
  void edit(int side, Livery changed) {
    if (!changed.isCustom) return;
    _custom = [for (final l in _custom) l.id == changed.id ? changed : l];
    wear(side, changed);
  }

  void remove(int side, Livery livery) {
    if (!livery.isCustom) return;
    _custom = _custom.where((l) => l.id != livery.id).toList();
    if (worn[side].id == livery.id) {
      wear(side, choices(side).first);
    } else {
      notifyListeners();
    }
  }

  /// Called once when the picker closes, not on every slider step.
  Future<void> save() {
    final settings = _project().save.settings;
    settings['liveries'] = [for (final l in worn) l.id];
    settings['customLiveries'] = [for (final l in _custom) l.toJson()];
    return _project().persistSettings();
  }
}
