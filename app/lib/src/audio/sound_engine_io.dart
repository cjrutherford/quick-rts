import 'dart:io';
import 'dart:math' as math;
import 'dart:typed_data';

const int _sampleRate = 22050;
String? _playerBin;
bool _playerProbed = false;
int _activeProcesses = 0;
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

String _cueKey(String kind, int alliance, bool heavy, String voice) {
  if (kind.startsWith('order_') && voice.isNotEmpty) return '${kind}_$voice';
  if (kind == 'weapon_fire') return 'fire_${alliance}_${heavy ? 1 : 0}';
  if (kind == 'unit_death') return 'death_${heavy ? 1 : 0}';
  return kind;
}

String? _ensureWavFile(String kind, int alliance, bool heavy, String voice) {
  final key = _cueKey(kind, alliance, heavy, voice);
  final existing = _wavCache[key];
  if (existing != null && File(existing).existsSync()) return existing;

  final dir = Directory('${Directory.systemTemp.path}/quick_rts_sfx_v2');
  if (!dir.existsSync()) {
    dir.createSync(recursive: true);
  }
  final path = '${dir.path}/$key.wav';
  if (!File(path).existsSync()) {
    final samples = _synthesizeCue(kind, alliance, heavy, voice);
    File(path).writeAsBytesSync(_encodeWav16(samples), flush: true);
  }
  _wavCache[key] = path;
  return path;
}

/// Faction-voiced order acknowledgement, or null for the default sound.
/// Vanguard = radio click + chirp, Swarm = rapid irregular chittering,
/// Obsidian = crystal chime with harmonics.
Float64List? _voicedOrder(String kind, String voice) {
  Float64List chime(double f, double dur, double gain, double delay) => _delayed(
    delay,
    _mix([
      _sweep(dur, f, f, gain),
      _sweep(dur * 0.8, f * 2, f * 2, gain * 0.45),
      _sweep(dur * 0.6, f * 3, f * 3, gain * 0.22),
    ]),
  );
  Float64List pips(
    List<double> freqs,
    List<double> delays,
    double dur,
    double gain, {
    bool saw = false,
  }) => _mix([
    for (int i = 0; i < freqs.length; i++)
      _delayed(delays[i], _sweep(dur, freqs[i], freqs[i] * 1.06, gain, saw: saw)),
  ]);
  Float64List chirp(Float64List click, List<Float64List> notes) =>
      _mix([click, ...notes]);

  switch (voice) {
    case 'vanguard':
      final click = _noiseBurst(0.02, 0.22, lpAlpha: 0.6);
      return switch (kind) {
        'order_move' => chirp(click, [
          _delayed(0.025, _sweep(0.05, 700, 900, 0.22, square: true)),
        ]),
        'order_attack' => chirp(click, [
          _delayed(0.025, _sweep(0.045, 600, 900, 0.22, square: true)),
          _delayed(0.08, _sweep(0.05, 900, 620, 0.22, square: true)),
        ]),
        'order_gather' => chirp(click, [
          _delayed(0.025, _sweep(0.05, 520, 620, 0.30)),
          _delayed(0.085, _sweep(0.06, 620, 780, 0.30)),
        ]),
        'order_stop' => chirp(click, [
          _delayed(0.025, _sweep(0.075, 520, 340, 0.22, square: true)),
        ]),
        _ => chirp(click, [
          _delayed(0.025, _sweep(0.05, 440, 440, 0.30)),
          _delayed(0.085, _sweep(0.065, 330, 330, 0.30)),
        ]),
      };
    case 'swarm':
      return switch (kind) {
        'order_move' => pips(
          [2100, 2600, 2300, 2900],
          [0, 0.035, 0.07, 0.115],
          0.03,
          0.26,
        ),
        'order_attack' => pips(
          [1800, 2400, 1500, 2700, 2000],
          [0, 0.03, 0.055, 0.09, 0.115],
          0.028,
          0.22,
          saw: true,
        ),
        'order_gather' => pips([1400, 1900, 1600], [0, 0.05, 0.09], 0.04, 0.28),
        'order_stop' => pips([2400, 2000, 1600], [0, 0.04, 0.08], 0.035, 0.26),
        _ => pips([1200, 1250], [0, 0.07], 0.05, 0.22, saw: true),
      };
    case 'obsidian':
      return switch (kind) {
        'order_move' => chime(880, 0.26, 0.30, 0),
        'order_attack' => _mix([chime(660, 0.22, 0.30, 0), chime(990, 0.30, 0.28, 0.09)]),
        'order_gather' => _mix([chime(784, 0.22, 0.28, 0), chime(988, 0.28, 0.28, 0.10)]),
        'order_stop' => chime(587, 0.36, 0.30, 0),
        _ => chime(440, 0.40, 0.30, 0),
      };
  }
  return null;
}

