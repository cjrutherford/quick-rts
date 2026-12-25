import 'package:flutter/material.dart';

import '../../state/studio_controller.dart';
import '../shared.dart';

/// Bottom status readout.
///
/// Listens to the controller, which notifies at a throttled status rate rather
/// than every frame, so this never drives a 60 Hz rebuild.
class StatusBar extends StatelessWidget {
  const StatusBar({required this.controller, super.key});

  final StudioController controller;

  @override
  Widget build(BuildContext context) {
    final selected = controller.selectedUnits.length;
    return Container(
      height: 28,
      padding: const EdgeInsets.symmetric(horizontal: 12),
      decoration: const BoxDecoration(
        color: StudioColors.panel,
        border: Border(top: BorderSide(color: StudioColors.border)),
      ),
      child: LayoutBuilder(
        builder: (_, bounds) {
          final diagnostics =
              'Checksum: 0x${controller.simulationChecksum.toRadixString(16).toUpperCase()}'
              '\nCamera: (${controller.camX.toStringAsFixed(1)}, ${controller.camY.toStringAsFixed(1)})';
          return Row(
            children: [
              Tooltip(
                message: diagnostics,
                child: const Icon(Icons.info_outline, size: 15, color: StudioColors.teal),
              ),
              const SizedBox(width: 6),
              Expanded(
                child: Tooltip(
                  message: controller.lastAction,
                  child: Text(
                    controller.lastAction,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: const TextStyle(fontSize: 11, color: StudioColors.textPrimary),
                  ),
                ),
              ),
              if (bounds.maxWidth > 355) ...[
                const SizedBox(width: 10),
                Text(
                  'Selected: $selected',
                  style: const TextStyle(fontSize: 11, color: StudioColors.violetSoft),
                ),
                const SizedBox(width: 12),
                Text(
                  'Total: ${controller.units.length}',
                  style: const TextStyle(fontSize: 11, color: StudioColors.textMuted),
                ),
              ],
              if (bounds.maxWidth > 235) ...[
                const SizedBox(width: 12),
                Text(
                  'Gold: ${controller.playerGold}',
                  style: const TextStyle(fontSize: 11, color: StudioColors.amber),
                ),
                const SizedBox(width: 12),
                Text(
                  'Aether: ${controller.playerAether}',
                  style: const TextStyle(fontSize: 11, color: StudioColors.cyan),
                ),
              ],
            ],
          );
        },
      ),
    );
  }
}
