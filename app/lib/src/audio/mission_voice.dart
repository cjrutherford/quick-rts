import '../engine/game_engine.dart';
import 'speech_io.dart' if (dart.library.js_interop) 'speech_web.dart';

/// Announce transitions once. The HUD polls progress five times per second.
class MissionVoice {
  MissionVoice({void Function(String)? speak, void Function()? cancel}) {
    final backend = SpeechOutput();
    _speak = speak ?? backend.speak;
    _cancel = cancel ?? backend.cancel;
    _reply = speak == null ? backend.reply : (_, text) => speak(text);
  }

  late final void Function(String) _speak;
  late final void Function() _cancel;
  late final void Function(String, String) _reply;

  void acknowledge(String unit, String line) {
    if (!enabled || line.isEmpty) return;
    _hasSpeech = true;
    _reply(unit, line);
  }

  bool enabled = true;
  bool _active = false;
  bool _hasSpeech = false;
  final _done = <int>{};
  final _waiting = <int>{};

  void stop() {
    if (_hasSpeech) _cancel();
    _hasSpeech = false;
    _active = false;
    _done.clear();
    _waiting.clear();
  }

  void toggle(List<ObjectiveView> objectives) {
    enabled = !enabled;
    if (!enabled) {
      _cancel();
      _hasSpeech = false;
    } else if (_active) {
      _brief(objectives);
    }
  }

  void _brief(List<ObjectiveView> objectives) {
    final labels = objectives
        .where((o) => !o.complete && o.detail != 'waiting')
        .map((o) => o.label);
    if (labels.isNotEmpty) _say('Orders. ${labels.join('. ')}.');
  }

  void start(List<ObjectiveView> objectives) {
    stop();
    _active = true;
    for (final (i, objective) in objectives.indexed) {
      if (objective.complete) _done.add(i);
      if (objective.detail == 'waiting') _waiting.add(i);
    }
    _brief(objectives);
  }

  void update(List<ObjectiveView> objectives, String message, String status) {
    if (!_active) return;
    if (status == 'VICTORY' || status == 'DEFEAT') {
      final lost = objectives.any((o) => o.detail == 'convoy lost');
      stop();
      _say(
        status == 'VICTORY'
            ? 'Victory. All objectives complete.'
            : lost
            ? 'Convoy lost. Mission failed.'
            : 'Defeat. Mission failed.',
      );
      return;
    }
    for (final (i, objective) in objectives.indexed) {
      if (objective.complete && _done.add(i)) {
        _say('Objective complete. ${objective.label}.');
      } else if (objective.detail != 'waiting' && _waiting.remove(i)) {
        _say('New objective. ${objective.label}.');
      }
    }
    if (message.isNotEmpty) _say(message.replaceFirst(RegExp(r'^\[[^\]]+\]\s*'), ''));
  }

  void _say(String text) {
    if (!enabled || text.trim().isEmpty) return;
    _hasSpeech = true;
    _speak(
      text
          .replaceAllMapped(RegExp(r'(\d+)s\b'), (m) => '${m[1]} seconds')
          .replaceAll('&', 'and'),
    );
  }
}
