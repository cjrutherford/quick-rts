import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:app/src/coords.dart';
import 'package:app/src/state/studio_controller.dart';
import 'package:app/src/ui/editor/minimap.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  testWidgets('southern terrain and sight render below the map centre', (tester) async {
    final controller = StudioController(isWeb: true)
      ..mapGrid = List.filled(MapGrid.cellCount, true)
      ..mapAppearance = List.filled(MapGrid.cellCount, (r: 50, g: 100, b: 200))
      ..fogOfWarEnabled = true
      ..visibilityGrid = Uint8List(MapGrid.cellCount)
      ..camHalfExtent = 0.25;
    addTearDown(controller.dispose);
    // Give the southwest a unique colour so flipping fog alone cannot pass.
    final low = MapGrid.size ~/ 8;
    final high = MapGrid.size - 1 - low;
    final sw = MapGrid.indexOf(low, low);
    controller.mapAppearance[sw] = (r: 20, g: 230, b: 60);
    controller.visibilityGrid[sw] = 2;
    controller.visibilityGrid[MapGrid.indexOf(high, high)] = 1;
    await tester.pumpWidget(
      MaterialApp(
        home: Center(child: Minimap(controller: controller)),
      ),
    );
    final map = find.descendant(
      of: find.byType(Minimap),
      matching: find.byType(CustomPaint),
    );
    final painter = tester.widget<CustomPaint>(map).painter!;
    const size = Size.square(256);
    final recorder = ui.PictureRecorder();
    painter.paint(Canvas(recorder), size);
    final picture = recorder.endRecording();
    final data = await tester.runAsync(() async {
      final image = await picture.toImage(256, 256);
      final bytes = await image.toByteData(format: ui.ImageByteFormat.rawRgba);
      image.dispose();
      return bytes!;
    });
    picture.dispose();
    int rgba(int x, int y) => data!.getUint32(4 * (256 * y + x));
    expect(rgba(33, 222), 0x14E63CFF);
    expect(rgba(34, 34), 0x0A0D14FF);
    expect(rgba(222, 33), 0x142B64FF);
    expect(
      WorldCoords.mapToWorld(const Offset(34, 222), size),
      const Offset(-0.734375, -0.734375),
    );
    // At this zoom the tilted camera reaches further north than a square.
    expect(rgba(128, 72) >> 24, greaterThan(150));
    expect(rgba(128, 96), 0x0A0D14FF);
  });
}
