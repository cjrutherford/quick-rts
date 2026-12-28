@TestOn('browser')
library;

import 'dart:js_interop';
import 'dart:js_interop_unsafe';

import 'package:app/src/audio/mission_voice.dart';
import 'package:app/src/audio/voice_clips.dart';
import 'package:app/src/engine/game_engine.dart';
import 'package:app/src/state/radio.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:web/web.dart' as web;

void main() {
  test(
    'captions wait for playback, stay through long takes and follow the audio queue',
    () {
      final proto =
          (globalContext['HTMLMediaElement'] as JSObject)['prototype'] as JSObject;
      final play = proto['play'];
      final players = <web.HTMLAudioElement>[];
      proto['play'] = ((web.HTMLAudioElement player) {
        players.add(player);
        return Future<JSAny?>.value(null).toJS;
      }).toJSCaptureThis;
      addTearDown(() => proto['play'] = play);
      var now = DateTime(2026);
      final desk = RadioDesk(clock: () => now);
      final voice = MissionVoice(radio: desk);
      addTearDown(voice.stop);
      const alert = 'Flank attack from the northwest';
      const reaction =
          '[Scout Lyric] West lamp\'s burning. That\'s my brother\'s awful knot on the handle. He made it this far.';
      const won = ObjectiveView(
        label: 'West',
        complete: true,
        fraction: 1,
        detail: '',
        reaction: reaction,
      );
      voice.start([]);
      voice.acknowledge('vanguard_tank', 'Tracks rolling.');
      voice.update([won], alert, 'PLAYING');
      expect(desk.current, isNull);
      expect(desk.log.map((c) => c.text), [RadioCall(reaction).text, alert]);
      players.first.dispatchEvent(web.Event('ended'));
      expect(desk.current, isNull);
      players[1].dispatchEvent(web.Event('playing'));
      expect(desk.current?.speaker, 'Scout Lyric');
      now = now.add(const Duration(seconds: 20));
      desk.tick();
      expect(desk.current?.text, RadioCall(reaction).text);
      players[1].dispatchEvent(web.Event('ended'));
      expect(desk.current, isNull);
      players[2].dispatchEvent(web.Event('playing'));
      expect(desk.current?.text, alert);
      voice.update([won], '[Chief Rowan] Incoming.', 'PLAYING');
      voice.toggle([won]);
      players[2].dispatchEvent(web.Event('ended'));
      now = now.add(const Duration(seconds: 6));
      desk.tick();
      expect(desk.current?.text, 'Incoming.');
      expect(players, hasLength(3));
    },
  );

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

  test('radio and unit replies take turns and mute cancels pending dialogue', () {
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
    expect(players, hasLength(1));
    players.first.dispatchEvent(web.Event('ended'));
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
    voice.update(const [], 'Flank attack from the northwest', 'PLAYING');
    expect(players, hasLength(2));
    players.last.dispatchEvent(web.Event('ended'));
    expect(players, hasLength(3));
    voice.update(const [], 'Flank attack from the northwest', 'PLAYING');
    voice.toggle(const []);
    expect(paused, [players.last]);
    players.last.dispatchEvent(web.Event('ended'));
    expect(players, hasLength(3));
  });
  test('speech fallback holds the channel until it ends or is cancelled', () {
    final synth = web.window.speechSynthesis;
    final speak = synth['speak'];
    final cancel = synth['cancel'];
    final lines = <web.SpeechSynthesisUtterance>[];
    addTearDown(() {
      synth['speak'] = speak;
      synth['cancel'] = cancel;
    });
    synth['speak'] = ((web.SpeechSynthesisUtterance line) => lines.add(line)).toJS;
    synth['cancel'] = (() {}).toJS;
    final voice = MissionVoice();
    voice.narrate('First test line.\n\nSecond test line.');
    voice.acknowledge('scout', 'Transient reply.');
    expect(lines.map((l) => l.text), ['First test line.']);
    lines.first.dispatchEvent(web.Event('end'));
    expect(lines.last.text, 'Second test line.');
    voice.stop();
    voice.narrate('New briefing.');
    lines[1].dispatchEvent(web.Event('end'));
    voice.acknowledge('scout', 'Stale reply.');
    expect(lines, hasLength(3));
    voice.stop();
  });
}
