import 'dart:js_interop';
import 'dart:js_interop_unsafe';

@JS('globalThis')
external JSObject get _globalThis;

bool _helperInstalled = false;

/// Installs a compact, zero-dependency WebAudio synthesizer on `globalThis`
/// once per browser session. AudioContext is created lazily on the first cue
/// and resumed automatically after a user gesture.
void _ensureHelper() {
  if (_helperInstalled) return;
  _helperInstalled = true;
  final jsEval = _globalThis.getProperty<JSFunction?>('eval'.toJS);
  if (jsEval == null) return;
  jsEval.callAsFunction(
    null,
    r'''
(function() {
  if (globalThis.__quickRtsAudio) return;
  let ctx = null;
  let noiseBuf = null;

  function ensureCtx() {
    const AC = globalThis.AudioContext || globalThis.webkitAudioContext;
    if (!AC) return null;
    if (!ctx) ctx = new AC();
    if (ctx.state === 'suspended') {
      ctx.resume().catch(function() {});
    }
    if (!noiseBuf && ctx) {
      const len = Math.floor(ctx.sampleRate * 0.6);
      noiseBuf = ctx.createBuffer(1, len, ctx.sampleRate);
      const ch = noiseBuf.getChannelData(0);
      let s = 1337;
      for (let i = 0; i < len; i++) {
        s = (s * 16807) % 2147483647;
        ch[i] = (s / 1073741823.5) - 1.0;
      }
    }
    return ctx;
  }

  function tone(c, type, f0, f1, dur, gainPeak, delay) {
    const t0 = c.currentTime + (delay || 0);
    const osc = c.createOscillator();
    const g = c.createGain();
    osc.type = type;
    osc.frequency.setValueAtTime(Math.max(20, f0), t0);
    if (f1 !== f0) {
      osc.frequency.exponentialRampToValueAtTime(Math.max(20, f1), t0 + dur);
    }
    g.gain.setValueAtTime(0.0001, t0);
    g.gain.linearRampToValueAtTime(Math.max(0.0002, gainPeak), t0 + 0.008);
    g.gain.exponentialRampToValueAtTime(0.0001, t0 + dur);
    osc.connect(g);
    g.connect(c.destination);
    osc.start(t0);
    osc.stop(t0 + dur + 0.02);
  }

  function noise(c, filterFreq, q, dur, gainPeak, delay) {
    if (!noiseBuf) return;
    const t0 = c.currentTime + (delay || 0);
    const src = c.createBufferSource();
    src.buffer = noiseBuf;
    const flt = c.createBiquadFilter();
    flt.type = 'bandpass';
    flt.frequency.setValueAtTime(filterFreq, t0);
    flt.frequency.exponentialRampToValueAtTime(Math.max(80, filterFreq * 0.28), t0 + dur);
    flt.Q.setValueAtTime(q, t0);
    const g = c.createGain();
    g.gain.setValueAtTime(Math.max(0.0002, gainPeak), t0);
    g.gain.exponentialRampToValueAtTime(0.0001, t0 + dur);
    src.connect(flt);
    flt.connect(g);
    g.connect(c.destination);
    src.start(t0);
    src.stop(t0 + dur + 0.02);
  }

  // Per-faction order barks. Vanguard = radio click + short chirp, Swarm =
  // rapid irregular chittering, Obsidian = crystal chime with harmonics.
  function pips(c, type, freqs, delays, dur, g) {
    for (let i = 0; i < freqs.length; i++) {
      tone(c, type, freqs[i], freqs[i] * 1.06, dur, g, delays[i]);
    }
  }

  function chime(c, f, dur, g, delay) {
    tone(c, 'sine', f, f, dur, g, delay);
    tone(c, 'sine', f * 2, f * 2, dur * 0.8, g * 0.45, delay);
    tone(c, 'sine', f * 3, f * 3, dur * 0.6, g * 0.22, delay);
  }

  function voicedOrder(c, kind, voice, v) {
    if (voice === 'vanguard') {
      noise(c, 3200, 1.6, 0.02, v * 0.30, 0);
      if (kind === 'order_move') {
        tone(c, 'square', 700, 900, 0.05, v * 0.30, 0.025);
      } else if (kind === 'order_attack') {
        tone(c, 'square', 600, 900, 0.045, v * 0.32, 0.025);
        tone(c, 'square', 900, 620, 0.05, v * 0.30, 0.08);
      } else if (kind === 'order_gather') {
        tone(c, 'sine', 520, 620, 0.05, v * 0.42, 0.025);
        tone(c, 'sine', 620, 780, 0.06, v * 0.42, 0.085);
      } else if (kind === 'order_stop') {
        tone(c, 'square', 520, 340, 0.075, v * 0.30, 0.025);
      } else {
        tone(c, 'sine', 440, 440, 0.05, v * 0.42, 0.025);
        tone(c, 'sine', 330, 330, 0.065, v * 0.42, 0.085);
      }
      return true;
    }
    if (voice === 'swarm') {
      if (kind === 'order_move') {
        pips(c, 'triangle', [2100, 2600, 2300, 2900], [0, 0.035, 0.07, 0.115], 0.03, v * 0.34);
      } else if (kind === 'order_attack') {
        pips(c, 'sawtooth', [1800, 2400, 1500, 2700, 2000], [0, 0.03, 0.055, 0.09, 0.115], 0.028, v * 0.30);
      } else if (kind === 'order_gather') {
        pips(c, 'triangle', [1400, 1900, 1600], [0, 0.05, 0.09], 0.04, v * 0.36);
      } else if (kind === 'order_stop') {
        pips(c, 'triangle', [2400, 2000, 1600], [0, 0.04, 0.08], 0.035, v * 0.34);
      } else {
        pips(c, 'sawtooth', [1200, 1250], [0, 0.07], 0.05, v * 0.28);
      }
      return true;
    }
    if (voice === 'obsidian') {
      if (kind === 'order_move') {
        chime(c, 880, 0.26, v * 0.40, 0);
      } else if (kind === 'order_attack') {
        chime(c, 660, 0.22, v * 0.40, 0);
        chime(c, 990, 0.30, v * 0.38, 0.09);
      } else if (kind === 'order_gather') {
        chime(c, 784, 0.22, v * 0.38, 0);
        chime(c, 988, 0.28, v * 0.38, 0.10);
      } else if (kind === 'order_stop') {
        chime(c, 587, 0.36, v * 0.40, 0);
      } else {
        chime(c, 440, 0.40, v * 0.40, 0);
      }
      return true;
    }
    return false;
  }

  globalThis.__quickRtsAudio = function(kind, alliance, heavy, vol, voice) {
    const c = ensureCtx();
    if (!c || c.state === 'suspended') return;
    const v = Math.max(0, Math.min(1, vol)) * 0.24;
    if (kind.indexOf('order_') === 0 && voice && voicedOrder(c, kind, voice, v)) return;

    if (kind === 'weapon_fire') {
      if (alliance === 0) {
        if (heavy) {
          // Ironclad Siege Tank / Paladin heavy plasma cannon
          tone(c, 'sawtooth', 190, 52, 0.22, v * 0.95, 0);
          noise(c, 520, 1.2, 0.18, v * 0.75, 0);
        } else {
          // Vanguard pulse rifle crack
          tone(c, 'sawtooth', 880, 260, 0.085, v * 0.45, 0);
          noise(c, 2200, 2.0, 0.05, v * 0.25, 0);
        }
      } else if (alliance === 1) {
        // Crimson Swarm bio-snap
        tone(c, 'square', heavy ? 310 : 520, heavy ? 110 : 190, heavy ? 0.14 : 0.075, v * 0.40, 0);
        noise(c, heavy ? 700 : 1400, 3.0, 0.06, v * 0.22, 0);
      } else {
        // Obsidian Order crystalline lance
        tone(c, 'triangle', heavy ? 420 : 760, heavy ? 220 : 540, heavy ? 0.24 : 0.14, v * 0.55, 0);
        tone(c, 'sine', heavy ? 840 : 1520, heavy ? 440 : 1080, heavy ? 0.20 : 0.11, v * 0.25, 0);
      }
    } else if (kind === 'unit_death') {
      if (heavy) {
        tone(c, 'sawtooth', 120, 32, 0.48, v * 1.1, 0);
        noise(c, 420, 0.9, 0.46, v * 1.0, 0);
      } else {
        tone(c, 'triangle', 220, 58, 0.22, v * 0.65, 0);
        noise(c, 920, 1.4, 0.20, v * 0.55, 0);
      }
    } else if (kind === 'order_move') {
      tone(c, 'sine', 640, 820, 0.065, v * 0.45, 0);
    } else if (kind === 'order_attack') {
      tone(c, 'sawtooth', 520, 740, 0.06, v * 0.45, 0);
      tone(c, 'sawtooth', 740, 440, 0.07, v * 0.40, 0.055);
    } else if (kind === 'order_hold') {
      tone(c, 'triangle', 480, 320, 0.075, v * 0.45, 0);
    } else if (kind === 'order_stop') {
      tone(c, 'triangle', 520, 280, 0.09, v * 0.45, 0);
      tone(c, 'triangle', 400, 240, 0.07, v * 0.35, 0.07);
    } else if (kind === 'order_gather') {
      tone(c, 'sine', 560, 700, 0.06, v * 0.45, 0);
      tone(c, 'sine', 700, 880, 0.07, v * 0.45, 0.065);
    } else if (kind === 'ui_select') {
      tone(c, 'sine', 1000, 1100, 0.03, v * 0.20, 0);
    } else if (kind === 'ui_error') {
      tone(c, 'square', 130, 112, 0.15, v * 0.40, 0);
      tone(c, 'sawtooth', 65, 56, 0.15, v * 0.30, 0);
    } else if (kind === 'build_placed') {
      tone(c, 'triangle', 160, 95, 0.16, v * 0.85, 0);
      tone(c, 'sine', 440, 660, 0.12, v * 0.45, 0.07);
    } else if (kind === 'unit_trained') {
      tone(c, 'sine', 523.25, 523.25, 0.10, v * 0.50, 0);
      tone(c, 'sine', 783.99, 783.99, 0.16, v * 0.55, 0.09);
    } else if (kind === 'radio_message') {
      tone(c, 'sine', 1320, 1320, 0.055, v * 0.38, 0);
      tone(c, 'sine', 1760, 1760, 0.07, v * 0.40, 0.065);
    } else if (kind === 'victory') {
      tone(c, 'triangle', 523.25, 523.25, 0.18, v * 0.70, 0);
      tone(c, 'triangle', 659.25, 659.25, 0.18, v * 0.70, 0.14);
      tone(c, 'triangle', 783.99, 783.99, 0.22, v * 0.75, 0.28);
      tone(c, 'triangle', 1046.5, 1046.5, 0.42, v * 0.85, 0.44);
    } else if (kind === 'defeat') {
      tone(c, 'sawtooth', 261.63, 246.94, 0.26, v * 0.65, 0);
      tone(c, 'sawtooth', 220.0, 196.0, 0.28, v * 0.65, 0.22);
      tone(c, 'sawtooth', 174.61, 130.81, 0.50, v * 0.75, 0.46);
    }
  };
})();
'''
        .toJS,
  );
}

void playCue(String kind, int alliance, bool heavy, double volume, [String voice = '']) {
  try {
    _ensureHelper();
    // `callAsFunction` takes at most four arguments; the voice is a fifth.
    _globalThis.callMethodVarArgs<JSAny?>('__quickRtsAudio'.toJS, [
      kind.toJS,
      alliance.toJS,
      heavy.toJS,
      volume.toJS,
      voice.toJS,
    ]);
  } catch (_) {
    // Ignore WebAudio restrictions before first user interaction.
  }
}

void disposeAudio() {}
