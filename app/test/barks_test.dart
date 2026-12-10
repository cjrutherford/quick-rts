import 'dart:math';

import 'package:app/src/data/authoring_models.dart';
import 'package:app/src/state/barks.dart';
import 'package:flutter_test/flutter_test.dart';

UnitDefModel def({
  String id = 'vanguard_infantry',
  String name = 'Vanguard Infantry',
  Map<String, List<String>> barks = const {},
}) => UnitDefModel.fromJson({'id': id, 'name': name, 'barks': barks});

void main() {
  group('BarkPicker', () {
    late DateTime now;
    late BarkPicker picker;

    setUp(() {
      now = DateTime(2026, 1, 1);
      picker = BarkPicker(random: Random(7), clock: () => now);
    });

    test('formats with the unit display name', () {
      final d = def(
        barks: {
          'move': ['Moving out.'],
        },
      );
      expect(picker.pick(d, 'move'), 'Vanguard Infantry: Moving out.');
    });

    test('missing barks or missing def yield nothing and do not start cooldown', () {
      final d = def(
        barks: {
          'move': ['Moving out.'],
        },
      );
      expect(picker.pick(null, 'move'), isNull);
      expect(picker.pick(def(), 'move'), isNull);
      expect(picker.pick(d, 'gather'), isNull);
      expect(picker.pick(d, 'move'), isNotNull);
    });

    test('global cooldown blocks until 2.5 s have passed', () {
      final d = def(
        barks: {
          'move': ['A', 'B', 'C'],
          'attack': ['X', 'Y'],
        },
      );
      expect(picker.pick(d, 'move'), isNotNull);
      now = now.add(const Duration(milliseconds: 2400));
      expect(picker.pick(d, 'attack'), isNull);
      now = now.add(const Duration(milliseconds: 150));
      expect(picker.pick(d, 'attack'), isNotNull);
    });

    test('never repeats the previous line for the same unit and order', () {
      final d = def(
        barks: {
          'move': ['A', 'B', 'C'],
        },
      );
      String? prev;
      for (var i = 0; i < 60; i++) {
        now = now.add(const Duration(seconds: 3));
        final line = picker.pick(d, 'move')!;
        expect(line, isNot(prev));
        prev = line;
      }
    });

    test('a single-line pool may repeat', () {
      final d = def(
        barks: {
          'stop': ['Standing by.'],
        },
      );
      expect(picker.pick(d, 'stop'), isNotNull);
      now = now.add(const Duration(seconds: 3));
      expect(picker.pick(d, 'stop'), 'Vanguard Infantry: Standing by.');
    });
  });

  group('cue mapping and parsing', () {
    test('barkKeyForCue maps orders and select only', () {
      expect(barkKeyForCue('order_gather'), 'gather');
      expect(barkKeyForCue('order_stop'), 'stop');
      expect(barkKeyForCue('ui_select'), 'select');
      expect(barkKeyForCue('weapon_fire'), isNull);
      expect(barkKeyForCue('ui_error'), isNull);
    });

    test('parseBarkLines drops blanks and trims', () {
      expect(parseBarkLines('  Go!  \n\n \nHold.\n'), ['Go!', 'Hold.']);
    });

    test('UnitDefModel round-trips barks and tolerates absence/garbage', () {
      final d = def(
        barks: {
          'move': ['A', 'B'],
        },
      );
      final again = UnitDefModel.fromJson(d.toJson());
      expect(again.barks['move'], ['A', 'B']);
      expect(UnitDefModel.fromJson({'id': 'x'}).barks, isEmpty);
      expect(UnitDefModel.fromJson({'id': 'x'}).toJson().containsKey('barks'), isFalse);
      final odd = UnitDefModel.fromJson({
        'id': 'x',
        'barks': {
          'move': ['ok', 3, ' '],
          'hold': 'nope',
        },
      });
      expect(odd.barks, {
        'move': ['ok'],
      });
      expect(d.copyWith(name: 'Z').barks['move'], ['A', 'B']);
    });
  });
}
