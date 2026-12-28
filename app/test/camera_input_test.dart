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

  testWidgets('edge scrolling eases in and stops on leaving the battlefield', (
    tester,
  ) async {
    final c = await mount(tester);
    final mouse = await tester.createGesture(kind: PointerDeviceKind.mouse);
    await mouse.addPointer(location: const Offset(400, 28));
    await tester.pump();
    expect(c.edgePanDir.dy, inExclusiveRange(0, 1));
    await c.applyHeldCameraPan(.04);
    expect(c.camY, greaterThan(0));
    await mouse.moveTo(const Offset(795, 595));
    expect(c.edgePanDir, const Offset(1, -1));
    await mouse.moveTo(const Offset(400, 300));
    expect(c.edgePanDir, Offset.zero);
    await mouse.moveTo(const Offset(5, 300));
    expect(c.edgePanDir, const Offset(-1, 0));
    await mouse.removePointer();
    expect(c.edgePanDir, Offset.zero);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('web wheel integrates pixel distance and cancels opposite bursts', (
    tester,
  ) async {
    final c = await mount(tester);
    Future<void> wheel(double delta) => tester.sendEventToBinding(
      PointerScrollEvent(position: const Offset(440, 260), scrollDelta: Offset(0, delta)),
    );
    for (var i = 0; i < 8; i++) {
      await wheel(2);
    }
    await tester.pump();
    expect(c.camZoom, closeTo(2 * math.exp(-16 * .0012), 1e-6));
    await wheel(-16);
    await tester.pump();
    expect(c.camZoom, closeTo(2, 1e-6));
    await wheel(120);
    await wheel(-120);
    await tester.pump();
    expect(c.camZoom, closeTo(2, 1e-6));
    await wheel(1500);
    await tester.pump();
    expect(c.camZoom, greaterThan(1.6));
    await tester.pumpWidget(const SizedBox());
  });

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

  testWidgets('web preserves odd pixel dimensions and tolerates isolated stalls', (
    tester,
  ) async {
    tester.view.physicalSize = const Size(1401, 503);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final c = await mount(tester);
    await tester.pump(const Duration(milliseconds: 120));
    expect(c.frameMargin, 24);
    expect(c.engine.viewportWidth, 1449);
    expect(c.engine.viewportHeight - 2 * c.frameMargin, 503);
    void sample(int ms) =>
        c.webFrameBudget.record(Duration(milliseconds: ms), width: 1401, height: 503);
    for (var i = 0; i < 23; i++) {
      sample(15);
    }
    sample(100);
    expect(c.webFrameBudget.maxWidth, 1920);
    for (var i = 0; i < 23; i++) {
      sample(40);
    }
    sample(100);
    expect(c.webFrameBudget.maxWidth, 1280);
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
      expect(c.engine.viewportWidth - 2 * c.frameMargin, width);
      expect(c.engine.viewportHeight - 2 * c.frameMargin, width ~/ 2);
      expect(c.canvasSize, const Size(1920, 960));
    }

    await check(1920);
    var step = 0;
    for (final ms in [40, 40, 40, 10, 10, 10]) {
      for (var i = 0; i < 24; i++) {
        c.webFrameBudget.record(
          Duration(milliseconds: ms),
          width: c.engine.viewportWidth - 2 * c.frameMargin,
          height: c.engine.viewportHeight - 2 * c.frameMargin,
        );
      }
      await check([1600, 1280, 960, 1280, 1600, 1920][step++]);
    }
    await tester.pumpWidget(const SizedBox());
  });
}
