/// A caption follows its own recording, including a possible switch to TTS.
class SpeechCue {
  SpeechCue(this.text, {this.onStart, this.onEnd});

  final String text;
  final void Function()? onStart;
  final void Function()? onEnd;
  bool _started = false;
  bool _finished = false;

  void start() {
    if (_started || _finished) return;
    _started = true;
    onStart?.call();
  }

  void finish() {
    if (_finished) return;
    _finished = true;
    onEnd?.call();
  }
}
