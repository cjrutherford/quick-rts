import 'dart:async';

import 'package:flutter/foundation.dart'
    show debugPrint, defaultTargetPlatform, kIsWeb;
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
import 'src/ui/game/campaign_title.dart';
import 'src/ui/game/controls_reference.dart';
import 'src/ui/game/tutorial_overlay.dart';
import 'src/ui/game/game_hud.dart';
import 'src/ui/game/mission_overlay.dart';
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
  if (!kIsWeb &&
      (defaultTargetPlatform == TargetPlatform.android ||
          defaultTargetPlatform == TargetPlatform.iOS)) {
    runApp(
      MaterialApp(
        debugShowCheckedModeBanner: false,
        theme: buildStudioTheme(),
        home: const Scaffold(
          body: SafeArea(
            child: Center(
              child: SingleChildScrollView(
                padding: EdgeInsets.all(28),
                child: Text(
                  'Quick-RTS requires a computer with a keyboard and mouse. '
                  'Open the campaign or studio on desktop to continue.',
                  textAlign: TextAlign.center,
                ),
              ),
            ),
          ),
        ),
      ),
    );
    return;
  }
  try {
    if (kIsWeb) {
      await BrowserContextMenu.disableContextMenu();
      await initWebEngine().timeout(_engineInitTimeout);
    } else {
      await RustLib.init(
        forceSameCodegenVersion: false,
      ).timeout(_engineInitTimeout);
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
        home: ControlsHotkeyScope(
          child: EngineUnavailable(error: error, isWeb: kIsWeb),
        ),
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
  const EngineUnavailable({
    required this.error,
    required this.isWeb,
    super.key,
  });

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
                    Icon(
                      Icons.error_outline,
                      color: StudioColors.crimson,
                      size: 28,
                    ),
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
                const SizedBox(height: 16),
                OutlinedButton.icon(
                  onPressed: () => showControlsReference(context, null),
                  icon: const Icon(Icons.keyboard, size: 16),
                  label: const Text('Controls (F10)'),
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
  final _shortcuts = _TypingAwareShortcuts();
  late final StudioController _controller;
  bool _titleVisible = true;

  @override
  void initState() {
    super.initState();
    _controller = StudioController();
    unawaited(_controller.init());
  }

  @override
  void dispose() {
    _controller.releaseAllCameraKeys();
    _shortcuts.dispose();
    _controller.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: _controller,
      builder: (context, _) {
        if (_controller.isStandaloneGameBuild && _titleVisible) {
          return MaterialApp(
            debugShowCheckedModeBanner: false,
            theme: buildStudioTheme(),
            home: ControlsHotkeyScope(
              controller: _controller,
              child: CampaignTitle(
                controller: _controller,
                onContinue: () => setState(() => _titleVisible = false),
              ),
            ),
          );
        }
        // The briefing is a full screen, not an overlay: it is where the
        // objective is explained, and a corner of it would defeat that.
        if (_controller.briefingVisible) {
          return MaterialApp(
            debugShowCheckedModeBanner: false,
            theme: buildStudioTheme(),
            home: ControlsHotkeyScope(
              controller: _controller,
              child: BriefingScreen(
                controller: _controller,
                onBackToTitle: _controller.isStandaloneGameBuild
                    ? () => setState(() => _titleVisible = true)
                    : null,
              ),
            ),
          );
        }
        return ControlsHotkeyScope(
          controller: _controller,
          // The studio view autofocuses its own Focus below its Shortcuts; an
          // autofocusing scope here would steal focus and disconnect every
          // game/editor binding.
          autofocus: false,
          child: Shortcuts.manager(
            // Escape backs out of placement. Without this the only way out is the
            // panel button, and a mode that swallows the left mouse button must
            // not be able to trap the pointer.
            manager: _shortcuts
              ..shortcuts = <ShortcutActivator, Intent>{
                const SingleActivator(LogicalKeyboardKey.escape):
                    _CancelPlacementIntent(),
                for (final key in CanvasView.cameraKeys.entries)
                  SingleActivator(key.key): _PanIntent(key.value),
                // Commands, on the function row so nothing collides with WASD pan.
                // These must match the keys printed on the command card; a card that
                // advertises a shortcut which does nothing is worse than no card.
                const SingleActivator(LogicalKeyboardKey.f1): _StopIntent(),
                const SingleActivator(LogicalKeyboardKey.f2): _HoldIntent(),
                const SingleActivator(LogicalKeyboardKey.f3):
                    _AttackMoveIntent(),
                const SingleActivator(LogicalKeyboardKey.f4): _CentreIntent(),
                const SingleActivator(LogicalKeyboardKey.f5): _WholeMapIntent(),
                const SingleActivator(
                  LogicalKeyboardKey.keyO,
                  includeRepeats: false,
                ): _ObjectivesIntent(),
                const SingleActivator(LogicalKeyboardKey.keyZ, shift: true):
                    _ZoomOutIntent(),
                const SingleActivator(LogicalKeyboardKey.keyZ, control: true):
                    _UndoIntent(),
                const SingleActivator(LogicalKeyboardKey.keyY, control: true):
                    _RedoIntent(),
                const SingleActivator(LogicalKeyboardKey.delete):
                    _DeleteSelectedIntent(),
                const SingleActivator(
                  LogicalKeyboardKey.space,
                  includeRepeats: false,
                ): _AlertJumpIntent(),
                // Classic RTS Control Groups: Ctrl+1..9 assigns, 1..9 recalls
                // (double-tap centers camera on the squad).
                for (var i = 0; i < 9; i++) ...{
                  SingleActivator(_digitKeys[i], control: true):
                      _AssignGroupIntent(i + 1),
                  SingleActivator(_digitKeys[i]): _RecallGroupIntent(i + 1),
                },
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
                    if (!_controller.isGameMode &&
                        _controller.selectedUnits.isNotEmpty) {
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
                    _controller.holdCameraKey(intent.code);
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
                _ObjectivesIntent: CallbackAction<_ObjectivesIntent>(
                  onInvoke: (_) {
                    if (_controller.isGameMode) _controller.cycleObjectives();
                    return null;
                  },
                ),
                _CentreIntent: CallbackAction<_CentreIntent>(
                  onInvoke: (_) {
                    _controller.focusCamera(0, 0);
                    return null;
                  },
                ),
                _AlertJumpIntent: CallbackAction<_AlertJumpIntent>(
                  onInvoke: (_) {
                    if (_controller.isGameMode &&
                        _controller.lastAlert != null) {
                      _controller.alertJumpPending = true;
                    }
                    return null;
                  },
                ),
                _AssignGroupIntent: CallbackAction<_AssignGroupIntent>(
                  onInvoke: (intent) {
                    if (_controller.isGameMode || _controller.isPlaying) {
                      _controller.assignControlGroup(intent.slot);
                    }
                    return null;
                  },
                ),
                _RecallGroupIntent: CallbackAction<_RecallGroupIntent>(
                  onInvoke: (intent) {
                    if (_controller.isGameMode || _controller.isPlaying) {
                      _controller.recallControlGroup(intent.slot);
                    }
                    return null;
                  },
                ),
                _ZoomOutIntent: CallbackAction<_ZoomOutIntent>(
                  onInvoke: (_) {
                    _controller.zoomCamera(
                      0.8,
                      _controller.camX,
                      _controller.camY,
                    );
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
                            if (!_controller.isGameMode)
                              LeftPanel(controller: _controller),
                            Expanded(
                              child: Column(
                                crossAxisAlignment: CrossAxisAlignment.stretch,
                                children: [
                                  if (_controller.isGameMode)
                                    GameHud(controller: _controller)
                                  else
                                    EditorToolbar(controller: _controller),
                                  Expanded(
                                    child: Container(
                                      color: StudioColors.sunken,
                                      child: Stack(
                                        fit: StackFit.expand,
                                        children: [
                                          CanvasView(controller: _controller),
                                          if (_controller.isGameMode)
                                            MissionOverlay(
                                              controller: _controller,
                                            ),
                                          OutcomeOverlay(
                                            controller: _controller,
                                          ),
                                          TutorialOverlay(
                                            controller: _controller,
                                          ),
                                          if (_controller.missionComplete)
                                            MissionCompleteScreen(
                                              controller: _controller,
                                            ),
                                        ],
                                      ),
                                    ),
                                  ),
                                  if (_controller.isGameMode)
                                    _CommandDeck(controller: _controller)
                                  else
                                    CommandCard(controller: _controller),
                                  if (!_controller.isGameMode)
                                    StatusBar(controller: _controller),
                                ],
                              ),
                            ),
                            if (!_controller.isGameMode)
                              Inspector(controller: _controller),
                          ],
                        ),
                      ),
                    ],
                  ),
                ),
              ),
            ),
          ),
        );
      },
    );
  }
}

