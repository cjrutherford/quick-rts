import 'dart:collection';
import 'dart:js_interop';

import 'package:web/web.dart' as web;

import 'voice_clips.dart';

/// Campaign transmissions queue in order. Unit responses play immediately,
/// lowering the radio briefly, and never queue behind repeated move clicks.
class SpeechOutput {
  final _radio = Queue<String>();
  web.HTMLAudioElement? _mission;
  web.HTMLAudioElement? _unit;

  void speak(String text) {
    _radio.add(text);
    _advance();
  }

  void _advance() {
    if (_mission != null || _radio.isEmpty) return;
    final text = _radio.removeFirst();
    final clip = voiceClips[text];
    if (clip == null) {
      _synthesize(text);
      return;
    }
    final player = _mission = web.HTMLAudioElement();
    player.volume = _unit == null ? 0.9 : 0.38;
    _play(player, clip, (failed) {
      if (_mission != player) return;
      _mission = null;
      if (failed) _synthesize(text);
      _advance();
    });
  }

  void reply(String unit, String text) {
    final clip = voiceClips['$unit|$text'];
    if (clip == null) {
      if (_mission == null) _synthesize(text);
      return;
    }
    _unit?.pause();
    final player = _unit = web.HTMLAudioElement();
    _mission?.volume = 0.38;
    _play(player, clip, (failed) {
      if (_unit != player) return;
      _unit = null;
      _mission?.volume = 0.9;
      if (failed && _mission == null) _synthesize(text);
    });
  }

  Future<void> _play(
    web.HTMLAudioElement player,
    String clip,
    void Function(bool) done,
  ) async {
    try {
      player.onended = ((web.Event _) => done(false)).toJS;
      player.onerror = ((web.Event _) => done(true)).toJS;
      player.src = 'assets/assets/voices/$clip.mp3';
      await player.play().toDart;
    } catch (_) {
      done(true);
    }
  }

  void _synthesize(String text) {
    try {
      web.window.speechSynthesis.speak(
        web.SpeechSynthesisUtterance(text)
          ..lang = 'en-US'
          ..rate = 1.08
          ..volume = 0.85,
      );
    } catch (_) {
      // The HUD remains usable if browser speech is disabled.
    }
  }

  void cancel() {
    _radio.clear();
    _mission?.pause();
    _unit?.pause();
    _mission = _unit = null;
    try {
      web.window.speechSynthesis.cancel();
    } catch (_) {}
  }
}
