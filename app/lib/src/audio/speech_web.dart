import 'dart:collection';
import 'dart:js_interop';

import 'package:web/web.dart' as web;

import 'speech_cue.dart';
import 'voice_clips.dart';

/// One speaker at a time, including browser speech when a recording is missing.
/// Keep mission lines in order. A busy radio drops momentary unit replies so
/// old orders never play back after a briefing or a long battle.
class SpeechOutput {
  final _radio = Queue<SpeechCue>();
  web.HTMLAudioElement? _player;
  web.SpeechSynthesisUtterance? _utterance;

  bool get _busy => _player != null || _utterance != null;

  void speak(SpeechCue cue) {
    _radio.add(cue);
    _advance();
  }

  void _advance() {
    if (_busy || _radio.isEmpty) return;
    final cue = _radio.removeFirst();
    _play(cue, voiceClips[cue.text]);
  }

  void reply(String unit, String text) {
    if (_busy || _radio.isNotEmpty) return;
    _play(SpeechCue(text), voiceClips['$unit|$text']);
  }

  Future<void> _play(SpeechCue cue, String? clip) async {
    if (clip == null) {
      _synthesize(cue);
      return;
    }
    final player = _player = web.HTMLAudioElement();
    void finish(bool failed) {
      if (_player != player) return;
      _player = null;
      if (failed) {
        _synthesize(cue);
      } else {
        cue.finish();
        _advance();
      }
    }

    try {
      player.volume = 0.9;
      player.onplaying = ((web.Event _) {
        if (_player == player) cue.start();
      }).toJS;
      player.onended = ((web.Event _) => finish(false)).toJS;
      player.onerror = ((web.Event _) => finish(true)).toJS;
      player.src = 'assets/assets/voices/$clip.mp3';
      await player.play().toDart;
    } catch (_) {
      finish(true);
    }
  }

  void _synthesize(SpeechCue cue) {
    try {
      final line = _utterance = web.SpeechSynthesisUtterance(cue.text);
      void finish(web.Event _) {
        if (_utterance != line) return;
        _utterance = null;
        cue.finish();
        _advance();
      }

      line
        ..lang = 'en-US'
        ..rate = 1.08
        ..volume = 0.85
        ..onstart = ((web.Event _) {
          if (_utterance == line) cue.start();
        }).toJS
        ..onend = finish.toJS
        ..onerror = finish.toJS;
      web.window.speechSynthesis.speak(line);
    } catch (_) {
      _utterance = null;
      cue.finish();
      _advance();
    }
  }

  void cancel() {
    _radio.clear();
    final player = _player;
    _player = null;
    _utterance = null;
    player?.pause();
    try {
      web.window.speechSynthesis.cancel();
    } catch (_) {}
  }
}
