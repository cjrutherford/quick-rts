import 'dart:async';
import 'dart:js_interop';
import 'dart:typed_data';

import 'package:web/web.dart' as web;

import 'sound_palette.dart';

web.AudioContext? _context;
WebCueMixer? _mixer;
final _battle = _BattleClips();

/// Use the same direct media output as spoken lines, independent of the
/// Web Audio graph. Reserve a pair of players per effect so volleys cannot
/// starve explosions or create an unbounded number of media decoders.
class _BattleClips {
  final _players = <String, List<web.HTMLAudioElement>>{};
  final _failed = <String>{};

  web.HTMLAudioElement _create(String name) => web.HTMLAudioElement()
    ..preload = 'auto'
    ..src = 'sfx/$name.wav';

  void prepare() {
    if (_players.isNotEmpty) return;
    for (final name in ['burst', 'cannon', 'beam', 'swarm', 'destruction']) {
      _players[name] = [_create(name)];
    }
  }

  bool play(String kind, int side, bool heavy, double volume) {
    final name = switch (kind) {
      'unit_death' => 'destruction',
      'weapon_fire' when heavy => 'cannon',
      'weapon_fire' when side == 1 => 'swarm',
      'weapon_fire' when side == 2 => 'beam',
      'weapon_fire' => 'burst',
      _ => null,
    };
    if (name == null || _failed.contains(name)) return false;
    prepare();
    final pool = _players[name]!;
    var player = pool.where((p) => p.paused || p.ended).firstOrNull;
    if (player == null) {
      if (pool.length >= 2) return true;
      player = _create(name);
      pool.add(player);
    }
    player.volume = volume.clamp(0.0, 1.0);
    if (player.ended || player.currentTime > 0) player.currentTime = 0;
    unawaited(_start(player, name));
    return true;
  }

  Future<void> _start(web.HTMLAudioElement player, String name) async {
    try {
      await player.play().toDart;
    } catch (_) {
      // Leave the synthesized layer at full level if an asset is unavailable.
      if (player.error != null && _players[name]?.contains(player) == true) {
        _failed.add(name);
      }
    }
  }

  void clear() {
    for (final pool in _players.values) {
      for (final player in pool) {
        player.pause();
      }
    }
    _players.clear();
    _failed.clear();
  }
}

web.AudioContext _readyContext() {
  if (_context?.state == 'closed') {
    _context = null;
    _mixer = null;
  }
  final context = _context ??= web.AudioContext();
  if (context.state == 'suspended' || context.state == 'interrupted') {
    context.resume();
  }
  return context;
}

/// Called synchronously from the deployment gesture, before loading the map.
void unlockAudio() {
  try {
    _battle.prepare();
    _readyContext();
  } catch (_) {
    // Browsers without Web Audio can still play the mission.
  }
}

/// Reuse the desktop samples. Only gain and stereo position vary by listener.
void playCue(
  String kind,
  int alliance,
  bool heavy,
  double volume, [
  String voice = '',
  double pan = 0,
]) {
  var layered = false;
  try {
    layered = _battle.play(kind, alliance, heavy, volume);
  } catch (_) {
    // A browser without media playback can still use Web Audio.
  }
  try {
    final context = _readyContext();
    final mixer = _mixer ??= WebCueMixer(context);
    // Keep direction in the stereo layer and leave room for the recorded hit.
    mixer.play(kind, alliance, heavy, layered ? volume * 0.45 : volume, voice, pan);
  } catch (_) {
    // Audio may be unavailable until the first user gesture.
  }
}

void disposeAudio() {
  _battle.clear();
  _mixer = null;
  _context?.close();
  _context = null;
}

/// Live playback and offline browser tests share the complete signal path.
class WebCueMixer {
  WebCueMixer(this.context);

  final web.BaseAudioContext context;
  final _buffers = <String, web.AudioBuffer>{};
  web.DynamicsCompressorNode? _limiter;

  void play(
    String kind,
    int alliance,
    bool heavy,
    double volume,
    String voice,
    double pan,
  ) {
    final limiter = _limiter ??= (context.createDynamicsCompressor()
      ..threshold.value = -8
      ..ratio.value = 4
      ..connect(context.destination));
    final buffer = _buffers.putIfAbsent(cueKey(kind, alliance, heavy, voice), () {
      final samples = synthesizeCue(kind, alliance, heavy, voice);
      return context.createBuffer(1, samples.length, sampleRate)
        ..copyToChannel(Float32List.fromList(samples).toJS, 0);
    });
    final panner = context.createStereoPanner()..pan.value = pan;
    final gain = context.createGain()..gain.value = volume;
    final source = context.createBufferSource()..buffer = buffer;
    source.connect(gain);
    gain.connect(panner);
    panner.connect(limiter);
    source.start();
  }
}