Float64List _synthesizeCue(String kind, int alliance, bool heavy, String voice) {
  if (kind.startsWith('order_') && voice.isNotEmpty) {
    final voiced = _voicedOrder(kind, voice);
    if (voiced != null) return voiced;
  }
  switch (kind) {
    case 'weapon_fire':
      if (alliance == 0 && heavy) {
        return _mix([
          _sweep(0.24, 195, 50, 0.55, saw: true),
          _noiseBurst(0.20, 0.42, lpAlpha: 0.14),
        ]);
      } else if (alliance == 0) {
        return _mix([
          _sweep(0.09, 880, 250, 0.34, saw: true),
          _noiseBurst(0.055, 0.18, lpAlpha: 0.45),
        ]);
      } else if (alliance == 1) {
        return _mix([
          _sweep(
            heavy ? 0.14 : 0.08,
            heavy ? 310 : 520,
            heavy ? 110 : 190,
            0.32,
            square: true,
          ),
          _noiseBurst(0.065, 0.18, lpAlpha: 0.32),
        ]);
      } else {
        return _mix([
          _sweep(heavy ? 0.24 : 0.14, heavy ? 420 : 760, heavy ? 220 : 540, 0.38),
          _sweep(heavy ? 0.20 : 0.11, heavy ? 840 : 1520, heavy ? 440 : 1080, 0.18),
        ]);
      }
    case 'unit_death':
      if (heavy) {
        return _mix([
          _sweep(0.48, 125, 32, 0.58, saw: true),
          _noiseBurst(0.46, 0.56, lpAlpha: 0.11),
        ]);
      }
      return _mix([_sweep(0.22, 220, 56, 0.42), _noiseBurst(0.20, 0.38, lpAlpha: 0.24)]);
    case 'order_move':
      return _sweep(0.07, 640, 820, 0.32);
    case 'order_attack':
      return _concat([
        _sweep(0.06, 520, 740, 0.32, saw: true),
        _sweep(0.07, 740, 440, 0.28, saw: true),
      ]);
    case 'order_hold':
      return _sweep(0.075, 480, 320, 0.32);
    case 'order_stop':
      return _mix([
        _sweep(0.09, 520, 280, 0.30),
        _delayed(0.07, _sweep(0.07, 400, 240, 0.24)),
      ]);
    case 'order_gather':
      return _mix([
        _sweep(0.06, 560, 700, 0.30),
        _delayed(0.065, _sweep(0.07, 700, 880, 0.30)),
      ]);
    case 'ui_select':
      return _sweep(0.03, 1000, 1100, 0.14);
    case 'ui_error':
      return _mix([
        _sweep(0.15, 130, 112, 0.30, square: true),
        _sweep(0.15, 65, 56, 0.22, saw: true),
      ]);
    case 'build_placed':
      return _mix([
        _sweep(0.18, 165, 92, 0.50),
        _delayed(0.07, _sweep(0.12, 440, 660, 0.30)),
      ]);
    case 'unit_trained':
      return _mix([
        _sweep(0.10, 523.25, 523.25, 0.34),
        _delayed(0.09, _sweep(0.16, 783.99, 783.99, 0.38)),
      ]);
    case 'radio_message':
      return _mix([
        _sweep(0.055, 1320, 1320, 0.26),
        _delayed(0.065, _sweep(0.07, 1760, 1760, 0.28)),
      ]);
    case 'victory':
      return _mix([
        _sweep(0.18, 523.25, 523.25, 0.42),
        _delayed(0.14, _sweep(0.18, 659.25, 659.25, 0.42)),
        _delayed(0.28, _sweep(0.22, 783.99, 783.99, 0.45)),
        _delayed(0.44, _sweep(0.42, 1046.5, 1046.5, 0.50)),
      ]);
    case 'defeat':
      return _mix([
        _sweep(0.26, 261.63, 246.94, 0.40, saw: true),
        _delayed(0.22, _sweep(0.28, 220.0, 196.0, 0.40, saw: true)),
        _delayed(0.46, _sweep(0.48, 174.61, 130.81, 0.46, saw: true)),
      ]);
    default:
      return _sweep(0.06, 600, 600, 0.22);
  }
}

