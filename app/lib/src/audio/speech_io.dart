import 'dart:async';
import 'dart:io';

import 'package:flutter/services.dart';

import 'speech_cue.dart';
import 'voice_clips.dart';

/// Keep native speech off the frame loop. Never cancel other apps' speech.
class SpeechOutput {
  Future<void> _tail = Future.value();
  Process? _current;
  int _generation = 0;

  void reply(String unit, String text) {
    if (_current == null) _enqueue(SpeechCue(text), voiceClips['$unit|$text']);
  }

  void speak(SpeechCue cue) => _enqueue(cue, voiceClips[cue.text]);

  Future<Process?> _clip(String id, int generation) async {
    try {
      final bytes = await rootBundle.load('assets/voices/$id.mp3');
      if (generation != _generation) return null;
      final player = await Process.start('ffplay', [
        '-nodisp',
        '-autoexit',
        '-loglevel',
        'quiet',
        '-i',
        'pipe:0',
      ]);
      player.stdin.add(
        bytes.buffer.asUint8List(bytes.offsetInBytes, bytes.lengthInBytes),
      );
      unawaited(player.stdin.close().catchError((_) {}));
      return player;
    } catch (_) {
      return null;
    }
  }

  void _enqueue(SpeechCue cue, String? clip) {
    final text = cue.text;
    if (Platform.environment.containsKey('FLUTTER_TEST') ||
        Platform.environment.containsKey('CI')) {
      cue.finish();
      return;
    }
    final generation = _generation;
    _tail = _tail.then((_) async {
      if (generation != _generation) return;
      try {
        final Process process;
        final recorded = clip == null ? null : await _clip(clip, generation);
        if (recorded != null) {
          process = recorded;
        } else if (generation != _generation) {
          return;
        } else if (Platform.isMacOS) {
          process = await Process.start('say', ['--', text]);
        } else if (Platform.isLinux) {
          process = await Process.start('spd-say', ['-N', 'Quick RTS', '-w', '--', text]);
        } else {
          return;
        }
        _current = process;
        if (generation != _generation) {
          process.kill();
        } else {
          cue.start();
        }
        await Future.wait([process.stdout.drain<void>(), process.stderr.drain<void>()]);
        await process.exitCode;
      } on ProcessException {
        // Speech is optional on desktops without a synthesizer.
      } finally {
        _current = null;
        if (generation == _generation) cue.finish();
      }
    });
  }

  void cancel() {
    _generation++;
    _current?.kill();
  }
}
