import 'package:app/src/audio/mission_voice.dart';
import 'package:app/src/engine/game_engine.dart';
import 'package:flutter_test/flutter_test.dart';

ObjectiveView objective(String name, String detail, {bool done = false}) =>
    ObjectiveView(label: name, complete: done, fraction: done ? 1 : 0, detail: detail);

void main() {
  late MissionVoice voice;
  late List<String> calls;
  setUp(() {
    calls = [];
    voice = MissionVoice(speak: calls.add, cancel: () => calls.add('cancel'));
  });

  test('speaks orders, radio, completion and activation once per transition', () {
    final start = [objective('Escort', '0/2'), objective('Defend (45s)', 'waiting')];
    voice.start(start);
    voice.update(start, '[Scout] Contact!', 'PLAYING');
    final arrived = [
      objective('Escort', '2/2', done: true),
      objective('Defend (45s)', '1s / 45s'),
    ];
    voice.update(arrived, '', 'PLAYING');
    voice.update(arrived, '', 'PLAYING');
    expect(calls, [
      'Orders. Escort.',
      'Contact!',
      'Objective complete. Escort.',
      'New objective. Defend (45 seconds).',
    ]);
    voice.update(arrived, 'late', 'VICTORY');
    voice.update(arrived, '', 'VICTORY');
    expect(calls.sublist(4), ['cancel', 'Victory. All objectives complete.']);
  });

  test('mute, restart, convoy loss and leaving clear obsolete orders', () {
    final start = [objective('Escort', '0/2')];
    voice.start(start);
    voice.toggle(start);
    voice.update(start, 'Do not speak', 'PLAYING');
    voice.start(start);
    voice.toggle(start);
    voice.update([objective('Escort', 'convoy lost')], '', 'DEFEAT');
    expect(calls, [
      'Orders. Escort.',
      'cancel',
      'Orders. Escort.',
      'cancel',
      'Convoy lost. Mission failed.',
    ]);
    voice.start(start);
    voice.stop();
    voice.update(start, 'Stale radio', 'PLAYING');
    expect(calls.last, 'cancel');
  });
}