class _CommandDeck extends StatelessWidget {
  const _CommandDeck({required this.controller});
  final StudioController controller;

  @override
  Widget build(BuildContext context) {
    return Container(
      height: 204,
      decoration: const BoxDecoration(
        color: StudioColors.panel,
        border: Border(top: BorderSide(color: StudioColors.borderStrong)),
      ),
      child: LayoutBuilder(
        builder: (context, bounds) {
          final deck = Row(
            children: [
              _TacticalMap(controller: controller),
              SizedBox(
                width: 264,
                child: Padding(
                  padding: const EdgeInsets.symmetric(horizontal: 12),
                  child: Column(
                    mainAxisAlignment: MainAxisAlignment.spaceEvenly,
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [
                      const SectionHeader('Command & Production'),
                      CommandCard(controller: controller),
                      _ControlGroupsBar(controller: controller),
                      ProductionSupply(controller: controller),
                    ],
                  ),
                ),
              ),
              const VerticalDivider(width: 1),
              Expanded(child: ProductionPanel(controller: controller)),
            ],
          );
          if (bounds.maxWidth >= 950) return deck;
          return SingleChildScrollView(
            scrollDirection: Axis.horizontal,
            child: SizedBox(width: 950, child: deck),
          );
        },
      ),
    );
  }
}

