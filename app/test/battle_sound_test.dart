@TestOn("vm")
library;

import 'dart:typed_data';
import 'package:app/src/audio/sound_engine.dart';
import 'package:app/src/audio/sound_engine_io.dart';
import 'package:app/src/audio/sound_palette.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  test('camera placement is bounded and old cue batches remain centered', () {
    final cues = AudioCue.parseBatch(
      '[{"kind":"weapon_fire","gain":0.4,"pan":-2},{"kind":"order_move"}]',
    );
    expect(cues.first.pan, -1);
    expect(cues.first.gain, 0.4);
    expect(cues.last.pan, 0);
    expect(cues.last.gain, 1);
  });

  test('the stereo WAV honors gain and puts a left-hand hit on the left', () {
    final samples = Float64List.fromList([0.5, -0.5]);
    final data = ByteData.sublistView(encodeStereoWav(samples, -1, 0.5));
    expect(data.getUint16(22, Endian.little), 2);
    expect(data.getUint32(40, Endian.little), 8);
    expect(data.getInt16(44, Endian.little), closeTo(8192, 1));
    expect(data.getInt16(46, Endian.little), 0);
    expect(data.getInt16(48, Endian.little), closeTo(-8192, 1));
  });

  test('new tactical sounds have headroom, audible energy and a clean tail', () {
    for (final kind in [
      'weapon_fire',
      'weapon_impact',
      'unit_death',
      'victory',
      'deploy',
      'objective',
      'wind_low',
      'wind_high',
      'wind_soft',
    ]) {
      final combat =
          kind == 'weapon_fire' || kind == 'weapon_impact' || kind == 'unit_death';
      for (var faction = 0; faction < (combat ? 3 : 1); faction++) {
        for (final heavy in combat ? [true, false] : [false]) {
          final clip = synthesizeCue(kind, faction, heavy, '');
          final peak = clip.fold<double>(0, (p, v) => v.abs() > p ? v.abs() : p);
          expect(peak, inInclusiveRange(0.01, 0.95), reason: kind);
          expect(clip.last.abs(), lessThan(0.00001), reason: kind);
        }
      }
    }
  });
}
