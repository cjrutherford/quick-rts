import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../../state/studio_controller.dart';
import '../shared.dart';
import 'save_dialog.dart';
import 'tutorial_overlay.dart';

/// One row of the controls list.
class ControlEntry {
  const ControlEntry(this.keys, this.action, {this.bound});

  /// Keycap labels shown for the entry.
  final List<String> keys;
  final String action;

  /// The keyboard shortcut this row advertises, when it is a plain
  /// `SingleActivator` in the app's table. Tests check these are bound.
  final LogicalKeyboardKey? bound;
}

class ControlGroup {
  const ControlGroup(this.title, this.entries);
  final String title;
  final List<ControlEntry> entries;
}

/// Every gameplay control, grouped. Keep in step with the Shortcuts table in
/// main.dart and the pointer handling in canvas_view.dart.
const List<ControlGroup> controlGroups = [
  ControlGroup('Camera', [
    ControlEntry(
      ['W', 'A', 'S', 'D'],
      'Pan camera (hold)',
      bound: LogicalKeyboardKey.keyW,
    ),
    ControlEntry(['Arrow keys'], 'Pan camera (hold)', bound: LogicalKeyboardKey.arrowUp),
    ControlEntry(['Mouse at screen edge'], 'Edge scroll'),
    ControlEntry(['Middle-drag'], 'Pan camera'),
    ControlEntry(['Space', '+ left-drag'], 'Pan camera'),
    ControlEntry(['Mouse wheel'], 'Zoom at cursor'),
    ControlEntry(['Shift', 'Z'], 'Zoom out', bound: LogicalKeyboardKey.keyZ),
    ControlEntry(['F5'], 'Toggle whole-map view', bound: LogicalKeyboardKey.f5),
    ControlEntry(
      ['O'],
      'Objectives: list, reasons, hidden',
      bound: LogicalKeyboardKey.keyO,
    ),
    ControlEntry(['F4'], 'Centre camera', bound: LogicalKeyboardKey.f4),
    ControlEntry(['Space'], 'Jump to last alert', bound: LogicalKeyboardKey.space),
  ]),
  ControlGroup('Selection', [
    ControlEntry(['Left-click'], 'Select a unit'),
    ControlEntry(['Left-drag'], 'Box select'),
    ControlEntry(['Shift', '+ click/drag'], 'Add to selection'),
    ControlEntry(['Ctrl', '+ click'], 'Remove from selection'),
    ControlEntry(['Double-click'], 'Select all of that type on screen'),
  ]),
  ControlGroup('Orders', [
    ControlEntry(['Right-click ground'], 'Move'),
    ControlEntry(['Right-click enemy'], 'Attack'),
    ControlEntry(['Right-click gold'], 'Harvester repeats trips to a Refinery'),
    ControlEntry([
      'Harvester',
    ], 'Automatically repairs nearby friendly units and buildings'),
    ControlEntry(['Aether counter'], 'Click to cycle through remaining rifts'),
    ControlEntry(['Build Refinery'], 'Place on an Aether Rift to extract automatically'),
    ControlEntry(['Supply Depot'], 'Build to increase supply by 10'),
    ControlEntry([
      'Right-click ground',
    ], 'Set a selected production building’s rally flag'),
    ControlEntry(['F3', '+ left-click'], 'Attack-move', bound: LogicalKeyboardKey.f3),
    ControlEntry(['F1'], 'Stop', bound: LogicalKeyboardKey.f1),
    ControlEntry(['F2'], 'Hold position', bound: LogicalKeyboardKey.f2),
  ]),
  ControlGroup('Control groups', [
    ControlEntry(
      ['Ctrl', '1-9'],
      'Assign selected units to a group',
      bound: LogicalKeyboardKey.digit1,
    ),
    ControlEntry(['1-9'], 'Select a group', bound: LogicalKeyboardKey.digit1),
    ControlEntry(['1-9', '1-9'], 'Double-tap: select and centre camera on group'),
  ]),
  ControlGroup('Economy & building', [
    ControlEntry(['BUILD button'], 'Start placing a structure (bottom panel)'),
    ControlEntry(['Left-click'], 'Place the structure'),
    ControlEntry(['Esc'], 'Cancel placement', bound: LogicalKeyboardKey.escape),
    ControlEntry(['Click building'], 'Show its Train buttons'),
    ControlEntry(['Train button'], 'Queue a unit (costs gold/aether and supply)'),
    ControlEntry(
      ['Auto'],
      'Idle Harvesters repair nearby damaged buildings; '
      'signature abilities trigger on their own',
    ),
  ]),
  ControlGroup('Interface', [
    ControlEntry(['Click minimap'], 'Move camera'),
    ControlEntry(
      ['F10', 'or ?'],
      'Open this controls list',
      bound: LogicalKeyboardKey.f10,
    ),
    ControlEntry([
      'Objectives panel',
    ], 'Click the crosshair beside an order to locate it'),
    ControlEntry(['Gold / Aether / SUP'], 'Top bar: resources and supply'),
  ]),
];

