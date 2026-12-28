import 'dart:convert';
import 'dart:math' as math;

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
    this.pan = 0,
    this.gain = 1,
    this.voice = '',
    this.unit = '',
  });

  final String kind;
  final int alliance;
  final bool heavy;
  final double pan;
  final double gain;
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
            pan: item['pan'] is num ? (item['pan'] as num).toDouble().clamp(-1, 1) : 0,
            gain: item['gain'] is num ? (item['gain'] as num).toDouble().clamp(0, 1) : 1,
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
/// (`weapon_fire`, `weapon_impact`, `unit_death`, `order_move`, `order_attack`, `order_hold`,
/// `order_stop`, `order_gather`, plus UI-raised `ui_select` / `ui_error`,
/// `build_placed`, `unit_trained`, `radio_message`, `victory`, `defeat`) and
/// synthesizes faction-distinct tactical sound effects via WebAudio on the web
/// and pure-Dart PCM WAV synthesis on Linux desktop.
class RtsSoundEngine {
  RtsSoundEngine({
    bool enabled = true,
    double volume = 0.72,
    void Function(String, int, bool, double, String, double)? output,
  }) : _enabled = enabled,
       _output = output ?? backend.playCue,
       _volume = volume.clamp(0.0, 1.0);

  final void Function(String, int, bool, double, String, double) _output;

  bool _enabled;
  bool get enabled => _enabled;
  set enabled(bool value) {
    if (_enabled == value) return;
    _enabled = value;
    if (!value) {
      _lastPlayedMs.clear();
      backend.disposeAudio();
    }
  }

  double _volume;
  final Map<String, int> _lastPlayedMs = <String, int>{};

  String? _weather;
  int _nextGust = 0;
  int _gust = 0;
  final _clock = Stopwatch()..start();

  void unlock() {
    if (enabled) backend.unlockAudio();
  }

  void beginMission(String theme) {
    _weather = switch (theme) {
      'frost' || 'obsidian' => 'wind_high',
      'ashlands' || 'badlands' => 'wind_low',
      _ => 'wind_soft',
    };
    _gust = 0;
    _nextGust = _clock.elapsedMilliseconds + 3200;
    playEvent('deploy');
  }

  /// Sparse, alternating gusts leave room for orders and radio dialogue.
  void battlefieldUpdate() {
    final weather = _weather;
    final now = _clock.elapsedMilliseconds;
    if (weather == null || now < _nextGust) return;
    _nextGust = now + 8700 + (_gust * 1379) % 4700;
    playEvent(weather, pan: _gust.isEven ? -0.32 : 0.32);
    _gust++;
  }

  double get volume => _volume;
  set volume(double value) => _volume = value.clamp(0.0, 1.0);

  /// Plays all events in a JSON array drained from `drainAudioEventsJson()`.
  /// Malformed payloads are ignored so audio can never disrupt the frame loop.
  void playBatchJson(String rawJson) => playCues(AudioCue.parseBatch(rawJson));

  void playCues(Iterable<AudioCue> cues) {
    if (!enabled || _volume <= 0.001) return;
    for (final cue in cues) {
      if (cue.kind == 'engaged') continue; // Voiced on the unit channel.
      playEvent(
        cue.kind,
        alliance: cue.alliance,
        heavy: cue.heavy,
        voice: cue.voice,
        pan: cue.pan,
        gain: cue.gain,
      );
    }
  }

  /// Plays a single synthesized RTS cue with per-category rate limiting so
  /// large battles stay punchy instead of clipping.
  void playEvent(
    String kind, {
    int alliance = 0,
    bool heavy = false,
    String voice = '',
    double pan = 0,
    double gain = 1,
  }) {
    if (!enabled || _volume <= 0.001) return;

    if (gain < 0.045) return;
    final now = _clock.elapsedMilliseconds;
    final combat =
        kind == 'weapon_fire' || kind == 'weapon_impact' || kind == 'unit_death';
    final throttleKey = combat ? '$kind:$alliance:${heavy ? 1 : 0}' : kind;
    final minGapMs = switch (kind) {
      'weapon_fire' => 85,
      'weapon_impact' => 135,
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

    // Preserve stereo direction while keeping distant fights above the wind.
    final level = combat ? math.sqrt(gain) : gain;
    final mix = kind == 'weapon_impact' ? 0.85 : 1.0;
    _output(kind, alliance, heavy, _volume * level * mix, voice, pan);
  }

  void dispose() {
    backend.disposeAudio();
  }
}
