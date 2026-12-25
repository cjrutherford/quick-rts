/// Start at physical resolution. Step down only when completed frames
/// (including Flutter decode) consistently miss the budget.
class WebFrameBudget {
  static const _widths = [960, 1280, 1600, 1920];
  int _level = _widths.length - 1;
  int _samples = 0;
  int _slow = 0;
  int _verySlow = 0;
  int _fast = 0;

  int get maxWidth => _widths[_level];

  void record(Duration elapsed, {required int width, required int height}) {
    final us = elapsed.inMicroseconds;
    if (us <= 0 || us > 2000000) return;
    if (us > 30000) _slow++;
    if (us > 80000) _verySlow++;
    if (us < 17000) _fast++;
    if (++_samples < 24) return;

    // Skip caps above the actual viewport. A slow 1400px frame should go
    // straight to 1280, with no waiting at 1600. Avoid repeated reallocations
    // on software renderers that are far outside the budget.
    if (_slow >= 16 && _level > 0) {
      if (_verySlow >= 16) {
        _level = 0;
      } else {
        while (_level > 0 && maxWidth >= width && maxWidth * .625 >= height) {
          _level--;
        }
      }
    } else if (_fast >= 22 && _level < _widths.length - 1) {
      _level++;
    }
    _samples = _slow = _verySlow = _fast = 0;
  }
}