class _TacticalMap extends StatelessWidget {
  const _TacticalMap({required this.controller});

  final StudioController controller;

  @override
  Widget build(BuildContext context) {
    return Container(
      width: 206,
      padding: const EdgeInsets.fromLTRB(8, 2, 8, 0),
      decoration: BoxDecoration(
        color: StudioColors.panel.withValues(alpha: .94),
        border: Border.all(color: StudioColors.borderStrong),
        borderRadius: BorderRadius.circular(6),
      ),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          Row(
            children: [
              const Expanded(child: SectionHeader('Tactical Map')),
              if (controller.lastAlert != null)
                Tooltip(
                  message: 'Jump to latest alert (Space)',
                  child: InkWell(
                    onTap: controller.jumpToLastAlert,
                    borderRadius: BorderRadius.circular(4),
                    child: Container(
                      padding: const EdgeInsets.symmetric(
                        horizontal: 6,
                        vertical: 2,
                      ),
                      margin: const EdgeInsets.only(right: 6),
                      decoration: BoxDecoration(
                        color: StudioColors.crimson.withValues(alpha: 0.22),
                        borderRadius: BorderRadius.circular(4),
                        border: Border.all(color: StudioColors.crimson),
                      ),
                      child: const Text(
                        '!',
                        style: TextStyle(
                          fontSize: 9,
                          fontWeight: FontWeight.bold,
                          color: Color(0xFFFCA5A5),
                        ),
                      ),
                    ),
                  ),
                ),
              Tooltip(
                message: controller.fogOfWarEnabled
                    ? 'Fog of War: ON (click to toggle)'
                    : 'Fog of War: OFF (click to toggle)',
                child: InkWell(
                  onTap: controller.toggleFogOfWar,
                  borderRadius: BorderRadius.circular(4),
                  child: Container(
                    padding: const EdgeInsets.symmetric(
                      horizontal: 6,
                      vertical: 2,
                    ),
                    decoration: BoxDecoration(
                      color: controller.fogOfWarEnabled
                          ? StudioColors.violetWash
                          : StudioColors.surfaceAlt,
                      borderRadius: BorderRadius.circular(4),
                      border: Border.all(
                        color: controller.fogOfWarEnabled
                            ? StudioColors.violet
                            : StudioColors.border,
                      ),
                    ),
                    child: Text(
                      controller.fogOfWarEnabled ? 'FOW' : 'ALL',
                      style: TextStyle(
                        fontSize: 9,
                        fontWeight: FontWeight.bold,
                        color: controller.fogOfWarEnabled
                            ? Colors.white
                            : StudioColors.textMuted,
                      ),
                    ),
                  ),
                ),
              ),
            ],
          ),
          Expanded(
            child: Center(child: Minimap(controller: controller, side: 156)),
          ),
        ],
      ),
    );
  }
}

