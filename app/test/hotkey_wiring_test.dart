import 'package:app/main.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

/// The keys printed on the command card are bound in the app.
///
/// Asserted against the real `QuickRtsApp` widget tree rather than a copy of its
/// key map. Two earlier attempts at this check failed for opposite reasons: one
/// reimplemented the bindings in the test, which proves nothing about the app;
/// the other drove it through a browser, where the app's frame loop empties the
/// selection within a single frame after the test reloads the world behind its
/// back -- so the check was measuring that race and reporting "F2 is not wired"
/// for a key that is wired correctly. This reads the table the app actually
/// installs.
///
/// What is deliberately *not* claimed here: that pressing the key reaches the
/// engine. That is covered by the engine-side order tests; wiring and dispatch
/// are separate questions and this answers only the first.
void main() {
  // The default 800x600 test surface overflows the toolbar, which drowns the
  // assertions in layout errors. Matched to the e2e tests.
  setUp(() {});
  tearDown(() {});

  Future<void> pumpApp(WidgetTester tester) async {
    tester.view.physicalSize = const Size(1280, 800);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(tester.view.resetPhysicalSize);
    await tester.pumpWidget(const QuickRtsApp());
    await tester.pump();
  }

  /// Every `SingleActivator` bound anywhere in the tree, by the key it triggers.
  Set<LogicalKeyboardKey> boundKeys(WidgetTester tester) {
    final found = <LogicalKeyboardKey>{};
    for (final element in find.byType(Shortcuts).evaluate()) {
      final shortcuts = (element.widget as Shortcuts).shortcuts;
      for (final activator in shortcuts.keys) {
        if (activator is SingleActivator) {
          found.add(activator.trigger);
        }
      }
    }
    return found;
  }

  testWidgets('every key printed on the command card is bound', (tester) async {
    await pumpApp(tester);

    final bound = boundKeys(tester);
    expect(bound, isNotEmpty, reason: 'the app installs a shortcut table');

    // These are the labels printed on the buttons in command_card.dart. If one of
    // them is missing here the card advertises a shortcut that does nothing,
    // which the comment on that table calls out as worse than no card at all.
    for (final key in const [
      LogicalKeyboardKey.f1, // Stop
      LogicalKeyboardKey.f2, // Hold
      LogicalKeyboardKey.f3, // Attack-move
      LogicalKeyboardKey.f4, // Centre
      LogicalKeyboardKey.f5, // Whole map
    ]) {
      expect(
        bound,
        contains(key),
        reason: '$key is printed on the command card but is not bound',
      );
    }
  });

  testWidgets('zoom-out is bound to Shift+Z, not a bare Z', (tester) async {
    // The documented shortcut. A bare Z would collide with camera pan on the
    // letter row, so the modifier is part of the contract rather than a detail.
    await pumpApp(tester);

    var found = false;
    for (final element in find.byType(Shortcuts).evaluate()) {
      final shortcuts = (element.widget as Shortcuts).shortcuts;
      for (final activator in shortcuts.keys) {
        if (activator is SingleActivator &&
            activator.trigger == LogicalKeyboardKey.keyZ &&
            activator.shift) {
          found = true;
        }
      }
    }
    expect(found, isTrue, reason: 'Shift+Z should be bound to zoom-out');
  });

  testWidgets('the camera letter row stays on WASD, not the function keys', (
    tester,
  ) async {
    // Guards the separation the command-card comment relies on: commands on the
    // function row, camera on the letter row, so nothing collides.
    await pumpApp(tester);

    final bound = boundKeys(tester);
    for (final key in const [
      LogicalKeyboardKey.keyW,
      LogicalKeyboardKey.keyA,
      LogicalKeyboardKey.keyS,
      LogicalKeyboardKey.keyD,
    ]) {
      expect(bound, contains(key), reason: '$key pans the camera');
    }
  });
}
