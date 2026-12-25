import 'dart:math' as math;

/// Dart-side model of the `.rtsmap` payload produced by the Rust engine.
///
/// The engine owns the format (`MAP_FORMAT_HEADER` in `native/src/game.rs`).
/// This exists so the UI can validate input with a specific message and so
/// round-trip edits do not have to hand-assemble strings.
class MapPayload {
  /// Not `const`: an omitted [water] has to become a correctly sized all-dry mask,
  /// and that is a runtime fill. A `const <bool>[]` default would silently
  /// serialise an empty water line and then fail to parse it back.
  MapPayload({required this.grid, required this.elevation, List<bool>? water})
    : water = water ?? List<bool>.filled(grid.length, false);

  final List<bool> grid;
  final List<double> elevation;

  /// Surface water, one flag per cell, in the same row-major order as [grid].
  ///
  /// Added with `RTSMAP2`. Defaults to all-dry so existing callers and tests keep
  /// working; a `RTSMAP1` payload parses with no water, which is what that format
  /// says about itself.
  final List<bool> water;

  static const String header = 'RTSMAP2';

  /// The header immediately before [header]. Still parses; see `parse`.
  static const String previousHeader = 'RTSMAP1';

  String serialize() {
    final gridLine = StringBuffer();
    for (final walkable in grid) {
      gridLine.write(walkable ? '1' : '0');
    }
    final waterLine = StringBuffer();
    for (final wet in water) {
      waterLine.write(wet ? '1' : '0');
    }
    final elevLine = elevation.map((e) => e.toStringAsFixed(3)).join(',');
    // Water last, matching the engine: the format grew by appending.
    return '$header\n$gridLine\n$elevLine\n$waterLine';
  }

  /// Returns a copy with every cell walkable. Elevations are preserved.
  MapPayload allCellsWalkable() => MapPayload(
    grid: List<bool>.filled(grid.length, true),
    elevation: List<double>.from(elevation),
    // Deliberately not carried over. "Everything walkable" is about land; a
    // water cell is not walkable, so keeping the mask here would contradict the
    // grid it is supposed to agree with.
    water: List<bool>.filled(grid.length, false),
  );

  /// Parses [raw]. On failure returns null and sets [error] to a message that
  /// can be shown to the user verbatim.
  static MapPayload? parse(String raw, {String? Function(String)? onError}) {
    void fail(String message) {
      onError?.call(message);
    }

    final lines = raw.trim().split('\n');
    final isCurrent = lines.isNotEmpty && lines[0].trim() == header;
    final isPrevious = lines.isNotEmpty && lines[0].trim() == previousHeader;
    if (!isCurrent && !isPrevious) {
      fail(
        'Unknown map format "${lines.isEmpty ? '' : lines[0].trim()}"; '
        'expected "$header" (or "$previousHeader", which loads with no water).',
      );
      return null;
    }
    // `RTSMAP1` is a `RTSMAP2` with the water line missing, so it parses with
    // none. Refusing it would only make authors migrate before they could open
    // work they already had.
    final expectedLines = isCurrent ? 4 : 3;
    if (lines.length != expectedLines) {
      fail(
        'Expected $expectedLines lines (header, grid, elevations'
        '${isCurrent ? ', water' : ''}) but found ${lines.length}.',
      );
      return null;
    }

    final gridLine = lines[1].trim();
    final cells = gridLine.length;
    final side = math.sqrt(cells).round();
    if (cells != 4096 && (side * side != cells || side < 96 || side > 512)) {
      fail(
        'Grid must be exactly one square of 96 to 512 cells per side; found ${gridLine.length}.',
      );
      return null;
    }
    final grid = <bool>[];
    for (final ch in gridLine.split('')) {
      if (ch != '0' && ch != '1') {
        fail('Grid contains "$ch"; only 0 and 1 are valid.');
        return null;
      }
      grid.add(ch == '1');
    }

    final elevTokens = lines[2].trim().split(',');
    if (elevTokens.length != cells) {
      fail('Expected $cells elevation values; found ${elevTokens.length}.');
      return null;
    }
    final elevation = <double>[];
    for (final token in elevTokens) {
      final v = double.tryParse(token.trim());
      if (v == null) {
        fail('Elevation value "$token" is not a number.');
        return null;
      }
      elevation.add(v);
    }

    var water = List<bool>.filled(cells, false);
    if (isCurrent) {
      final waterLine = lines[3].trim();
      if (waterLine.length != cells) {
        fail('Water must be exactly $cells cells; found ${waterLine.length}.');
        return null;
      }
      water = <bool>[];
      for (final ch in waterLine.split('')) {
        if (ch != '0' && ch != '1') {
          fail('Water contains "$ch"; only 0 and 1 are valid.');
          return null;
        }
        water.add(ch == '1');
      }
    }

    List<T> current<T>(List<T> layer) {
      if (cells != 4096) return layer;
      int source(int n) => (2 * n + 1) * 64 ~/ 192;
      return List.generate(96 * 96, (i) => layer[source(i ~/ 96) * 64 + source(i % 96)]);
    }

    return MapPayload(
      grid: current(grid),
      elevation: current(elevation),
      water: current(water),
    );
  }
}
