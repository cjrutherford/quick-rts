import 'dart:async';

import 'package:flutter/foundation.dart' show debugPrint, kIsWeb;
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'src/rust/bridge.dart/frb_generated.dart' show RustLib;

import 'src/engine/engine_bootstrap.dart';
import 'src/state/studio_controller.dart';
import 'src/ui/canvas/canvas_view.dart';
import 'src/ui/editor/command_card.dart';
import 'src/ui/editor/inspector.dart';
import 'src/ui/editor/left_panel.dart';
import 'src/ui/editor/minimap.dart';
import 'src/ui/editor/production_panel.dart';
import 'src/ui/editor/status_bar.dart';
import 'src/ui/editor/toolbar.dart';
import 'src/ui/game/briefing.dart';
import 'src/ui/game/game_hud.dart';
import 'src/ui/game/outcome_overlay.dart';
import 'src/ui/shared.dart';

/// Set when the engine could not be initialised.
///
/// Everything on screen is produced by the Rust engine, so if it fails to load
/// nothing would be accurate. The app says so instead of displaying a picture of
/// a game.
String? bridgeInitError;

/// The engine loader awaits a script or dynamic import that never settles when
/// the asset is missing, so without a deadline a broken deployment presents as
/// an indefinitely blank page.
const Duration _engineInitTimeout = Duration(seconds: 30);

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  try {
    if (kIsWeb) {
      await initWebEngine().timeout(_engineInitTimeout);
    } else {
      await RustLib.init(forceSameCodegenVersion: false).timeout(_engineInitTimeout);
    }
    debugPrint('Rust engine initialised (${kIsWeb ? "wasm facade" : "ffi"}).');
  } catch (e) {
    bridgeInitError = '$e';
    debugPrint('Rust engine FAILED to initialise: $e');
  }
  runApp(const QuickRtsApp());
}

class QuickRtsApp extends StatelessWidget {
  const QuickRtsApp({super.key});

  @override
  Widget build(BuildContext context) {
    final error = bridgeInitError;
    if (error != null) {
      return MaterialApp(
        title: 'Quick-RTS Studio',
        debugShowCheckedModeBanner: false,
        theme: buildStudioTheme(),
        home: EngineUnavailable(error: error, isWeb: kIsWeb),
      );
    }
    return MaterialApp(
      title: 'Quick-RTS Studio',
      debugShowCheckedModeBanner: false,
      theme: buildStudioTheme(),
      home: const StudioView(),
    );
  }
}

/// Full-screen explanation shown when the engine is unavailable.
class EngineUnavailable extends StatelessWidget {
  const EngineUnavailable({required this.error, required this.isWeb, super.key});

