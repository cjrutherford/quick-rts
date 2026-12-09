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
}
