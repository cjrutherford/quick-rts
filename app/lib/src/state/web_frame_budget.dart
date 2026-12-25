/// Bound the RGBA traffic between WebGPU, WebAssembly and Flutter. Measure
/// completed frames including Flutter decode, excluding pauses and tab sleeps.
class WebFrameBudget {
  static const _widths = [768, 960, 1280];
  int _level = 2;
  int _samples = 0;
  int _slow = 0;
  int _fast = 0;

  int get maxWidth => _widths[_level];

  void record(Duration elapsed) {
    final us = elapsed.inMicroseconds;
    if (us <= 0 || us > 2000000) return;
    if (us > 30000) _slow++;
    if (us < 15000) _fast++;
    if (++_samples < 24) return;

    // A single shader compilation or garbage collection must not cause a
    // resize. Leave headroom for the extra pixels before increasing quality.
    if (_slow >= 16 && _level > 0) {
      _level--;
    } else if (_fast >= 22 && _level < _widths.length - 1) {
      _level++;
    }
    _samples = _slow = _fast = 0;
  }
}