/// Controls of the map / mission editor ("studio") view. Mouse rows mirror
/// `_onPointerDown` in canvas_view.dart, key rows mirror the Shortcuts table in
/// main.dart. Nothing is listed here that is not actually wired.
const List<ControlGroup> editorControlGroups = [
  ControlGroup('Editor: mouse (by toolbar tool)', [
    ControlEntry(['Select tool', 'click / drag'], 'Select a unit / box select'),
    ControlEntry(['Select tool', 'double-click'], 'Select all of that unit type'),
    ControlEntry([
      'Place Selected Unit',
    ], 'Left-click places the unit chosen in the panel'),
    ControlEntry(['Quick Spawn Vanguard'], 'Left-click spawns a player unit'),
    ControlEntry(['Quick Spawn Swarm'], 'Left-click spawns an enemy unit'),
    ControlEntry(['Gold Mine / Aether Rift'], 'Left-click spawns that resource node'),
    ControlEntry([
      'Paint Wall / Erase Wall',
    ], 'Click or hold and drag to paint obstacles'),
    ControlEntry([
      'Raise / Lower Terrain',
    ], 'Click or hold and drag; strength from the Brush Strength slider'),
    ControlEntry([
      'Paint / Erase Water',
    ], 'Click or hold and drag; size from the Brush Size slider'),
    ControlEntry([
      'Brush sliders',
    ], 'Left panel, MAP & UNITS tab: Brush Size and Strength'),
    ControlEntry(['Right-click'], 'Move selected units (any tool)'),
  ]),
  ControlGroup('Editor: keyboard', [
    ControlEntry(
      ['Ctrl', 'Z'],
      'Undo (editor only, not in game mode)',
      bound: LogicalKeyboardKey.keyZ,
    ),
    ControlEntry(
      ['Ctrl', 'Y'],
      'Redo (editor only, not in game mode)',
      bound: LogicalKeyboardKey.keyY,
    ),
    ControlEntry(
      ['Delete'],
      'Remove the selected units (editor only)',
      bound: LogicalKeyboardKey.delete,
    ),
    ControlEntry(['Esc'], 'Cancel structure placement', bound: LogicalKeyboardKey.escape),
    ControlEntry(
      ['W', 'A', 'S', 'D'],
      'Pan camera (hold)',
      bound: LogicalKeyboardKey.keyW,
    ),
    ControlEntry(['Arrow keys'], 'Pan camera (hold)', bound: LogicalKeyboardKey.arrowUp),
    ControlEntry(['Mouse wheel'], 'Zoom at cursor'),
    ControlEntry(['Middle-drag'], 'Pan camera (any tool)'),
    ControlEntry(['Space', '+ left-drag'], 'Pan camera (any tool)'),
    ControlEntry(['Shift', 'Z'], 'Zoom out', bound: LogicalKeyboardKey.keyZ),
    ControlEntry(['F4'], 'Centre camera', bound: LogicalKeyboardKey.f4),
    ControlEntry(['F5'], 'Toggle whole-map view', bound: LogicalKeyboardKey.f5),
  ]),
  ControlGroup('Editor: while playtesting (PLAY)', [
    ControlEntry(['F1'], 'Stop selected units', bound: LogicalKeyboardKey.f1),
    ControlEntry(['F2'], 'Hold position', bound: LogicalKeyboardKey.f2),
    ControlEntry(
      ['F3', '+ left-click'],
      'Attack-move selected units',
      bound: LogicalKeyboardKey.f3,
    ),
    ControlEntry(
      ['Ctrl', '1-9'],
      'Assign selected units to a control group',
      bound: LogicalKeyboardKey.digit1,
    ),
    ControlEntry(['1-9'], 'Select a control group', bound: LogicalKeyboardKey.digit1),
    ControlEntry(['Space alert jump'], 'Game mode only; does nothing in the editor'),
  ]),
];

