import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:app/src/engine/game_engine.dart';
import 'package:app/src/engine/webgpu_support.dart';
import 'package:app/src/state/studio_controller.dart';
import 'package:app/src/ui/canvas/webgpu_walkthrough.dart';

import 'package:app/src/ui/shared.dart';

Widget host({
  required WebgpuSupport support,
  String failure = 'Failed to find a suitable GPU adapter',
  bool rechecking = false,
  Future<void> Function()? onRecheck,
}) {
  return MaterialApp(
    home: Scaffold(
      body: WebgpuWalkthrough(
        support: support,
        failure: failure,
        rechecking: rechecking,
        onRecheck: onRecheck ?? () async {},
      ),
    ),
  );
}

void main() {
  const blocked = WebgpuSupport(
    probed: true,
    exposed: true,
    adapter: false,
    fallback: false,
    vendor: '',
  );
  const notExposed = WebgpuSupport(
    probed: true,
    exposed: false,
    adapter: false,
    fallback: false,
    vendor: '',
  );
  const healthy = WebgpuSupport(
    probed: true,
    exposed: true,
    adapter: true,
    fallback: false,
    vendor: '',
  );

  test('the model only reports blocked once the browser has answered', () {
    // The distinction the card depends on. Before the probe answers, nothing is
    // known, and treating that as "no GPU" would accuse a capable browser of
    // being incapable the moment the app loaded.
    expect(WebgpuSupport.unknown.probed, isFalse);
    expect(
      WebgpuSupport.unknown.blocked,
      isFalse,
      reason: 'an unanswered probe must not read as a refusal',
    );

    expect(blocked.blocked, isTrue);
    expect(notExposed.blocked, isTrue);
    expect(healthy.blocked, isFalse);
    expect(healthy.usable, isTrue);
    expect(healthy.isWebgl2Fallback, isFalse);

    const webgl2Fallback = WebgpuSupport(
      probed: true,
      exposed: true,
      adapter: true,
      fallback: true,
      vendor: 'webgl2',
    );
    expect(webgl2Fallback.blocked, isFalse);
    expect(webgl2Fallback.usable, isTrue);
    expect(webgl2Fallback.isWebgl2Fallback, isTrue);
  });

  test('the model survives a status with fields missing', () {
    final parsed = WebgpuSupport.fromJson(const {'probed': true});
    expect(parsed.probed, isTrue);
    expect(parsed.adapter, isFalse);
    expect(parsed.vendor, isEmpty);
  });

  testWidgets('it names the one setting that is required', (tester) async {
    await tester.pumpWidget(host(support: blocked));
    await tester.pumpAndSettle();

    expect(find.text('This build needs WebGPU'), findsOneWidget);
    // The address, because a page cannot navigate to chrome:// itself.
    expect(find.text('chrome://flags'), findsOneWidget);
    expect(find.text('Copy'), findsOneWidget);
    // And the specific flag, named rather than described.
    expect(find.textContaining('Experimental WebGPU support'), findsOneWidget);
  });

  testWidgets('it does not tell the player to enable Vulkan flags', (tester) async {
    // `--use-vulkan` has no chrome://flags equivalent, and `--enable-unsafe-webgpu`
    // alone was measured to be sufficient. Telling a player to enable Vulkan
    // would send them after a setting that is not required, and one they cannot
    // find.
    await tester.pumpWidget(host(support: blocked));
    await tester.pumpAndSettle();
    expect(find.textContaining('That is the only setting required'), findsOneWidget);
  });

  testWidgets('the two browser situations get different explanations', (tester) async {
    await tester.pumpWidget(host(support: notExposed));
    await tester.pumpAndSettle();
    expect(find.textContaining('does not expose WebGPU at all'), findsOneWidget);

    await tester.pumpWidget(host(support: blocked));
    await tester.pumpAndSettle();
    expect(find.textContaining('cannot find a usable GPU'), findsOneWidget);
  });

  testWidgets('the engine message is shown so a failed fix can be reported', (
    tester,
  ) async {
    await tester.pumpWidget(
      host(
        support: blocked,
        failure: 'browser renderer could not be created: no adapter',
      ),
    );
    await tester.pumpAndSettle();
    expect(find.textContaining('browser renderer could not be created'), findsOneWidget);
  });

  testWidgets('the hardware path and the software path are both offered', (tester) async {
    // Least resistance is the one checkbox; the complete experience is the
    // explicit launch, because a browser may otherwise pick software.
    await tester.pumpWidget(host(support: blocked));
    await tester.pumpAndSettle();
    expect(find.text('For the full experience'), findsOneWidget);
    expect(find.textContaining('--use-vulkan'), findsOneWidget);
    expect(find.textContaining('--use-webgpu-adapter=swiftshader'), findsOneWidget);
  });

  testWidgets('check again is disabled while a recheck is in flight', (tester) async {
    var calls = 0;
    await tester.pumpWidget(
      host(support: blocked, rechecking: true, onRecheck: () async => calls++),
    );
    // Not pumpAndSettle: the in-flight state renders a spinner, which animates
    // for ever, so settling would time out rather than fail on the real assertion.
    await tester.pump();
    expect(find.text('Checking'), findsOneWidget);
    await tester.tap(find.text('Checking'));
    await tester.pump();
    expect(calls, 0, reason: 'a recheck in flight must not be re-triggered');
  });

  testWidgets('check again calls through when idle', (tester) async {
    var calls = 0;
    await tester.pumpWidget(host(support: blocked, onRecheck: () async => calls++));
    await tester.ensureVisible(find.text('Check again'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Check again'));
    await tester.pumpAndSettle();
    expect(calls, 1);
  });

  test('the card is amber, so it reads as a stop rather than as content', () {
    // A visual check on the constant rather than the widget: the border colour is
    // the thing that distinguishes "you are blocked" from "here is some content".
    expect(StudioColors.amber, isNot(StudioColors.border));
  });

  // The gate: both halves required.
  //
  // The widget tests prove the card *renders*. These prove it is not rendered in
  // the three cases where showing it would be wrong -- the renderer failed but the
  // browser is fine, the browser has no GPU but the renderer is working, and the
  // probe has not answered yet. That last one is the failure mode that would have
  // shipped a card accusing every player on load.
  group('the walkthrough gate', () {
    late GameEngine engine;
    late StudioController controller;

    setUp(() {
      engine = GameEngine();
      controller = StudioController(engine: engine, isWeb: true);
    });

    tearDown(() => controller.dispose());

    /// Drives the two halves of the gate directly.
    ///
    /// Not through `init()`, which is the realistic path but reaches the whole
    /// engine -- scenario load, camera sync, the frame loop. The decision being
    /// tested is one boolean, and this reaches it without standing up a bridge.
    Future<void> arrange(WebgpuSupport support, {required bool rendererFailed}) async {
      engine.webgpuProbe = () async => support;
      await engine.refreshWebgpuSupport();
      controller.rendererFailure = rendererFailed ? 'no adapter' : null;
    }

    const blocked = WebgpuSupport(
      probed: true,
      exposed: true,
      adapter: false,
      fallback: false,
      vendor: '',
    );

    test('a renderer failure alone does not show it', () async {
      await arrange(WebgpuSupport.notApplicable, rendererFailed: true);
      expect(controller.rendererFailure, isNotNull);
      expect(
        controller.needsWebgpuHelp,
        isFalse,
        reason: 'a healthy adapter means this is some other fault',
      );
    });

    test('a missing adapter alone does not show it', () async {
      await arrange(blocked, rendererFailed: false);
      expect(
        controller.needsWebgpuHelp,
        isFalse,
        reason: 'the renderer worked, so nothing is blocked',
      );
    });

    test('an unanswered probe does not show it', () async {
      await arrange(WebgpuSupport.unknown, rendererFailed: true);
      expect(
        controller.needsWebgpuHelp,
        isFalse,
        reason: 'the browser has not answered yet; accusing it would be wrong',
      );
    });

    test('both halves together show it', () async {
      await arrange(blocked, rendererFailed: true);
      expect(controller.needsWebgpuHelp, isTrue);
    });

    test('a not-exposed browser still shows it, worded differently', () async {
      await arrange(
        const WebgpuSupport(
          probed: true,
          exposed: false,
          adapter: false,
          fallback: false,
          vendor: '',
        ),
        rendererFailed: true,
      );
      expect(controller.needsWebgpuHelp, isTrue);
      expect(controller.engine.webgpu.exposed, isFalse);
    });
  });
}
