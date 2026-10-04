import 'coords.dart';

/// Dart-side model of the `.rtsmap` payload produced by the Rust engine.
///
/// The engine owns the format (`MAP_FORMAT_HEADER` in `native/src/game.rs`).
/// This exists so the UI can validate input with a specific message and so
/// round-trip edits do not have to hand-assemble strings.
class MapPayload {
  const MapPayload({required this.grid, required this.elevation});

  final List<bool> grid;
  final List<double> elevation;

  static const String header = 'RTSMAP1';

  String serialize() {
    final gridLine = StringBuffer();
    for (final walkable in grid) {
      gridLine.write(walkable ? '1' : '0');
    }
    final elevLine = elevation.map((e) => e.toStringAsFixed(3)).join(',');
    return '$header\n$gridLine\n$elevLine';
  }

  /// Returns a copy with every cell walkable. Elevations are preserved.
  MapPayload allCellsWalkable() => MapPayload(
    grid: List<bool>.filled(grid.length, true),
    elevation: List<double>.from(elevation),
  );

  /// Parses [raw]. On failure returns null and sets [error] to a message that
  /// can be shown to the user verbatim.
  static MapPayload? parse(String raw, {String? Function(String)? onError}) {
    void fail(String message) {
      onError?.call(message);
    }

    final lines = raw.trim().split('\n');
    if (lines.length != 3) {
      fail('Expected 3 lines (header, grid, elevations) but found ${lines.length}.');
      return null;
    }
    if (lines[0].trim() != header) {
      fail('Unknown map format "${lines[0].trim()}"; expected "$header".');
      return null;
    }

    final gridLine = lines[1].trim();
    if (gridLine.length != MapGrid.cellCount) {
      fail('Grid must be exactly ${MapGrid.cellCount} cells; found ${gridLine.length}.');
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
    if (elevTokens.length != MapGrid.cellCount) {
      fail('Expected ${MapGrid.cellCount} elevation values; found ${elevTokens.length}.');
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

    return MapPayload(grid: grid, elevation: elevation);
  }
}
