import 'package:app/main.dart';
import 'package:app/src/state/tutorial.dart';
import 'package:app/src/ui/game/controls_reference.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  group('TutorialCoach', () {
    test('starts inactive and ignores events', () {
      final c = TutorialCoach();
      c.observe(TutorialEvent.cameraPan);
      expect(c.active, isFalse);
      expect(c.currentIndex, 0);
    });

    test('manual step only advances on next()', () {
      final c = TutorialCoach()..restart();
      expect(c.current.isManual, isTrue);
      c.observe(TutorialEvent.cameraPan);
      expect(c.currentIndex, 0);
      c.next();
      expect(c.currentIndex, 1);
      expect(c.current.id, 'pan');
    });

    test('event step advances only on its own event', () {
      final c = TutorialCoach()..restart();
      c.next(); // welcome -> pan
      c.observe(TutorialEvent.cameraZoom);
      expect(c.current.id, 'pan');
      c.observe(TutorialEvent.cameraPan);
      expect(c.current.id, 'zoom');
      expect(c.lastCompleted!.id, 'pan');
      expect(c.completions, 2);
    });

    test('alternate events complete a step', () {
      final c = TutorialCoach(
        steps: const [
          TutorialStep(
            id: 'a',
            title: 'A',
            body: '',
            completesOn: {TutorialEvent.stop, TutorialEvent.hold},
          ),
          TutorialStep(id: 'b', title: 'B', body: ''),
        ],
      )..restart();
      c.observe(TutorialEvent.hold);
      expect(c.current.id, 'b');
    });

    test('skip ends the tutorial and reports done once', () {
      var done = 0;
      final c = TutorialCoach(onDone: () => done++)..restart();
      c.skip();
      expect(c.active, isFalse);
      c.skip();
      expect(done, 1);
    });

    test('finishing the last step deactivates and reports done', () {
      var done = 0;
      final c = TutorialCoach(onDone: () => done++)..restart();
      for (var i = 0; i < c.steps.length; i++) {
        c.next();
      }
      expect(c.active, isFalse);
      expect(done, 1);
    });

    test('restart returns to step one', () {
      final c = TutorialCoach()..restart();
      c.next();
      c.next();
      c.skip();
      c.restart();
      expect(c.active, isTrue);
      expect(c.currentIndex, 0);
    });

    test('every step has a title, body, and event steps list their input', () {
      for (final s in TutorialCoach.defaultSteps) {
        expect(s.title, isNotEmpty);
        expect(s.body, isNotEmpty);
        if (!s.isManual) expect(s.chips, isNotEmpty, reason: s.id);
      }
    });
  });

  group('controls reference', () {
    Future<void> pumpApp(WidgetTester tester) async {
      tester.view.physicalSize = const Size(1280, 800);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.resetPhysicalSize);
      await tester.pumpWidget(const QuickRtsApp());
      await tester.pump();
    }

    testWidgets('every advertised keyboard shortcut is bound', (tester) async {
      await pumpApp(tester);
      final bound = <LogicalKeyboardKey>{};
      for (final element in find.byType(Shortcuts).evaluate()) {
        for (final a in (element.widget as Shortcuts).shortcuts.keys) {
          if (a is SingleActivator) bound.add(a.trigger);
        }
      }
      for (final section in controlSections) {
        for (final group in section.groups) {
          for (final e in group.entries) {
            if (e.bound != null) {
              expect(
                bound,
                contains(e.bound),
                reason: '${section.title}: ${e.keys} (${e.action})',
              );
            }
          }
        }
      }
    });

    test('editor section lists its keyboard bindings', () {
      final bound = editorControlGroups
          .expand((g) => g.entries)
          .map((e) => e.bound)
          .whereType<LogicalKeyboardKey>()
          .toSet();
      expect(
        bound,
        containsAll([
          LogicalKeyboardKey.keyZ,
          LogicalKeyboardKey.keyY,
          LogicalKeyboardKey.delete,
          LogicalKeyboardKey.f4,
          LogicalKeyboardKey.f5,
        ]),
      );
    });

    test('covers the required groups', () {
      expect(
        controlGroups.map((g) => g.title),
        containsAll([
          'Camera',
          'Selection',
          'Orders',
          'Control groups',
          'Economy & building',
          'Interface',
        ]),
      );
    });
  });
}
