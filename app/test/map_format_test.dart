import 'package:app/src/coords.dart';
import 'package:app/src/map_payload.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  test('a 512 cell map preserves the final row and column', () {
    const count = 512 * 512;
    final water = List.filled(count, false)..last = true;
    final map = MapPayload(
      grid: List.filled(count, true),
      elevation: List.filled(count, 0.0),
      water: water,
    );
    final copy = MapPayload.parse(map.serialize())!;
    expect(copy.grid, hasLength(count));
    expect(copy.water.last, isTrue);
  });
  test('legacy terrain expands to the current grid without shifting shores', () {
    final row = '0' * 32 + '1' * 32;
    final heights = List.filled(4096, '0').join(',');
    final map = MapPayload.parse('RTSMAP2\n${row * 64}\n$heights\n${row * 64}')!;
    expect(map.water.length, MapGrid.cellCount);
    expect(map.water[MapGrid.indexOf(47, 60)], isFalse);
    expect(map.water[MapGrid.indexOf(48, 60)], isTrue);
    expect(map.grid, map.water);
  });

  group('MapGrid canonical ordering', () {
    test('indexOf is row-major: index == y * size + x', () {
      expect(MapGrid.indexOf(0, 0), 0);
      expect(MapGrid.indexOf(3, 0), 3);
      expect(MapGrid.indexOf(0, 1), MapGrid.size);
      expect(MapGrid.indexOf(3, 7), 7 * MapGrid.size + 3);
      expect(MapGrid.indexOf(3, 7), isNot(3 * MapGrid.size + 7));
    });

    test('rowOf and colOf invert indexOf', () {
      for (final xy in const [
        [0, 0],
        [19, 0],
        [0, 19],
        [3, 7],
        [11, 3],
        [19, 19],
      ]) {
        final x = xy[0], y = xy[1];
        final idx = MapGrid.indexOf(x, y);
        expect(MapGrid.rowOf(idx), y);
        expect(MapGrid.colOf(idx), x);
      }
    });

    test('indexOf covers exactly cellCount unique indices', () {
      final seen = <int>{};
      for (var y = 0; y < MapGrid.size; y++) {
        for (var x = 0; x < MapGrid.size; x++) {
          seen.add(MapGrid.indexOf(x, y));
        }
      }
      expect(seen.length, MapGrid.cellCount);
      expect(seen.every((i) => i >= 0 && i < MapGrid.cellCount), isTrue);
    });
  });

  group('MapPayload format', () {
    List<bool> walkableWithBlocked(int bx, int by) => [
      for (var y = 0; y < MapGrid.size; y++)
        for (var x = 0; x < MapGrid.size; x++) !(x == bx && y == by),
    ];

    List<double> flatElevations() => List<double>.filled(MapGrid.cellCount, 0.25);

    /// A correctly comma-separated elevation line. `'0.0' * n` is not one: it has
    /// no separators, so it reads as a single token.
    String elevationLine() => List.filled(MapGrid.cellCount, '0.0').join(',');

    test('round-trips through serialize and parse', () {
      final original = MapPayload(
        grid: walkableWithBlocked(3, 7),
        elevation: flatElevations(),
      );
      final parsed = MapPayload.parse(original.serialize());
      expect(parsed, isNotNull);
      expect(parsed!.grid, original.grid);
      expect(parsed.elevation.length, MapGrid.cellCount);
      expect(parsed.elevation.first, closeTo(0.25, 1e-3));
    });

    test('preserves cell positions, not just counts', () {
      final original = MapPayload(
        grid: walkableWithBlocked(11, 3),
        elevation: flatElevations(),
      );
      final parsed = MapPayload.parse(original.serialize())!;
      expect(parsed.grid[MapGrid.indexOf(11, 3)], isFalse);
      expect(parsed.grid[MapGrid.indexOf(3, 11)], isTrue);
    });

    test('allCellsWalkable keeps elevations intact', () {
      final elev = flatElevations()..[MapGrid.indexOf(5, 5)] = 1.75;
      final original = MapPayload(grid: walkableWithBlocked(3, 7), elevation: elev);
      final cleared = original.allCellsWalkable();

      expect(cleared.grid.every((e) => e), isTrue);
      expect(cleared.elevation[MapGrid.indexOf(5, 5)], closeTo(1.75, 1e-3));
      expect(
        cleared.elevation.fold<double>(0, (a, b) => a + b),
        closeTo(original.elevation.fold<double>(0, (a, b) => a + b), 1e-3),
      );
    });

    test('rejects a legacy headerless payload with a usable message', () {
      String? error;
      final parsed = MapPayload.parse('1' * MapGrid.cellCount, onError: (m) => error = m);
      expect(parsed, isNull);
      // Rejected on the missing header, not on the line count. That is the more
      // useful message: "this is not a map file" rather than "wrong length".
      expect(error, contains('Unknown map format'));
    });

    test('rejects an unknown header', () {
      String? error;
      final payload = MapPayload(
        grid: List<bool>.filled(MapGrid.cellCount, true),
        elevation: flatElevations(),
      ).serialize().replaceFirst(MapPayload.header, 'RTSMAP9');

      expect(MapPayload.parse(payload, onError: (m) => error = m), isNull);
      expect(error, contains('Unknown map format'));
    });

    test('round-trips water', () {
      final wet = List<bool>.filled(MapGrid.cellCount, false);
      wet[MapGrid.indexOf(4, 9)] = true;
      wet[MapGrid.indexOf(0, 0)] = true;
      final original = MapPayload(
        grid: walkableWithBlocked(3, 7),
        elevation: flatElevations(),
        water: wet,
      );
      final parsed = MapPayload.parse(original.serialize());
      expect(parsed, isNotNull);
      expect(parsed!.water.length, MapGrid.cellCount);
      expect(parsed.water[MapGrid.indexOf(4, 9)], isTrue);
      expect(parsed.water[MapGrid.indexOf(0, 0)], isTrue);
      expect(parsed.water[MapGrid.indexOf(3, 7)], isFalse);
    });

    test('a payload with no water specified is all dry, and full length', () {
      // The default has to be correctly sized. An empty list would serialise an
      // empty water line that then failed to parse -- which is exactly what a
      // const default could not have avoided.
      final dry = MapPayload(
        grid: walkableWithBlocked(1, 1),
        elevation: flatElevations(),
      );
      expect(dry.water.length, MapGrid.cellCount);
      expect(dry.water.every((w) => !w), isTrue);
      expect(MapPayload.parse(dry.serialize()), isNotNull);
    });

    test('a RTSMAP1 payload still parses, with no water', () {
      final legacy = MapPayload(
        grid: walkableWithBlocked(3, 7),
        elevation: flatElevations(),
      ).serialize();
      // Drop the header and the water line: what RTSMAP1 actually looked like.
      final lines = legacy.split('\n');
      final v1 = '${MapPayload.previousHeader}\n${lines[1]}\n${lines[2]}';

      String? error;
      final parsed = MapPayload.parse(v1, onError: (m) => error = m);
      expect(error, isNull);
      expect(parsed, isNotNull);
      expect(parsed!.grid[MapGrid.indexOf(3, 7)], isFalse);
      expect(parsed.water.length, MapGrid.cellCount);
      expect(parsed.water.every((w) => !w), isTrue);
    });

    test('rejects a water line with characters other than 0 or 1', () {
      String? error;
      final raw =
          '${MapPayload.header}\n${'1' * MapGrid.cellCount}\n'
          '${elevationLine()}\n${'3' * MapGrid.cellCount}';
      expect(MapPayload.parse(raw, onError: (m) => error = m), isNull);
      expect(error, contains('Water contains'));
    });

    test('rejects a short water line', () {
      String? error;
      final raw =
          '${MapPayload.header}\n${'1' * MapGrid.cellCount}\n'
          '${elevationLine()}\n${'0' * (MapGrid.cellCount - 1)}';
      expect(MapPayload.parse(raw, onError: (m) => error = m), isNull);
      expect(error, contains('Water must be exactly'));
    });

    test('rejects a short grid', () {
      String? error;
      final raw =
          '${MapPayload.header}\n${'1' * (MapGrid.cellCount - 1)}\n'
          '${elevationLine()}\n${'0' * MapGrid.cellCount}';
      expect(MapPayload.parse(raw, onError: (m) => error = m), isNull);
      expect(error, contains('Grid must be exactly'));
    });

    test('rejects non-numeric elevation', () {
      String? error;
      final raw =
          '${MapPayload.header}\n${'1' * MapGrid.cellCount}\n'
          '${List.filled(MapGrid.cellCount, 'nope').join(',')}\n'
          '${'0' * MapGrid.cellCount}';
      expect(MapPayload.parse(raw, onError: (m) => error = m), isNull);
      expect(error, contains('not a number'));
    });

    test('rejects a grid containing characters other than 0 or 1', () {
      String? error;
      final raw =
          '${MapPayload.header}\n${('2' * MapGrid.cellCount)}\n'
          '${elevationLine()}\n${'0' * MapGrid.cellCount}';
      expect(MapPayload.parse(raw, onError: (m) => error = m), isNull);
      expect(error, contains('only 0 and 1'));
    });
  });
}
