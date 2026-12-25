import 'dart:math' as math;

import 'package:app/src/state/studio_controller.dart';
import 'package:app/src/ui/canvas/canvas_view.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

import 'studio_controller_test.dart' show CountingEngine;

/// The 800x600 test canvas keeps the view's area, so it is √(4/3) wider.
final wide = math.sqrt(4 / 3);

void main() {
  Future<StudioController> mount(WidgetTester tester, {bool web = true}) async {
    final c = StudioController(engine: CountingEngine(), isWeb: web)
      ..initialized = true
      ..isGameMode = true;
    addTearDown(c.dispose);
    await c.focusCamera(0, 0, zoom: 2);
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(body: CanvasView(controller: c)),
      ),
    );
    return c;
  }

  testWidgets('middle drag consumes each segment once and releases on cancel', (
    tester,
  ) async {
    final c = await mount(tester);
    c.edgePanDir = const Offset(1, 0);
    final drag = await tester.startGesture(
      const Offset(400, 300),
      kind: PointerDeviceKind.mouse,
      buttons: kMiddleMouseButton,
    );
    for (final x in [410.0, 425.0, 440.0, 420.0]) {
      await drag.moveTo(Offset(x, 300));
      await tester.pump();
      expect(c.camX, closeTo((400 - x) / 800 * wide, 1e-6));
    }
    expect(c.edgePanDir, Offset.zero);
    await drag.cancel();
    expect(c.panningCamera, isFalse);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('Space drag consumes the alert tap and keyboard panning stops on key up', (
    tester,
  ) async {
    final c = await mount(tester);
    c.lastAlert = (x: 0.4, y: 0.3);
    await tester.sendKeyDownEvent(LogicalKeyboardKey.space);
    c.alertJumpPending = true;
    final drag = await tester.startGesture(
      const Offset(400, 300),
      kind: PointerDeviceKind.mouse,
    );
    await drag.moveBy(const Offset(80, 0));
    await drag.up();
    await tester.sendKeyUpEvent(LogicalKeyboardKey.space);
    await tester.pump();
    expect(c.camX, closeTo(-0.1 * wide, 1e-6));
    await tester.sendKeyDownEvent(LogicalKeyboardKey.keyD);
    c.holdCameraKey(68);
    await c.applyHeldCameraPan(0.04);
    final moved = c.camX;
    expect(moved, closeTo(-0.1 * wide + 0.04 * 1.45 * 0.5, 1e-6));
    await tester.sendKeyUpEvent(LogicalKeyboardKey.keyD);
    await c.applyHeldCameraPan(0.04);
    expect(c.camX, moved);
    await tester.sendKeyDownEvent(LogicalKeyboardKey.space);
    c.alertJumpPending = true;
    await tester.sendKeyUpEvent(LogicalKeyboardKey.space);
    await tester.pump();
    expect(c.camX, closeTo(0.4, 1e-6));
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('retina viewport uses physical pixels within the GPU limits', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 2;
    tester.view.physicalSize = const Size(1600, 1200);
    addTearDown(tester.view.reset);
    final c = await mount(tester, web: false);
    await tester.pump(const Duration(milliseconds: 120));
    expect(c.engine.viewportWidth, 1600);
    expect(c.engine.viewportHeight, 1200);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('web adapts only the battlefield after sustained slow frames', (
    tester,
  ) async {
    tester.view.physicalSize = const Size(1920, 960);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final c = await mount(tester);
    Future<void> check(int width) async {
      c.frame.pulse();
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 120));
      expect(c.engine.viewportWidth, width);
      expect(c.engine.viewportHeight, width ~/ 2);
      expect(c.canvasSize, const Size(1920, 960));
    }

    await check(1280);
    var step = 0;
    for (final ms in [40, 40, 10, 10]) {
      for (var i = 0; i < 24; i++) {
        c.webFrameBudget.record(Duration(milliseconds: ms));
      }
      await check([960, 768, 960, 1280][step++]);
    }
    await tester.pumpWidget(const SizedBox());
  });
}