  final String error;
  final bool isWeb;

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      backgroundColor: StudioColors.background,
      body: Center(
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 720),
          child: Padding(
            padding: const EdgeInsets.all(32),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                const Row(
                  children: [
                    Icon(Icons.error_outline, color: StudioColors.crimson, size: 28),
                    SizedBox(width: 12),
                    Text(
                      'Simulation engine unavailable',
                      style: TextStyle(
                        color: Colors.white,
                        fontSize: 20,
                        fontWeight: FontWeight.bold,
                      ),
                    ),
                  ],
                ),
                const SizedBox(height: 16),
                const Text(
                  'Every unit, resource and battle in this application is '
                  'simulated by the Rust engine. It failed to load, so nothing '
                  'would be shown accurately.',
                  style: TextStyle(
                    color: StudioColors.textPrimary,
                    fontSize: 14,
                    height: 1.5,
                  ),
                ),
                const SizedBox(height: 20),
                Container(
                  width: double.infinity,
                  padding: const EdgeInsets.all(12),
                  decoration: BoxDecoration(
                    color: StudioColors.surface,
                    borderRadius: BorderRadius.circular(6),
                    border: Border.all(color: StudioColors.border),
                  ),
                  child: Text(
                    error,
                    style: const TextStyle(
                      color: StudioColors.crimson,
                      fontSize: 12,
                      fontFamily: 'monospace',
                    ),
                  ),
                ),
                const SizedBox(height: 20),
                Text(
                  isWeb
                      ? 'The browser build needs pkg/native.js and '
                            'pkg/native_bg.wasm, produced by '
                            '`wasm-pack build --target web --release '
                            '--no-default-features`, served with an '
                            'application/wasm MIME type.'
                      : "The desktop build needs lib/libnative.so, installed "
                            "by './rts dev linux' or './rts package game linux'. "
                            'A stale library left in the bundle by a plain '
                            '`flutter build linux` is the usual cause.',
                  style: const TextStyle(
                    color: StudioColors.textMuted,
                    fontSize: 12,
                    height: 1.5,
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

/// Root studio widget.
///
/// Owns the [StudioController] lifetime only. Panels subscribe to the
/// controller for discrete state changes; the canvas subscribes to
/// [StudioController.frame] so only it repaints at 60 Hz.
class StudioView extends StatefulWidget {
  const StudioView({super.key});

  @override
  State<StudioView> createState() => _StudioViewState();
}

class _StudioViewState extends State<StudioView> {
  /// Physical key codes currently held for camera panning.
  final Set<int> _heldKeys = <int>{};

  /// Repeats camera pan while a key is held.
  Timer? _panRepeats;

  late final StudioController _controller;

  @override
  void initState() {
    super.initState();
    _controller = StudioController();
    unawaited(_controller.init());
  }

  @override
  void dispose() {
    _panRepeats?.cancel();
    _controller.releaseAllCameraKeys();
    _controller.dispose();
    super.dispose();
  }

  /// Camera pan repeats while a key is held, the way a game camera is expected
  /// to behave. Releasing the key stops it; losing focus releases everything, so
  /// a held key cannot leave the camera drifting after an alt-tab.
  void _syncCameraKeys() {
    final pressed = HardwareKeyboard.instance.logicalKeysPressed;
    for (final code in _heldKeys.toList()) {
      final logical = _codeToLogical(code);
      if (logical != null && !pressed.contains(logical)) {
        _controller.releaseCameraKey(code);
        _heldKeys.remove(code);
      }
    }
    if (_heldKeys.isEmpty) {
      _panRepeats?.cancel();
      _panRepeats = null;
    }
  }

  static LogicalKeyboardKey? _codeToLogical(int code) => switch (code) {
    87 => LogicalKeyboardKey.keyW,
    83 => LogicalKeyboardKey.keyS,
    65 => LogicalKeyboardKey.keyA,
    68 => LogicalKeyboardKey.keyD,
    38 => LogicalKeyboardKey.arrowUp,
    40 => LogicalKeyboardKey.arrowDown,
    37 => LogicalKeyboardKey.arrowLeft,
    39 => LogicalKeyboardKey.arrowRight,
    _ => null,
  };

  /// Pans one frame's worth now, then keeps panning while the key stays down.
  void _onPanIntent(_PanIntent intent) {
    _controller.holdCameraKey(intent.code);
    _heldKeys.add(intent.code);
    _panRepeats?.cancel();
    _panRepeats = Timer.periodic(const Duration(milliseconds: 33), (_) {
      if (mounted) _controller.applyHeldCameraPan();
    });
  }

  @override
  Widget build(BuildContext context) {
    _syncCameraKeys();
    return ListenableBuilder(
      listenable: _controller,
      builder: (context, _) {
        // The briefing is a full screen, not an overlay: it is where the
        // objective is explained, and a corner of it would defeat that.
        if (_controller.briefingVisible) {
          return MaterialApp(
            debugShowCheckedModeBanner: false,
            theme: buildStudioTheme(),
            home: BriefingScreen(controller: _controller),
          );
        }
        return Shortcuts(
          // Escape backs out of placement. Without this the only way out is the
          // panel button, and a mode that swallows the left mouse button must
          // not be able to trap the pointer.
          shortcuts: <ShortcutActivator, Intent>{
            const SingleActivator(LogicalKeyboardKey.escape): _CancelPlacementIntent(),
            // Camera pan, by physical key code so it works regardless of layout.
            const SingleActivator(LogicalKeyboardKey.keyW): _PanIntent(87),
            const SingleActivator(LogicalKeyboardKey.keyS): _PanIntent(83),
            const SingleActivator(LogicalKeyboardKey.keyA): _PanIntent(65),
            const SingleActivator(LogicalKeyboardKey.keyD): _PanIntent(68),
            const SingleActivator(LogicalKeyboardKey.arrowUp): _PanIntent(38),
            const SingleActivator(LogicalKeyboardKey.arrowDown): _PanIntent(40),
            const SingleActivator(LogicalKeyboardKey.arrowLeft): _PanIntent(37),
            const SingleActivator(LogicalKeyboardKey.arrowRight): _PanIntent(39),
            // Commands, on the function row so nothing collides with WASD pan.
            // These must match the keys printed on the command card; a card that
            // advertises a shortcut which does nothing is worse than no card.
            const SingleActivator(LogicalKeyboardKey.f1): _StopIntent(),
            const SingleActivator(LogicalKeyboardKey.f2): _HoldIntent(),
            const SingleActivator(LogicalKeyboardKey.f3): _AttackMoveIntent(),
            const SingleActivator(LogicalKeyboardKey.f4): _CentreIntent(),
            const SingleActivator(LogicalKeyboardKey.f5): _WholeMapIntent(),
            const SingleActivator(LogicalKeyboardKey.keyZ, shift: true): _ZoomOutIntent(),
            const SingleActivator(LogicalKeyboardKey.keyZ, control: true): _UndoIntent(),
            const SingleActivator(LogicalKeyboardKey.keyY, control: true): _RedoIntent(),
            const SingleActivator(LogicalKeyboardKey.delete): _DeleteSelectedIntent(),
          },
          child: Actions(
            actions: {
              _UndoIntent: CallbackAction<_UndoIntent>(
                onInvoke: (_) {
                  if (!_controller.isGameMode) _controller.undo();
                  return null;
                },
              ),
              _RedoIntent: CallbackAction<_RedoIntent>(
                onInvoke: (_) {
                  if (!_controller.isGameMode) _controller.redo();
                  return null;
                },
              ),
              _DeleteSelectedIntent: CallbackAction<_DeleteSelectedIntent>(
                onInvoke: (_) {
                  if (!_controller.isGameMode && _controller.selectedUnits.isNotEmpty) {
                    _controller.despawnSelected();
                  }
                  return null;
                },
              ),
              _CancelPlacementIntent: CallbackAction<_CancelPlacementIntent>(
                onInvoke: (_) {
                  if (_controller.isPlacingStructure) {
                    _controller.cancelPlacementIfActive();
                  }
                  return null;
                },
              ),
              _PanIntent: CallbackAction<_PanIntent>(
                onInvoke: (intent) {
                  _onPanIntent(intent);
                  return null;
                },
              ),
              _HoldIntent: CallbackAction<_HoldIntent>(
                onInvoke: (_) {
                  _controller.commandHold();
                  return null;
                },
              ),
              _AttackMoveIntent: CallbackAction<_AttackMoveIntent>(
                onInvoke: (_) {
                  _controller.armAttackMove();
                  return null;
                },
              ),
              _StopIntent: CallbackAction<_StopIntent>(
                onInvoke: (_) {
                  _controller.commandStop();
                  return null;
                },
              ),
              _WholeMapIntent: CallbackAction<_WholeMapIntent>(
                onInvoke: (_) {
                  _controller.toggleMaxZoom();
                  return null;
                },
              ),
              _CentreIntent: CallbackAction<_CentreIntent>(
                onInvoke: (_) {
                  _controller.focusCamera(0, 0);
                  return null;
                },
              ),
              _ZoomOutIntent: CallbackAction<_ZoomOutIntent>(
                onInvoke: (_) {
                  _controller.zoomCamera(0.8, _controller.camX, _controller.camY);
                  return null;
                },
              ),
            },
            child: Focus(
              autofocus: true,
              child: Scaffold(
                backgroundColor: StudioColors.background,
                body: Column(
                  children: [
                    Expanded(
                      child: Row(
                        crossAxisAlignment: CrossAxisAlignment.stretch,
                        children: [
                          if (!_controller.isGameMode) LeftPanel(controller: _controller),
                          Expanded(
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.stretch,
                              children: [
                                if (_controller.isGameMode)
                                  Column(
                                    crossAxisAlignment: CrossAxisAlignment.start,
                                    children: [
                                      GameHud(controller: _controller),
                                      // Objectives and wave announcements sit
                                      // over the field, not in a menu: the
                                      // player should not have to open anything
                                      // to find out what the mission wants.
                                      Padding(
                                        padding: const EdgeInsets.fromLTRB(10, 8, 10, 0),
                                        child: ObjectivePanel(controller: _controller),
                                      ),
                                    ],
                                  )
                                else
                                  EditorToolbar(controller: _controller),
                                Expanded(
                                  child: Container(
                                    color: StudioColors.sunken,
                                    child: Stack(
                                      fit: StackFit.expand,
                                      children: [
                                        CanvasView(controller: _controller),
                                        OutcomeOverlay(controller: _controller),
                                        if (_controller.missionComplete)
                                          MissionCompleteScreen(controller: _controller),
                                      ],
                                    ),
                                  ),
                                ),
                                CommandCard(controller: _controller),
                                StatusBar(controller: _controller),
                              ],
                            ),
                          ),
                          if (!_controller.isGameMode)
                            Inspector(controller: _controller)
                          else
                            _GameTacticalRail(controller: _controller),
                        ],
                      ),
                    ),
                  ],
                ),
              ),
            ),
          ),
        );
      },
    );
  }
}

/// Game Mode tactical side rail: navigable minimap + live supply, structure
/// placement, and unit production queues. Without this, entering Game Mode or
/// Campaign Mode hid both the minimap and every build/train control.
class _GameTacticalRail extends StatelessWidget {
  const _GameTacticalRail({required this.controller});

  final StudioController controller;

  @override
  Widget build(BuildContext context) {
    return Container(
      width: 268,
      decoration: const BoxDecoration(
        color: StudioColors.panel,
        border: Border(left: BorderSide(color: StudioColors.border)),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Container(
            padding: const EdgeInsets.fromLTRB(10, 8, 10, 4),
            decoration: const BoxDecoration(
              border: Border(bottom: BorderSide(color: StudioColors.border)),
            ),
            child: Column(
              children: [
                const Align(
                  alignment: Alignment.centerLeft,
                  child: SectionHeader('Tactical Map'),
                ),
                Center(child: Minimap(controller: controller)),
              ],
            ),
          ),
          const Padding(
            padding: EdgeInsets.fromLTRB(10, 8, 10, 0),
            child: SectionHeader('Command & Production'),
          ),
          Expanded(child: ProductionPanel(controller: controller)),
        ],
      ),
    );
  }
}

class _UndoIntent extends Intent {
  const _UndoIntent();
}

class _RedoIntent extends Intent {
  const _RedoIntent();
}

class _DeleteSelectedIntent extends Intent {
  const _DeleteSelectedIntent();
}

/// Escape intent for backing out of structure placement.
class _CancelPlacementIntent extends Intent {
  const _CancelPlacementIntent();
}

/// Camera pan by a screen-space direction. [code] is the physical key code, used
/// to track the hold so the repeat loop knows when to stop.
class _PanIntent extends Intent {
  const _PanIntent(this.code);

  /// Physical key code, so the repeat loop can match it against key-up events.
  final int code;
}

class _HoldIntent extends Intent {
  const _HoldIntent();
}

class _AttackMoveIntent extends Intent {
  const _AttackMoveIntent();
}

class _StopIntent extends Intent {
  const _StopIntent();
}

class _WholeMapIntent extends Intent {
  const _WholeMapIntent();
}

class _CentreIntent extends Intent {
  const _CentreIntent();
}

class _ZoomOutIntent extends Intent {
  const _ZoomOutIntent();
}
