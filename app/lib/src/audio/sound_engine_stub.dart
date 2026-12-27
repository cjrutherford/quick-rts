/// Fallback no-op audio backend for unsupported platforms.
void playCue(
  String kind,
  int alliance,
  bool heavy,
  double volume, [
  String voice = '',
  double pan = 0,
]) {}

void unlockAudio() {}

void disposeAudio() {}
