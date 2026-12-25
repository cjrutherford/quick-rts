import 'package:app/main.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

/// Camera and squad keys are plain letters and digits. A shortcut that claims
/// one while a text field has focus stops that character being typed at all.
void main() {
  testWidgets('camera and squad keys reach a focused text field', (tester) async {
    tester.view.physicalSize = const Size(1280, 800);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);
    await tester.pumpWidget(const QuickRtsApp());
    await tester.pump();
    final context = tester.element(find.byType(Scaffold).first);
    showDialog<void>(
      context: context,
      builder: (_) => const Dialog(child: TextField(autofocus: true)),
    );
    await tester.pump(const Duration(milliseconds: 400));
    await tester.pump();
    for (final key in [
      LogicalKeyboardKey.keyW,
      LogicalKeyboardKey.keyD,
      LogicalKeyboardKey.digit1,
      LogicalKeyboardKey.space,
      LogicalKeyboardKey.delete,
    ]) {
      final claimed = await tester.sendKeyDownEvent(key);
      await tester.sendKeyUpEvent(key);
      if (key != LogicalKeyboardKey.delete) {
        expect(claimed, isFalse, reason: '${key.debugName} was swallowed');
      }
    }
  });

  testWidgets('camera keys reach a Studio side-panel field', (tester) async {
    tester.view.physicalSize = const Size(1280, 800);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);
    await tester.pumpWidget(const QuickRtsApp());
    await tester.pump();
    Finder fields() => find.byType(EditableText);
    if (fields().evaluate().isEmpty) {
      for (final tab in find.byType(Tab).evaluate().toList()) {
        await tester.tap(find.byWidget(tab.widget));
        await tester.pump(const Duration(milliseconds: 400));
        if (fields().evaluate().isNotEmpty) break;
      }
    }
    expect(fields(), findsWidgets);
    final field = tester.widget<EditableText>(fields().first);
    field.focusNode.requestFocus();
    await tester.pump();
    expect(field.focusNode.hasFocus, isTrue);
    for (final key in [
      LogicalKeyboardKey.keyW,
      LogicalKeyboardKey.keyD,
      LogicalKeyboardKey.digit1,
      LogicalKeyboardKey.space,
      LogicalKeyboardKey.keyO,
    ]) {
      final claimed = await tester.sendKeyDownEvent(key);
      await tester.sendKeyUpEvent(key);
      expect(claimed, isFalse, reason: '${key.debugName} was swallowed');
    }
  });
}
