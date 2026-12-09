import 'dart:convert';

import 'sound_engine_stub.dart'
    if (dart.library.js_interop) 'sound_engine_web.dart'
    if (dart.library.io) 'sound_engine_io.dart'
    as backend;

/// Cross-platform zero-dependency procedural RTS audio engine.
///
/// Consumes structured `AudioEvent` batches drained from the Rust simulation
/// (`weapon_fire`, `unit_death`, `order_move`, `order_attack`, `order_hold`,
/// `build_placed`, `unit_trained`, `radio_message`, `victory`, `defeat`) and
/// synthesizes faction-distinct tactical sound effects via WebAudio on the web
/// and pure-Dart PCM WAV synthesis on Linux desktop.
class RtsSoundEngine {
  RtsSoundEngine({this.enabled = true, double volume = 0.72})
    : _volume = volume.clamp(0.0, 1.0);

  bool enabled;
  double _volume;
  final Map<String, int> _lastPlayedMs = <String, int>{};

  double get volume => _volume;
  set volume(double value) => _volume = value.clamp(0.0, 1.0);

  /// Plays all events in a JSON array drained from `drainAudioEventsJson()`.
  /// Malformed payloads are ignored so audio can never disrupt the frame loop.
  void playBatchJson(String rawJson) {
    if (!enabled || _volume <= 0.001) return;
    if (rawJson.isEmpty || rawJson == '[]') return;
    try {
      final decoded = jsonDecode(rawJson);
      if (decoded is! List) return;
      for (final item in decoded) {
        if (item is! Map) continue;
        final kind = item['kind']?.toString() ?? '';
        if (kind.isEmpty) continue;
        final alliance = (item['alliance'] as num?)?.toInt() ?? 0;
        final heavy = item['heavy'] == true;
        playEvent(kind, alliance: alliance, heavy: heavy);
      }
    } catch (_) {
      // Never let a malformed audio payload interrupt gameplay.
    }
  }

  /// Plays a single synthesized RTS cue with per-category rate limiting so
  /// large battles stay punchy instead of clipping.
  void playEvent(String kind, {int alliance = 0, bool heavy = false}) {
    if (!enabled || _volume <= 0.001) return;

    final now = DateTime.now().millisecondsSinceEpoch;
    final throttleKey = kind == 'weapon_fire'
        ? '$kind:$alliance:${heavy ? 1 : 0}'
        : kind == 'unit_death'
        ? '$kind:${heavy ? 1 : 0}'
        : kind;
    final minGapMs = switch (kind) {
      'weapon_fire' => 85,
      'unit_death' => 95,
      'order_move' || 'order_attack' || 'order_hold' => 45,
      'radio_message' => 250,
      'victory' || 'defeat' => 1000,
      _ => 60,
    };
    final prev = _lastPlayedMs[throttleKey];
    if (prev != null && now - prev < minGapMs) {
      return;
    }
    _lastPlayedMs[throttleKey] = now;

    backend.playCue(kind, alliance, heavy, _volume);
  }

  void dispose() {
    backend.disposeAudio();
  }
}
