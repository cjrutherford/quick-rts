import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../../state/studio_controller.dart';
import '../shared.dart';

/// Command card along the bottom edge.
///
/// The selected unit's orders, with the hotkey printed on each. Keys are the
/// point: a player who learns `A` is attack-move stops reading the card, and a
/// card without visible keys teaches the shortcut only by accident.
class CommandCard extends StatelessWidget {
  const CommandCard({required this.controller, super.key});

  final StudioController controller;

  /// F1-F5 rather than letters.
  ///
  /// WASD and the arrows are the camera, so any letter command would either
  /// collide with panning or have to be displaced somewhere unhelpful. The
  /// function row is unambiguous, and it is what the plan called for.
  static const List<(LogicalKeyboardKey, String, IconData)> _commands = [
    (LogicalKeyboardKey.f1, 'Stop', Icons.stop_circle_outlined),
    (LogicalKeyboardKey.f2, 'Hold', Icons.pause_circle_outline),
    (LogicalKeyboardKey.f3, 'Attack-move', Icons.military_tech),
    (LogicalKeyboardKey.f4, 'Centre', Icons.center_focus_strong),
    (LogicalKeyboardKey.f5, 'Whole map', Icons.zoom_out_map),
  ];

  @override
  Widget build(BuildContext context) {
    final selected = controller.selectedUnits.length;

    if (controller.isGameMode) {
      return Column(
        children: [
          Row(
            mainAxisAlignment: MainAxisAlignment.spaceBetween,
            children: [
              _SelectionSummary(controller: controller),
              Flexible(
                child: FittedBox(
                  fit: BoxFit.scaleDown,
                  child: _ZoomReadout(controller: controller),
                ),
              ),
            ],
          ),
          const SizedBox(height: 7),
          Row(
            mainAxisAlignment: MainAxisAlignment.spaceBetween,
            children: [
              for (final (key, label, icon) in _commands)
                _CommandButton(
                  controller: controller,
                  keyHint: key,
                  label: label,
                  icon: icon,
                  enabled: selected > 0 || label == 'Whole map' || label == 'Centre',
                ),
            ],
          ),
        ],
      );
    }
    return Semantics(
      container: true,
      label: 'Command card. $selected unit(s) selected.',
      child: Container(
        height: 52,
        decoration: const BoxDecoration(
          color: StudioColors.panel,
          border: Border(top: BorderSide(color: StudioColors.border)),
        ),
        padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 6),
        child: Row(
          children: [
            _SelectionSummary(controller: controller),
            const SizedBox(width: 10),
            for (final (key, label, icon) in _commands)
              Padding(
                padding: const EdgeInsets.only(right: 6),
                child: _CommandButton(
                  controller: controller,
                  keyHint: key,
                  label: label,
                  icon: icon,
                  enabled: selected > 0 || label == 'Whole map' || label == 'Centre',
                ),
              ),
            const Spacer(),
            _ZoomReadout(controller: controller),
          ],
        ),
      ),
    );
  }
}

class _SelectionSummary extends StatelessWidget {
  const _SelectionSummary({required this.controller});

  final StudioController controller;

  @override
  Widget build(BuildContext context) {
    final n = controller.selectedUnits.length;
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 4),
      decoration: BoxDecoration(
        color: n > 0 ? StudioColors.violetWash : StudioColors.surface,
        borderRadius: BorderRadius.circular(4),
        border: Border.all(color: n > 0 ? StudioColors.violet : StudioColors.border),
      ),
      child: Text(
        n == 0 ? 'No selection' : '$n selected',
        style: TextStyle(
          fontSize: 11,
          fontWeight: FontWeight.bold,
          color: n > 0 ? StudioColors.textPrimary : StudioColors.textMuted,
        ),
      ),
    );
  }
}

class _CommandButton extends StatelessWidget {
  const _CommandButton({
    required this.controller,
    required this.keyHint,
    required this.label,
    required this.icon,
    required this.enabled,
  });

  final StudioController controller;
  final LogicalKeyboardKey keyHint;
  final String label;
  final IconData icon;
  final bool enabled;

  @override
  Widget build(BuildContext context) {
    // The hotkey is spelled out on the button. A shortcut the player cannot see
    // is a shortcut only the author uses.
    return Semantics(
      button: true,
      enabled: enabled,
      label: '$label (${_keyLabel(keyHint)})',
      child: Tooltip(
        message: '${_keyLabel(keyHint)} — $label',
        child: InkWell(
          onTap: enabled ? () => _run(controller) : null,
          borderRadius: BorderRadius.circular(4),
          child: Container(
            width: controller.isGameMode ? 45 : 58,
            padding: const EdgeInsets.symmetric(vertical: 4),
            decoration: BoxDecoration(
              color: StudioColors.surface,
              borderRadius: BorderRadius.circular(4),
              border: Border.all(
                color: enabled ? StudioColors.border : StudioColors.surfaceAlt,
              ),
            ),
            child: Column(
              mainAxisAlignment: MainAxisAlignment.center,
              children: [
                Icon(
                  icon,
                  size: 15,
                  color: enabled ? StudioColors.violetSoft : StudioColors.textMuted,
                ),
                const SizedBox(height: 1),
                Text(
                  controller.isGameMode
                      ? switch (label) {
                          'Attack-move' => 'Attack',
                          'Whole map' => 'Map',
                          _ => label,
                        }
                      : _keyLabel(keyHint),
                  style: TextStyle(
                    fontSize: 9,
                    fontWeight: FontWeight.bold,
                    color: enabled ? StudioColors.textPrimary : StudioColors.textMuted,
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }

  void _run(StudioController controller) {
    switch (label) {
      case 'Stop':
        controller.commandStop();
      case 'Hold':
        controller.commandHold();
      case 'Attack-move':
        // Follows the cursor until the next click; the canvas routes it.
        controller.armAttackMove();
      case 'Centre':
        controller.focusCamera(0, 0);
      case 'Whole map':
        controller.toggleMaxZoom();
    }
  }

  static String _keyLabel(LogicalKeyboardKey key) {
    final name = key.keyLabel;
    return name.isEmpty ? '?' : name;
  }
}

class _ZoomReadout extends StatelessWidget {
  const _ZoomReadout({required this.controller});

  final StudioController controller;

  @override
  Widget build(BuildContext context) {
    final zoom = controller.camZoom;
    return Tooltip(
      message: 'Camera zoom. Wheel to zoom, middle-drag or WASD to pan.',
      child: Container(
        padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 5),
        decoration: BoxDecoration(
          color: StudioColors.surface,
          borderRadius: BorderRadius.circular(4),
          border: Border.all(color: StudioColors.border),
        ),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            const Icon(Icons.zoom_in, size: 13, color: StudioColors.teal),
            const SizedBox(width: 4),
            Text(
              '${zoom.toStringAsFixed(1)}x',
              style: const TextStyle(
                fontSize: 11,
                fontWeight: FontWeight.bold,
                color: StudioColors.textPrimary,
              ),
            ),
            const SizedBox(width: 8),
            Text(
              '${(2 * controller.camHalfExtent * 100).toStringAsFixed(0)}% view',
              style: const TextStyle(fontSize: 10, color: StudioColors.textMuted),
            ),
          ],
        ),
      ),
    );
  }
}
