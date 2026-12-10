import 'package:app/src/audio/sound_engine.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  group('RtsSoundEngine', () {
    test('parses valid Rust audio event batches and ignores malformed JSON', () {
      final engine = RtsSoundEngine();
      expect(engine.enabled, isTrue);

      // Should cleanly process every supported cue without throwing in headless tests.
      expect(
        () => engine.playBatchJson(
          '[{"kind":"weapon_fire","alliance":0,"heavy":false},'
          '{"kind":"weapon_fire","alliance":0,"heavy":true},'
          '{"kind":"weapon_fire","alliance":1,"heavy":false},'
          '{"kind":"weapon_fire","alliance":2,"heavy":true},'
          '{"kind":"unit_death","alliance":1,"heavy":false},'
          '{"kind":"unit_death","alliance":2,"heavy":true},'
          '{"kind":"order_move","alliance":0,"heavy":false},'
          '{"kind":"order_attack","alliance":0,"heavy":false},'
          '{"kind":"order_hold","alliance":0,"heavy":false},'
          '{"kind":"build_placed","alliance":0,"heavy":true},'
          '{"kind":"unit_trained","alliance":0,"heavy":false},'
          '{"kind":"radio_message","alliance":0,"heavy":false},'
          '{"kind":"victory","alliance":0,"heavy":false},'
          '{"kind":"defeat","alliance":0,"heavy":false}]',
        ),
        returnsNormally,
      );

      // Malformed / empty batches must never throw.
      expect(() => engine.playBatchJson(''), returnsNormally);
      expect(() => engine.playBatchJson('[]'), returnsNormally);
      expect(() => engine.playBatchJson('{not json'), returnsNormally);
      expect(() => engine.playBatchJson('{"not":"a list"}'), returnsNormally);

      engine.enabled = false;
      expect(engine.enabled, isFalse);
      expect(() => engine.playEvent('weapon_fire'), returnsNormally);
      engine.dispose();
    });
  });

  group('AudioCue.parseBatch', () {
    test('tolerates missing voice/unit and reads them when present', () {
      final cues = AudioCue.parseBatch(
        '[{"kind":"order_move","alliance":0,"heavy":false},'
        '{"kind":"order_stop","alliance":0,"heavy":false,'
        '"voice":"swarm","unit":"swarm_mite"},'
        '{"kind":"","alliance":0},"junk",{"kind":"order_hold"}]',
      );
      expect(cues.map((c) => c.kind), ['order_move', 'order_stop', 'order_hold']);
      expect(cues[0].voice, '');
      expect(cues[0].unit, '');
      expect(cues[1].voice, 'swarm');
      expect(cues[1].unit, 'swarm_mite');
      expect(cues[2].alliance, 0);
    });

    test('malformed payloads yield no cues', () {
      expect(AudioCue.parseBatch(''), isEmpty);
      expect(AudioCue.parseBatch('{bad'), isEmpty);
      expect(AudioCue.parseBatch('{"a":1}'), isEmpty);
    });

    test('voiced, ui and new order cues play without throwing', () {
      final engine = RtsSoundEngine();
      for (final kind in [
        'order_move',
        'order_attack',
        'order_gather',
        'order_stop',
        'order_hold',
        'ui_select',
        'ui_error',
      ]) {
        for (final voice in ['', 'vanguard', 'swarm', 'obsidian']) {
          expect(() => engine.playEvent(kind, voice: voice), returnsNormally);
        }
      }
    });
  });
}
