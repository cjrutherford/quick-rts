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

  test('explains the reason on start and once per unlock', () {
    ObjectiveView order(String reason, String detail) => ObjectiveView(
      label: 'Order',
      complete: false,
      fraction: 0,
      detail: detail,
      stakes: reason,
    );
    final first = order('Warn the trucks.', '0/2');
    voice.start([first, order('Save the surgeons.', 'waiting')]);
    final active = [first, order('Save the surgeons.', '0/3')];
    voice.update(active, '', 'PLAYING');
    voice.update(active, '', 'PLAYING');
    expect(calls, ['Warn the trucks.', 'Save the surgeons.']);
  });

  test('full briefing cancels on chapter change and hands off to orders', () {
    voice.narrate('Story.\n\nOrders.\n\nSupport.');
    voice.narrate('New chapter.');
    voice.start([objective('Cross', '0/2')]);
    voice.stopNarration();
    expect(calls, [
      'Story.',
      'Orders.',
      'Support.',
      'cancel',
      'New chapter.',
      'cancel',
      'Orders. Cross.',
    ]);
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
    expect(calls.sublist(4), ['cancel', 'Victory.']);
  });

  test('the winning reaction replaces queued orders and plays only once', () {
    voice.start([objective('Escort', '0/2')]);
    const won = [
      ObjectiveView(
        label: 'Escort',
        detail: '2/2',
        fraction: 1,
        complete: true,
        reaction: '[Convoy Lead] All trucks clear.',
      ),
    ];
    voice.update(won, 'late', 'VICTORY');
    voice.update(won, '', 'VICTORY');
    expect(calls, ['Orders. Escort.', 'cancel', 'All trucks clear.']);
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
