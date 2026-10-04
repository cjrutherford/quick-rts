import 'package:app/src/coords.dart';
import 'package:app/src/map_payload.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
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
      expect(error, contains('3 lines'));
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

    test('rejects a short grid', () {
      String? error;
      final raw =
          '${MapPayload.header}\n${'1' * (MapGrid.cellCount - 1)}\n${'0.0' * MapGrid.cellCount}';
      expect(MapPayload.parse(raw, onError: (m) => error = m), isNull);
      expect(error, contains('Grid must be exactly'));
    });

    test('rejects non-numeric elevation', () {
      String? error;
      final raw =
          '${MapPayload.header}\n${'1' * MapGrid.cellCount}\n'
          '${List.filled(MapGrid.cellCount, 'nope').join(',')}';
      expect(MapPayload.parse(raw, onError: (m) => error = m), isNull);
      expect(error, contains('not a number'));
    });

    test('rejects a grid containing characters other than 0 or 1', () {
      String? error;
      final raw =
          '${MapPayload.header}\n${('2' * MapGrid.cellCount)}\n'
          '${'0.0' * MapGrid.cellCount}';
      expect(MapPayload.parse(raw, onError: (m) => error = m), isNull);
      expect(error, contains('only 0 and 1'));
    });
  });
}