/// Controls on the campaign list / briefing and other full screens.
const List<ControlGroup> menuControlGroups = [
  ControlGroup('Menus & campaign', [
    ControlEntry(
      ['F10', 'or ?'],
      'Open this controls list (any screen)',
      bound: LogicalKeyboardKey.f10,
    ),
    ControlEntry(['Esc'], 'Close this list'),
    ControlEntry(['Controls button'], 'Opens this list from the briefing and HUD'),
  ]),
];

/// Which part of the app the sheet is describing.
enum ControlsContext { gameplay, editor, menus }

class ControlSection {
  const ControlSection(this.context, this.title, this.groups);
  final ControlsContext context;
  final String title;
  final List<ControlGroup> groups;
}

const List<ControlSection> controlSections = [
  ControlSection(ControlsContext.gameplay, 'Gameplay', controlGroups),
  ControlSection(ControlsContext.editor, 'Editor', editorControlGroups),
  ControlSection(ControlsContext.menus, 'Menus', menuControlGroups),
];

/// Which section is relevant right now. Without a controller (engine failed to
/// load) only the menu section applies.
ControlsContext currentControlsContext(StudioController? c) {
  if (c == null || c.briefingVisible) return ControlsContext.menus;
  return c.isGameMode ? ControlsContext.gameplay : ControlsContext.editor;
}

bool _controlsReferenceOpen = false;

/// Opens the controls reference. Safe to call repeatedly (F10 mashing); a second
/// call while one is showing does nothing. [controller] is null on screens that
/// have none, which hides the controller-dependent buttons.
Future<void> showControlsReference(
  BuildContext context,
  StudioController? controller,
) async {
  if (_controlsReferenceOpen) return;
  _controlsReferenceOpen = true;
  try {
    await showDialog<void>(
      context: context,
      builder: (_) => ControlsReferenceDialog(controller: controller),
    );
  } finally {
    _controlsReferenceOpen = false;
  }
}

/// Binds F10 (always) and `?` (when no text field has focus) around [child] to
/// open the controls sheet. Installed once per top-level screen so every mode
/// has the hotkey.
///
/// [autofocus] must be false when [child] owns an autofocused [Focus] of its
/// own (the studio/game view). Flutter gives autofocus to the first requester,
/// which is this outer node; key events then start *above* the child's
/// [Shortcuts] and never reach its bindings (WASD, Shift+Z, F1-F5, ...).
class ControlsHotkeyScope extends StatelessWidget {
  const ControlsHotkeyScope({
    required this.child,
    this.controller,
    this.autofocus = true,
    super.key,
  });

  final StudioController? controller;
  final Widget child;
  final bool autofocus;

  @override
  Widget build(BuildContext context) {
    return Shortcuts(
      shortcuts: const <ShortcutActivator, Intent>{
        SingleActivator(LogicalKeyboardKey.f10): _OpenControlsIntent(),
        CharacterActivator('?'): _OpenControlsIntent(typing: true),
      },
      child: Actions(
        actions: {
          _OpenControlsIntent: _OpenControlsAction(
            () => showControlsReference(context, controller),
          ),
        },
        child: Focus(autofocus: autofocus, child: child),
      ),
    );
  }
}

class _OpenControlsIntent extends Intent {
  const _OpenControlsIntent({this.typing = false});

  /// True for the printable `?` key, which must not steal typing.
  final bool typing;
}

class _OpenControlsAction extends Action<_OpenControlsIntent> {
  _OpenControlsAction(this._open);
  final VoidCallback _open;

  @override
  bool isEnabled(_OpenControlsIntent intent) {
    if (!intent.typing) return true;
    final focus = FocusManager.instance.primaryFocus;
    return focus?.context?.findAncestorWidgetOfExactType<EditableText>() == null;
  }

  @override
  Object? invoke(_OpenControlsIntent intent) {
    _open();
    return null;
  }
}

/// Small keyboard button for toolbars and overlays.
class ControlsButton extends StatelessWidget {
  const ControlsButton({this.controller, super.key});
  final StudioController? controller;

