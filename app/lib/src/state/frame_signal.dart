import 'package:flutter/foundation.dart';

/// 60 Hz repaint signal.
///
/// The canvas is the only thing that needs to redraw every frame. Routing those
/// notifications through the main controller would rebuild the toolbars, the
/// 400-cell minimap, the inspector and the log panel sixty times a second.
///
/// Two tiers of notification:
///  * [FrameSignal] — fires while the simulation runs. Listened to by the canvas
///    and nothing else.
///  * [StudioController] — fires on discrete events and at a throttled status
///    rate. Everything else listens to this.
class FrameSignal extends ChangeNotifier {
  /// Frames the canvas has been asked to redraw. Exposed so a test can assert
  /// the loop is not repainting when paused.
  int pulses = 0;

  void pulse() {
    pulses++;
    notifyListeners();
  }
}