Float64List _sweep(
  double durSec,
  double f0,
  double f1,
  double gain, {
  bool saw = false,
  bool square = false,
}) {
  final n = (_sampleRate * durSec).round().clamp(1, _sampleRate * 2);
  final out = Float64List(n);
  double phase = 0.0;
  for (int i = 0; i < n; i++) {
    final t = i / n;
    final freq = f0 * math.pow(f1 / f0, t);
    phase += (2.0 * math.pi * freq) / _sampleRate;
    final env = (i < 120 ? i / 120.0 : 1.0) * math.exp(-3.4 * t);
    double w;
    if (saw) {
      final frac = (phase / (2.0 * math.pi)) % 1.0;
      w = 2.0 * frac - 1.0;
    } else if (square) {
      w = math.sin(phase) >= 0 ? 0.8 : -0.8;
    } else {
      w = math.sin(phase);
    }
    out[i] = w * env * gain;
  }
  return out;
}

Float64List _noiseBurst(double durSec, double gain, {double lpAlpha = 0.25}) {
  final n = (_sampleRate * durSec).round().clamp(1, _sampleRate * 2);
  final out = Float64List(n);
  int seed = 424242;
  double lp = 0.0;
  for (int i = 0; i < n; i++) {
    final t = i / n;
    seed = (seed * 16807) % 2147483647;
    final white = (seed / 1073741823.5) - 1.0;
    lp += lpAlpha * (white - lp);
    out[i] = lp * math.exp(-4.2 * t) * gain;
  }
  return out;
}

Float64List _delayed(double delaySec, Float64List clip) {
  final offset = (_sampleRate * delaySec).round();
  final out = Float64List(offset + clip.length);
  for (int i = 0; i < clip.length; i++) {
    out[offset + i] = clip[i];
  }
  return out;
}

Float64List _mix(List<Float64List> tracks) {
  int maxLen = 0;
  for (final t in tracks) {
    if (t.length > maxLen) maxLen = t.length;
  }
  final out = Float64List(maxLen);
  for (final t in tracks) {
    for (int i = 0; i < t.length; i++) {
      out[i] = (out[i] + t[i]).clamp(-0.95, 0.95);
    }
  }
  return out;
}

Float64List _concat(List<Float64List> tracks) {
  int total = 0;
  for (final t in tracks) {
    total += t.length;
  }
  final out = Float64List(total);
  int cursor = 0;
  for (final t in tracks) {
    for (int i = 0; i < t.length; i++) {
      out[cursor + i] = t[i];
    }
    cursor += t.length;
  }
  return out;
}

Uint8List _encodeWav16(Float64List samples) {
  final dataBytes = samples.length * 2;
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
  buf.setUint16(22, 1, Endian.little); // mono
  buf.setUint32(24, _sampleRate, Endian.little);
  buf.setUint32(28, _sampleRate * 2, Endian.little);
  buf.setUint16(32, 2, Endian.little);
  buf.setUint16(34, 16, Endian.little);
  writeAscii(36, 'data');
  buf.setUint32(40, dataBytes, Endian.little);

  for (int i = 0; i < samples.length; i++) {
    final s = (samples[i].clamp(-1.0, 1.0) * 32767.0).round();
    buf.setInt16(44 + i * 2, s, Endian.little);
  }
  return buf.buffer.asUint8List();
}

void playCue(String kind, int alliance, bool heavy, double volume, [String voice = '']) {
  final player = _detectPlayer();
  if (player == null || _activeProcesses >= 6) return;
  final path = _ensureWavFile(kind, alliance, heavy, voice);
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

void disposeAudio() {}
