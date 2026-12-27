@TestOn('browser')
library;

import 'dart:js_interop';
import 'dart:js_interop_unsafe';

import 'package:app/src/audio/sound_engine.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:web/web.dart' as web;

void main() {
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
      '[{"kind":"weapon_fire","gain":0.22,"pan":0.85},{"kind":"unit_death","alliance":1,"heavy":true},{"kind":"engaged"}]',
    );
    expect(sources, hasLength(2));
    for (final source in sources) {
      expect(source.buffer!.getChannelData(0).toDart.any((v) => v.abs() > 0.1), isTrue);
    }
    sound.enabled = false;
    sound.playEvent('weapon_fire', alliance: 2);
    expect(sources, hasLength(2));
  });
}
