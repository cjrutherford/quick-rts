import 'dart:math' as math;
import 'dart:typed_data';

const int sampleRate = 22050;

String cueKey(String kind, int alliance, bool heavy, String voice) {
  if (kind.startsWith('order_') && voice.isNotEmpty) return '${kind}_$voice';
  if (kind == 'weapon_fire') return 'fire_${alliance}_${heavy ? 1 : 0}';
  if (kind == 'weapon_impact') return heavy ? 'shell_hit' : 'round_hit';
  if (kind == 'unit_death') return 'death_${alliance}_${heavy ? 1 : 0}';
  return kind;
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

Float64List synthesizeCue(String kind, int alliance, bool heavy, String voice) {
  if (kind.startsWith('order_') && voice.isNotEmpty) {
    final voiced = _voicedOrder(kind, voice);
    if (voiced != null) return voiced;
  }
  switch (kind) {
    case 'wind_high':
    case 'wind_low':
    case 'wind_soft':
      final high = kind == 'wind_high';
      final low = kind == 'wind_low';
      final wave = Float64List(sampleRate * 3);
      var seed = 2749;
      var air = 0.0;
      var rumble = 0.0;
      var phase = 0.0;
      for (var i = 0; i < wave.length; i++) {
        final t = i / (wave.length - 1);
        seed = (seed * 16807) % 2147483647;
        final noise = seed / 1073741823.5 - 1;
        final envelope = math.sin(math.pi * t);
        air += (noise - air) * (high ? 0.19 : 0.10) * (0.5 + envelope);
        rumble += (noise - rumble) * 0.022;
        phase += 2 * math.pi * ((high ? 570 : 108) + 24 * envelope) / sampleRate;
        wave[i] =
            envelope *
            envelope *
            (air * 0.062 +
                rumble * (low ? 0.36 : 0.18) +
                math.sin(phase) * (high || low ? 0.009 : 0));
      }
      return wave;
    case 'weapon_fire':
      if (alliance == 1) {
        // A pair of wet, uneven mandible snaps over a descending growl.
        return _mix([
          _noiseBurst(0.075, 0.73, lpAlpha: 0.77),
          _delayed(0.052, _sweep(0.22, 510, 132, 0.42)),
          _sweep(heavy ? 0.23 : 0.12, heavy ? 315 : 630, 98, 0.28),
          _delayed(0.036, _noiseBurst(0.11, 0.42, lpAlpha: 0.38)),
          _delayed(0.041, _sweep(0.10, 1130, 380, 0.13, saw: true)),
        ]);
      }
      if (alliance == 2) {
        // Inharmonic glass partials, followed by a low resonating beam.
        final base = heavy ? 330.0 : 660.0;
        return _mix([
          _sweep(0.085, base * 4.1, base * 1.7, 0.19),
          _sweep(0.32, base, base * 0.72, 0.29),
          _delayed(0.022, _sweep(0.25, base * 2.71, base * 2.68, 0.12)),
          _delayed(0.035, _sweep(0.36, base / 2, base / 3, 0.21)),
        ]);
      }
      if (heavy) {
        return _mix([
          _noiseBurst(0.073, 0.55, lpAlpha: 0.8),
          _sweep(0.32, 165, 42, 0.49),
          _delayed(0.028, _noiseBurst(0.45, 0.56, lpAlpha: 0.12)),
          _delayed(0.134, _sweep(0.08, 1100, 390, 0.12, saw: true)),
          _delayed(0.18, _noiseBurst(0.36, 0.24, lpAlpha: 0.22)),
        ]);
      }
      return _mix([
        // Short automatic burst with two distinct reports and a trailing echo.
        _noiseBurst(0.086, 0.74, lpAlpha: 0.86),
        _sweep(0.11, 1380, 230, 0.34),
        _sweep(0.16, 310, 76, 0.36),
        _delayed(0.075, _noiseBurst(0.098, 0.60, lpAlpha: 0.76)),
        _delayed(0.075, _sweep(0.13, 970, 188, 0.35)),
        _delayed(0.15, _noiseBurst(0.19, 0.26, lpAlpha: 0.42)),
      ]);
    case 'weapon_impact':
      // The simulation resolves a shot immediately. Offset its strike so the
      // muzzle report and impact remain distinct, even at point-blank range.
      return _mix([
        _delayed(0.105, _noiseBurst(heavy ? 0.34 : 0.12, 0.82, lpAlpha: 0.72)),
        _delayed(0.105, _sweep(heavy ? 0.38 : 0.15, heavy ? 360 : 690, 86, 0.52)),
        _delayed(0.122, _sweep(0.17, 2120, 1320, 0.23)),
        if (heavy) _delayed(0.18, _noiseBurst(0.38, 0.55, lpAlpha: 0.3)),
      ]);
    case 'unit_death':
      return _mix([
        _noiseBurst(0.14, 0.67, lpAlpha: 0.73),
        _delayed(0.055, _sweep(0.30, 480, 110, 0.42)),
        _sweep(heavy ? 0.65 : 0.29, heavy ? 136 : 210, 39, 0.42),
        _noiseBurst(heavy ? 0.76 : 0.32, 0.62, lpAlpha: 0.22),
        for (var i = 0; i < (heavy ? 5 : 3); i++)
          _delayed(
            0.06 + i * i * 0.019,
            alliance == 2
                ? _sweep(0.28, 1800 - i * 175, 1720 - i * 175, 0.14)
                : _noiseBurst(0.062, 0.25, lpAlpha: alliance == 1 ? 0.31 : 0.75),
          ),
      ]);
    case 'deploy':
    case 'victory':
      // The relay call returns an octave higher over a resolved bass on victory.
      final win = kind == 'victory';
      const notes = [293.66, 440.0, 493.88, 369.99, 329.63, 293.66];
      final tempo = win ? 0.19 : 0.14;
      return _mix([
        _sweep(1.8, 146.83, 146.83, win ? 0.20 : 0.10),
        if (win) _delayed(0.55, _sweep(1.4, 220, 220, 0.16)),
        for (final (i, note) in notes.indexed)
          _delayed(
            tempo * (i + (i >= 3 ? 0.5 : 0)),
            _mix([
              _sweep(i == 5 ? 1.1 : 0.60, note, note, win ? 0.24 : 0.14),
              _sweep(0.40, note * 2.002, note * 2, win ? 0.17 : 0.052),
              _sweep(0.13, note * 3.01, note * 3, 0.04),
            ]),
          ),
        if (win) _delayed(1.045, _sweep(1.05, 587.33, 587.33, 0.19)),
      ]);
    case 'objective':
      return _mix([
        _sweep(0.20, 440, 440, 0.19),
        _delayed(0.10, _sweep(0.38, 587.33, 587.33, 0.22)),
      ]);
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
    case 'pass_bell':
      // One bronze clapper strike. Inharmonic partials die away at different
      // rates, leaving the low hum under the incoming broadcast.
      return _mix([
        _noiseBurst(0.035, 0.22, lpAlpha: 0.45),
        _sweep(1.85, 218, 218, 0.21),
        _sweep(1.35, 439, 439, 0.16),
        _sweep(0.86, 526, 526, 0.11),
        _sweep(0.59, 883, 883, 0.10),
        _sweep(0.29, 1193, 1193, 0.07),
      ]);
    case 'radio_message':
      return _mix([
        _sweep(0.055, 1320, 1320, 0.26),
        _delayed(0.065, _sweep(0.07, 1760, 1760, 0.28)),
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
  final n = (sampleRate * durSec).round().clamp(1, sampleRate * 2);
  final out = Float64List(n);
  double phase = 0.0;
  for (int i = 0; i < n; i++) {
    final t = i / n;
    final freq = f0 * math.pow(f1 / f0, t);
    phase += (2.0 * math.pi * freq) / sampleRate;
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
    out[i] = w * env * gain * ((n - 1 - i) / 65).clamp(0.0, 1.0);
  }
  return out;
}

Float64List _noiseBurst(double durSec, double gain, {double lpAlpha = 0.25}) {
  final n = (sampleRate * durSec).round().clamp(1, sampleRate * 2);
  final out = Float64List(n);
  int seed = 424242;
  double lp = 0.0;
  for (int i = 0; i < n; i++) {
    final t = i / n;
    seed = (seed * 16807) % 2147483647;
    final white = (seed / 1073741823.5) - 1.0;
    lp += lpAlpha * (white - lp);
    out[i] = lp * math.exp(-4.2 * t) * gain * ((n - 1 - i) / 65).clamp(0.0, 1.0);
  }
  return out;
}

Float64List _delayed(double delaySec, Float64List clip) {
  final offset = (sampleRate * delaySec).round();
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
