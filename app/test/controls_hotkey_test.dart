import 'package:app/main.dart';
import 'package:app/src/state/studio_controller.dart';
import 'package:app/src/ui/game/briefing.dart';
import 'package:app/src/ui/game/controls_reference.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  /// The app has perpetual animations, so pumpAndSettle never settles.
  Future<void> settle(WidgetTester tester) async {
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 400));
  }

  void bigView(WidgetTester tester) {
    tester.view.physicalSize = const Size(1280, 800);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(tester.view.resetPhysicalSize);
  }

  testWidgets('F10 and ? open the sheet from the editor; no stacking', (tester) async {
    bigView(tester);
    await tester.pumpWidget(const QuickRtsApp());
    await tester.pump();

    await tester.sendKeyEvent(LogicalKeyboardKey.f10);
    await settle(tester);
    expect(find.byType(ControlsReferenceDialog), findsOneWidget);

    await tester.tap(find.byTooltip('Close'));
    await settle(tester);
    expect(find.byType(ControlsReferenceDialog), findsNothing);

    await tester.sendKeyEvent(LogicalKeyboardKey.f10);
    await tester.pump();
    // A second open while showing must not stack.
    showControlsReference(tester.element(find.byType(Scaffold).first), null);
    await settle(tester);
    expect(find.byType(ControlsReferenceDialog), findsOneWidget);
    await tester.tap(find.byTooltip('Close'));
    await settle(tester);

    await tester.tap(find.byTooltip('Controls (F10)').first);
    await settle(tester);
    expect(find.byType(ControlsReferenceDialog), findsOneWidget);
  });

  testWidgets('? opens the sheet when typed outside a text field', (tester) async {
    bigView(tester);
    await tester.pumpWidget(
      const MaterialApp(
        home: ControlsHotkeyScope(child: Scaffold(body: SizedBox())),
      ),
    );
    await tester.pump();
    await tester.sendKeyEvent(LogicalKeyboardKey.slash, character: '?');
    await settle(tester);
    expect(find.byType(ControlsReferenceDialog), findsOneWidget);
    // No controller: controller-only buttons are hidden.
    expect(find.text('Basic Training'), findsNothing);
    expect(find.text('Save data'), findsNothing);
  });

  testWidgets('? does not open the sheet while a TextField has focus', (tester) async {
    bigView(tester);
    await tester.pumpWidget(
      const MaterialApp(
        home: ControlsHotkeyScope(child: Scaffold(body: TextField())),
      ),
    );
    await tester.pump();
    await tester.tap(find.byType(TextField));
    await tester.pump();
    await tester.sendKeyEvent(LogicalKeyboardKey.slash, character: '?');
    await settle(tester);
    expect(find.byType(ControlsReferenceDialog), findsNothing);
    // F10 still works from a text field.
    await tester.sendKeyEvent(LogicalKeyboardKey.f10);
    await settle(tester);
    expect(find.byType(ControlsReferenceDialog), findsOneWidget);
  });

  testWidgets('F10 opens the sheet from the briefing', (tester) async {
    bigView(tester);
    final controller = StudioController(isWeb: true);
    await tester.pumpWidget(
      MaterialApp(
        home: ControlsHotkeyScope(
          controller: controller,
          child: BriefingScreen(controller: controller),
        ),
      ),
    );
    await tester.pump();
    await tester.sendKeyEvent(LogicalKeyboardKey.f10);
    await settle(tester);
    expect(find.byType(ControlsReferenceDialog), findsOneWidget);
  });
}
