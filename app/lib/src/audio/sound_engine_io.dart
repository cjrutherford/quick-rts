import 'dart:io';
import 'dart:math' as math;
import 'dart:typed_data';

import 'sound_palette.dart';

String? _playerBin;
bool _playerProbed = false;
int _activeProcesses = 0;
final _samples = <String, Float64List>{};
final Map<String, String> _wavCache = <String, String>{};

bool get _isHeadlessTest =>
    Platform.environment.containsKey('FLUTTER_TEST') ||
    Platform.environment.containsKey('CI');

/// Detects a standard Linux audio CLI (`pw-play`, `paplay`, `aplay`) once.
/// Returns null silently in headless containers so tests and cleanroom checks
/// never fail or spam stderr.
String? _detectPlayer() {
  if (_playerProbed) return _playerBin;
  _playerProbed = true;
  if (_isHeadlessTest || !Platform.isLinux) return null;
  for (final candidate in const ['pw-play', 'paplay', 'aplay']) {
    try {
      final res = Process.runSync('which', [candidate]);
      if (res.exitCode == 0) {
        _playerBin = candidate;
        return _playerBin;
      }
    } catch (_) {}
  }
  return null;
}

String? _ensureWavFile(
  String kind,
  int alliance,
  bool heavy,
  String voice,
  double pan,
  double gain,
) {
  final bin = (pan.clamp(-1, 1) * 4).round();
  final level = (gain * 32).round().clamp(1, 32);
  final cue = cueKey(kind, alliance, heavy, voice);
  final key = '${cue}_${bin}_$level';
  final existing = _wavCache[key];
  if (existing != null && File(existing).existsSync()) return existing;

  final dir = Directory('${Directory.systemTemp.path}/quick_rts_sfx_v4');
  if (!dir.existsSync()) {
    dir.createSync(recursive: true);
  }
  final path = '${dir.path}/$key.wav';
  if (!File(path).existsSync()) {
    final samples = _samples.putIfAbsent(
      cue,
      () => synthesizeCue(kind, alliance, heavy, voice),
    );
    File(path).writeAsBytesSync(encodeStereoWav(samples, bin / 4, level / 32));
  }
  _wavCache[key] = path;
  return path;
}

Uint8List encodeStereoWav(Float64List samples, double pan, double gain) {
  final dataBytes = samples.length * 4;
  final buf = ByteData(44 + dataBytes);
  void writeAscii(int offset, String s) {
    for (int i = 0; i < s.length; i++) {
      buf.setUint8(offset + i, s.codeUnitAt(i));
    }
  }

  writeAscii(0, 'RIFF');
  buf.setUint32(4, 36 + dataBytes, Endian.little);
  writeAscii(8, 'WAVE');
  writeAscii(12, 'fmt ');
  buf.setUint32(16, 16, Endian.little);
  buf.setUint16(20, 1, Endian.little); // PCM
  buf.setUint16(22, 2, Endian.little); // stereo
  buf.setUint32(24, sampleRate, Endian.little);
  buf.setUint32(28, sampleRate * 4, Endian.little);
  buf.setUint16(32, 4, Endian.little);
  buf.setUint16(34, 16, Endian.little);
  writeAscii(36, 'data');
  buf.setUint32(40, dataBytes, Endian.little);

  final left = math.sqrt((1 - pan) * 0.5) * gain;
  final right = math.sqrt((1 + pan) * 0.5) * gain;
  for (int i = 0; i < samples.length; i++) {
    final s = (samples[i].clamp(-1.0, 1.0) * 32767.0).round();
    buf.setInt16(44 + i * 4, (s * left).round(), Endian.little);
    buf.setInt16(46 + i * 4, (s * right).round(), Endian.little);
  }
  return buf.buffer.asUint8List();
}

void playCue(
  String kind,
  int alliance,
  bool heavy,
  double volume, [
  String voice = '',
  double pan = 0,
]) {
  final player = _detectPlayer();
  if (player == null || _activeProcesses >= 6) return;
  if (_activeProcesses >= 4 &&
      (kind == 'weapon_fire' || kind == 'weapon_impact' || kind == 'unit_death')) {
    return;
  }
  final path = _ensureWavFile(
    kind,
    alliance,
    heavy,
    voice,
    pan,
    player == 'aplay' ? volume : 1,
  );
  if (path == null) return;

  final args = switch (player) {
    'aplay' => ['-q', path],
    'paplay' => ['--volume=${(volume * 65536).round().clamp(1, 65536)}', path],
    'pw-play' => ['--volume', volume.toStringAsFixed(2), path],
    _ => [path],
  };

  _activeProcesses++;
  Process.start(player, args)
      .then((proc) {
        proc.exitCode.whenComplete(() {
          if (_activeProcesses > 0) _activeProcesses--;
        });
      })
      .catchError((_) {
        if (_activeProcesses > 0) _activeProcesses--;
      });
}

void unlockAudio() {}

void disposeAudio() {}
