import 'dart:convert';

import 'sound_engine_stub.dart'
    if (dart.library.js_interop) 'sound_engine_web.dart'
    if (dart.library.io) 'sound_engine_io.dart'
    as backend;

/// One structured cue drained from the engine (or raised by the UI).
///
/// [voice] (`vanguard` | `swarm` | `obsidian`) and [unit] (definition id) are
/// only present on order acknowledgements; older payloads omit them and parse
/// as empty strings.
class AudioCue {
  const AudioCue(
    this.kind, {
    this.alliance = 0,
    this.heavy = false,
    this.voice = '',
    this.unit = '',
  });

  final String kind;
  final int alliance;
  final bool heavy;
  final String voice;
  final String unit;

  /// Tolerant parse of a `drainAudioEventsJson()` payload: malformed input or
  /// entries yield nothing rather than throwing.
  static List<AudioCue> parseBatch(String rawJson) {
    if (rawJson.isEmpty || rawJson == '[]') return const [];
    try {
      final decoded = jsonDecode(rawJson);
      if (decoded is! List) return const [];
      final out = <AudioCue>[];
      for (final item in decoded) {
        if (item is! Map) continue;
        final kind = item['kind']?.toString() ?? '';
        if (kind.isEmpty) continue;
        out.add(
          AudioCue(
            kind,
            alliance: (item['alliance'] as num?)?.toInt() ?? 0,
            heavy: item['heavy'] == true,
            voice: item['voice']?.toString() ?? '',
            unit: item['unit']?.toString() ?? '',
          ),
        );
      }
      return out;
    } catch (_) {
      return const [];
    }
  }
}

/// Cross-platform zero-dependency procedural RTS audio engine.
///
/// Consumes structured `AudioEvent` batches drained from the Rust simulation
/// (`weapon_fire`, `unit_death`, `order_move`, `order_attack`, `order_hold`,
/// `order_stop`, `order_gather`, plus UI-raised `ui_select` / `ui_error`,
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
  void playBatchJson(String rawJson) => playCues(AudioCue.parseBatch(rawJson));

  void playCues(Iterable<AudioCue> cues) {
    if (!enabled || _volume <= 0.001) return;
    for (final cue in cues) {
      playEvent(cue.kind, alliance: cue.alliance, heavy: cue.heavy, voice: cue.voice);
    }
  }

  /// Plays a single synthesized RTS cue with per-category rate limiting so
  /// large battles stay punchy instead of clipping.
  void playEvent(String kind, {int alliance = 0, bool heavy = false, String voice = ''}) {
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
      'order_move' ||
      'order_attack' ||
      'order_hold' ||
      'order_stop' ||
      'order_gather' => 45,
      'ui_select' || 'ui_error' => 80,
      'radio_message' => 250,
      'victory' || 'defeat' => 1000,
      _ => 60,
    };
    final prev = _lastPlayedMs[throttleKey];
    if (prev != null && now - prev < minGapMs) {
      return;
    }
    _lastPlayedMs[throttleKey] = now;

    backend.playCue(kind, alliance, heavy, _volume, voice);
  }

  void dispose() {
    backend.disposeAudio();
  }
}
