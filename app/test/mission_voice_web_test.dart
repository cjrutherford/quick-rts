@TestOn('browser')
library;

import 'dart:js_interop';
import 'dart:js_interop_unsafe';

import 'package:app/src/audio/mission_voice.dart';
import 'package:app/src/audio/voice_clips.dart';
import 'package:app/src/engine/game_engine.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:web/web.dart' as web;

void main() {
  test('Chrome receives spoken orders and cancels them on mute', () {
    final synth = web.window.speechSynthesis;
    final calls = <String>[];
    final speak = synth['speak'];
    final cancel = synth['cancel'];
    addTearDown(() {
      synth['speak'] = speak;
      synth['cancel'] = cancel;
    });
    synth['speak'] = ((web.SpeechSynthesisUtterance utterance) {
      calls.add(utterance.text);
    }).toJS;
    synth['cancel'] = (() {
      calls.add('cancel');
    }).toJS;

    final voice = MissionVoice();
    const orders = [
      ObjectiveView(label: 'Hold the pass', complete: false, fraction: 0, detail: ''),
    ];
    voice.start(orders);
    voice.toggle(orders);
    voice.update(orders, 'Wave 1', 'PLAYING');
    expect(calls, ['Orders. Hold the pass.', 'cancel']);
  });

  test('campaign radio and move replies use their bundled clips and mute together', () {
    final proto =
        (globalContext['HTMLMediaElement'] as JSObject)['prototype'] as JSObject;
    final play = proto['play'];
    final pause = proto['pause'];
    final players = <web.HTMLAudioElement>[];
    final paused = <web.HTMLAudioElement>[];
    addTearDown(() {
      proto['play'] = play;
      proto['pause'] = pause;
    });
    proto['play'] = ((web.HTMLAudioElement player) {
      players.add(player);
      return Future<JSAny?>.value(null).toJS;
    }).toJSCaptureThis;
    proto['pause'] = ((web.HTMLAudioElement player) {
      paused.add(player);
    }).toJSCaptureThis;
    final voice = MissionVoice();
    voice.start(const []);
    voice.update(const [], 'Flank attack from the northwest', 'PLAYING');
    voice.acknowledge('vanguard_tank', 'Tracks rolling.');
    expect(players, hasLength(2));
    expect(
      players.first.src,
      endsWith("/${voiceClips['Flank attack from the northwest']}.mp3"),
    );
    expect(
      players.last.src,
      endsWith("/${voiceClips['vanguard_tank|Tracks rolling.']}.mp3"),
    );
    expect(players.first.volume, lessThan(players.last.volume));
    voice.toggle(const []);
    expect(paused, containsAll(players));
  });
}