/// Leaves printable and editing keys to a focused text field. A shortcut that
/// claims a letter stops it being typed, and most of this table is letters.
class _TypingAwareShortcuts extends ShortcutManager {
  @override
  KeyEventResult handleKeypress(BuildContext context, KeyEvent event) {
    final focus = FocusManager.instance.primaryFocus?.context;
    final typing = focus?.findAncestorWidgetOfExactType<EditableText>() != null;
    if (typing) {
      final key = event.logicalKey;
      final printable =
          key.keyLabel.length == 1 || key == LogicalKeyboardKey.space;
      final command = HardwareKeyboard.instance.isControlPressed;
      if ((printable && !command) || _editingKeys.contains(key)) {
        return KeyEventResult.ignored;
      }
    }
    return super.handleKeypress(context, event);
  }

  static final _editingKeys = {
    LogicalKeyboardKey.delete,
    LogicalKeyboardKey.arrowLeft,
    LogicalKeyboardKey.arrowRight,
    LogicalKeyboardKey.arrowUp,
    LogicalKeyboardKey.arrowDown,
  };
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

class _ObjectivesIntent extends Intent {
  const _ObjectivesIntent();
}

class _CentreIntent extends Intent {
  const _CentreIntent();
}

class _ZoomOutIntent extends Intent {
  const _ZoomOutIntent();
}

class _AlertJumpIntent extends Intent {
  const _AlertJumpIntent();
}

class _AssignGroupIntent extends Intent {
  const _AssignGroupIntent(this.slot);
  final int slot;
}

class _RecallGroupIntent extends Intent {
  const _RecallGroupIntent(this.slot);
  final int slot;
}

const List<LogicalKeyboardKey> _digitKeys = <LogicalKeyboardKey>[
  LogicalKeyboardKey.digit1,
  LogicalKeyboardKey.digit2,
  LogicalKeyboardKey.digit3,
  LogicalKeyboardKey.digit4,
  LogicalKeyboardKey.digit5,
  LogicalKeyboardKey.digit6,
  LogicalKeyboardKey.digit7,
  LogicalKeyboardKey.digit8,
  LogicalKeyboardKey.digit9,
];

/// Compact RTS Control Groups bar (`1..6`, Ctrl+1..9 assigns, click or tap key
/// recalls, double-tap centers camera).
class _ControlGroupsBar extends StatelessWidget {
  const _ControlGroupsBar({required this.controller});
  final StudioController controller;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.only(bottom: 4),
      child: Row(
        mainAxisAlignment: MainAxisAlignment.spaceBetween,
        children: [
          for (var slot = 1; slot <= 6; slot++)
            _GroupChip(slot: slot, controller: controller),
        ],
      ),
    );
  }
}

class _GroupChip extends StatelessWidget {
  const _GroupChip({required this.slot, required this.controller});
  final int slot;
  final StudioController controller;

  @override
  Widget build(BuildContext context) {
    final count = controller.controlGroupCount(slot);
    final active = count > 0;
    return Tooltip(
      message: active
          ? 'Group $slot ($count units) — click or press $slot (double-tap to center); Ctrl+$slot to reassign'
          : 'Group $slot (empty) — select units and press Ctrl+$slot or right-click to assign',
      child: GestureDetector(
        onSecondaryTap: () => controller.assignControlGroup(slot),
        child: InkWell(
          onTap: () => active
              ? controller.recallControlGroup(slot)
              : controller.assignControlGroup(slot),
          borderRadius: BorderRadius.circular(4),
          child: Container(
            width: 38,
            padding: const EdgeInsets.symmetric(vertical: 3),
            decoration: BoxDecoration(
              color: active
                  ? StudioColors.emerald.withValues(alpha: 0.16)
                  : StudioColors.surfaceAlt,
              borderRadius: BorderRadius.circular(4),
              border: Border.all(
                color: active ? StudioColors.emerald : StudioColors.border,
              ),
            ),
            child: Center(
              child: Text(
                active ? '$slot:$count' : '$slot',
                style: TextStyle(
                  fontSize: 9.5,
                  fontWeight: FontWeight.bold,
                  color: active ? StudioColors.emerald : StudioColors.textMuted,
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}
