@TestOn('browser')
library;

import 'dart:js_interop';
import 'dart:js_interop_unsafe';

import 'package:app/src/audio/sound_engine.dart';
import 'package:app/src/audio/sound_engine_web.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:web/web.dart' as web;

void main() {
  test('combat reaches the stereo output at a distance in Chrome', () async {
    for (final kind in ['weapon_fire', 'weapon_impact', 'unit_death']) {
      final context = web.OfflineAudioContext(2.toJS, 48000, 48000);
      final mixer = WebCueMixer(context);
      final sound = RtsSoundEngine(output: mixer.play);
      sound.playCues([AudioCue(kind, gain: 0.22, pan: -0.75)]);
      final output = await context.startRendering().toDart;
      double power(int channel) =>
          output
              .getChannelData(channel)
              .toDart
              .fold<double>(0, (sum, sample) => sum + sample * sample) /
          output.length;
      final left = power(0);
      expect(left, greaterThan(0.0001), reason: '$kind is below -40 dB RMS');
      expect(left, greaterThan(power(1) * 2), reason: '$kind lost stereo direction');
    }
  });

  test('Chrome schedules non-silent combat buffers and respects mute', () {
    final proto =
        (globalContext['AudioBufferSourceNode'] as JSObject)['prototype'] as JSObject;
    final start = proto['start'] as JSFunction;
    final sources = <web.AudioBufferSourceNode>[];
    final sound = RtsSoundEngine();
    addTearDown(() {
      proto['start'] = start;
      sound.dispose();
    });
    proto['start'] = ((web.AudioBufferSourceNode source) {
      sources.add(source);
      start.callAsFunction(source);
    }).toJSCaptureThis;
    sound.unlock();
    sound.playBatchJson(
      '[{"kind":"weapon_fire","gain":0.22,"pan":0.85},{"kind":"weapon_impact"},{"kind":"unit_death","alliance":1,"heavy":true},{"kind":"engaged"}]',
    );
    expect(sources, hasLength(3));
    for (final source in sources) {
      expect(source.buffer!.getChannelData(0).toDart.any((v) => v.abs() > 0.1), isTrue);
    }
    sound.enabled = false;
    sound.playEvent('weapon_fire', alliance: 2);
    expect(sources, hasLength(3));
  });
}
