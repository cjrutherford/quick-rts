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

/// Every control in the game, grouped. Keep in step with the Shortcuts table in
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
    ControlEntry(['Right-click mine / rift'], 'Gather (Harvesters selected)'),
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
    ControlEntry(['BUILD button'], 'Start placing a structure (right-hand rail)'),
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
    ControlEntry(['F10'], 'Open this controls list', bound: LogicalKeyboardKey.f10),
    ControlEntry(['Objectives panel'], 'Top-left: what the mission needs'),
    ControlEntry(['Gold / Aether / SUP'], 'Top bar: resources and supply'),
  ]),
];

/// Opens the controls reference. Safe to call repeatedly (F10 mashing).
Future<void> showControlsReference(
  BuildContext context,
  StudioController controller,
) async {
  if (controller.controlsReferenceOpen) return;
  controller.controlsReferenceOpen = true;
  try {
    await showDialog<void>(
      context: context,
      builder: (_) => ControlsReferenceDialog(controller: controller),
    );
  } finally {
    controller.controlsReferenceOpen = false;
  }
}

class ControlsReferenceDialog extends StatelessWidget {
  const ControlsReferenceDialog({required this.controller, super.key});

  final StudioController controller;

  @override
  Widget build(BuildContext context) {
    return Dialog(
      backgroundColor: StudioColors.panel,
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
              const SizedBox(height: 8),
              Expanded(
                child: ListView(
                  children: [
                    for (final group in controlGroups) ...[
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
                            children: [
                              SizedBox(
                                width: 280,
                                child: Wrap(
                                  spacing: 4,
                                  runSpacing: 4,
                                  children: [for (final k in e.keys) KeyCap(k)],
                                ),
                              ),
                              Expanded(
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
              Row(
                children: [
                  OutlinedButton.icon(
                    onPressed: () {
                      Navigator.of(context).pop();
                      controller.replayTutorial();
                    },
                    icon: const Icon(Icons.school, size: 16),
                    label: const Text('Basic Training'),
                  ),
                  const SizedBox(width: 8),
                  OutlinedButton.icon(
                    onPressed: () => showSaveDialog(context, controller),
                    icon: const Icon(Icons.save_alt, size: 16),
                    label: const Text('Save data'),
                  ),
                  const Spacer(),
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
