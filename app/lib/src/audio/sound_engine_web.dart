import 'dart:js_interop';
import 'dart:typed_data';

import 'package:web/web.dart' as web;

import 'sound_palette.dart';

web.AudioContext? _context;
WebCueMixer? _mixer;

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
  try {
    final context = _readyContext();
    final mixer = _mixer ??= WebCueMixer(context);
    mixer.play(kind, alliance, heavy, volume, voice, pan);
  } catch (_) {
    // Audio may be unavailable until the first user gesture.
  }
}

void disposeAudio() {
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
