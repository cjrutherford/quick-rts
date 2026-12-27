import 'dart:js_interop';
import 'dart:typed_data';

import 'package:web/web.dart' as web;

import 'sound_palette.dart';

web.AudioContext? _context;
final _buffers = <String, web.AudioBuffer>{};
web.DynamicsCompressorNode? _limiter;

web.AudioContext _readyContext() {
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
    final limiter = _limiter ??= (context.createDynamicsCompressor()
      ..threshold.value = -12
      ..ratio.value = 5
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
  } catch (_) {
    // Audio may be unavailable until the first user gesture.
  }
}

void disposeAudio() {
  _buffers.clear();
  _limiter = null;
  _context?.close();
  _context = null;
}