  @override
  Widget build(BuildContext context) {
    return IconButton(
      tooltip: 'Controls (F10)',
      onPressed: () => showControlsReference(context, controller),
      icon: const Icon(Icons.help_outline, size: 18, color: StudioColors.textPrimary),
      visualDensity: VisualDensity.compact,
    );
  }
}

class ControlsReferenceDialog extends StatefulWidget {
  const ControlsReferenceDialog({this.controller, super.key});

  final StudioController? controller;

  @override
  State<ControlsReferenceDialog> createState() => _ControlsReferenceDialogState();
}

class _ControlsReferenceDialogState extends State<ControlsReferenceDialog> {
  late ControlsContext _selected = currentControlsContext(widget.controller);

  @override
  void dispose() {
    // Also cleared here so a dialog torn down with its navigator (never popped)
    // cannot leave the guard stuck.
    _controlsReferenceOpen = false;
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final controller = widget.controller;
    final home = currentControlsContext(controller);
    final section = controlSections.firstWhere((s) => s.context == _selected);
    final ordered = [
      controlSections.firstWhere((s) => s.context == home),
      ...controlSections.where((s) => s.context != home),
    ];
    return Dialog(
      backgroundColor: StudioColors.panel,
      insetPadding: const EdgeInsets.all(12),
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 720, maxHeight: 640),
        child: Padding(
          padding: const EdgeInsets.all(16),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Row(
                children: [
                  const Icon(Icons.keyboard, color: StudioColors.violetSoft, size: 20),
                  const SizedBox(width: 8),
                  const Expanded(
                    child: Text(
                      'Controls',
                      style: TextStyle(
                        color: Colors.white,
                        fontSize: 18,
                        fontWeight: FontWeight.bold,
                      ),
                    ),
                  ),
                  IconButton(
                    tooltip: 'Close',
                    onPressed: () => Navigator.of(context).pop(),
                    icon: const Icon(Icons.close, color: StudioColors.textMuted),
                  ),
                ],
              ),
              Wrap(
                spacing: 8,
                children: [
                  for (final s in ordered)
                    ChoiceChip(
                      label: Text(s.context == home ? '${s.title} (here)' : s.title),
                      selected: s.context == _selected,
                      onSelected: (_) => setState(() => _selected = s.context),
                    ),
                ],
              ),
              const SizedBox(height: 8),
              Expanded(
                child: ListView(
                  children: [
                    for (final group in section.groups) ...[
                      Padding(
                        padding: const EdgeInsets.only(top: 10, bottom: 6),
                        child: Text(
                          group.title.toUpperCase(),
                          style: const TextStyle(
                            color: StudioColors.violetSoft,
                            fontSize: 11,
                            fontWeight: FontWeight.bold,
                            letterSpacing: 0.8,
                          ),
                        ),
                      ),
                      for (final e in group.entries)
                        Padding(
                          padding: const EdgeInsets.symmetric(vertical: 3),
                          child: Row(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: [
                              Expanded(
                                flex: 5,
                                child: Wrap(
                                  spacing: 4,
                                  runSpacing: 4,
                                  children: [for (final k in e.keys) KeyCap(k)],
                                ),
                              ),
                              Expanded(
                                flex: 6,
                                child: Text(
                                  e.action,
                                  style: const TextStyle(
                                    color: StudioColors.textPrimary,
                                    fontSize: 12,
                                  ),
                                ),
                              ),
                            ],
                          ),
                        ),
                    ],
                  ],
                ),
              ),
              const SizedBox(height: 8),
              Wrap(
                spacing: 8,
                runSpacing: 8,
                crossAxisAlignment: WrapCrossAlignment.center,
                children: [
                  if (controller != null && controller.isGameMode)
                    OutlinedButton.icon(
                      onPressed: () {
                        Navigator.of(context).pop();
                        controller.replayTutorial();
                      },
                      icon: const Icon(Icons.school, size: 16),
                      label: const Text('Basic Training'),
                    ),
                  if (controller != null)
                    OutlinedButton.icon(
                      onPressed: () => showSaveDialog(context, controller),
                      icon: const Icon(Icons.save_alt, size: 16),
                      label: const Text('Save data'),
                    ),
                  FilledButton(
                    onPressed: () => Navigator.of(context).pop(),
                    child: const Text('Close'),
                  ),
                ],
              ),
            ],
          ),
        ),
      ),
    );
  }
}
