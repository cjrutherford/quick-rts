import 'dart:async';
import 'dart:typed_data';
import 'dart:ui' as ui;

/// Owns the GPU-side image produced by the engine renderer.
///
/// Kept separate because the lifetime rule is easy to get wrong and expensive
/// when you do: `ui.Image` holds GPU memory that the garbage collector does not
/// release on its own. The previous implementation allocated one per frame and
/// dropped the reference, which leaks.
class PixelSurface {
  ui.Image? _image;
  bool _disposed = false;

  ui.Image? get image => _image;
  bool get hasImage => _image != null;

  /// Decodes an RGBA framebuffer and releases the previous image.
  Future<void> update(Uint8List data, int width, int height) async {
    if (data.isEmpty) return;
    final completer = Completer<ui.Image>();
    ui.decodeImageFromPixels(
      data,
      width,
      height,
      ui.PixelFormat.rgba8888,
      completer.complete,
    );
    final next = await completer.future;
    if (_disposed) {
      next.dispose();
      return;
    }
    final previous = _image;
    _image = next;
    previous?.dispose();
  }

  void dispose() {
    _disposed = true;
    _image?.dispose();
    _image = null;
  }
}
