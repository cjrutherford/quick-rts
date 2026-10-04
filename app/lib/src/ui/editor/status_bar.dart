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
      child: SingleChildScrollView(
        scrollDirection: Axis.horizontal,
        child: Row(
          children: [
            const Icon(Icons.info, size: 12, color: StudioColors.teal),
            const SizedBox(width: 6),
            ConstrainedBox(
              constraints: const BoxConstraints(maxWidth: 280),
              child: Text(
                controller.lastAction,
                style: const TextStyle(
                  fontSize: 11,
                  overflow: TextOverflow.ellipsis,
                  color: StudioColors.textPrimary,
                ),
              ),
            ),
            const SizedBox(width: 16),
            Text(
              'Checksum: 0x${controller.simulationChecksum.toRadixString(16).toUpperCase()}',
              style: const TextStyle(
                fontSize: 10,
                fontFamily: 'monospace',
                color: StudioColors.teal,
                fontWeight: FontWeight.bold,
              ),
            ),
            const SizedBox(width: 16),
            Text(
              'Camera: (${controller.camX.toStringAsFixed(1)}, '
              '${controller.camY.toStringAsFixed(1)})',
              style: const TextStyle(
                fontSize: 10,
                fontFamily: 'monospace',
                color: StudioColors.textMuted,
              ),
            ),
            const SizedBox(width: 16),
            Text(
              'Gold: ${controller.playerGold}',
              style: const TextStyle(
                fontSize: 10,
                fontWeight: FontWeight.bold,
                color: StudioColors.amber,
              ),
            ),
            const SizedBox(width: 12),
            Text(
              'Aether: ${controller.playerAether}',
              style: const TextStyle(
                fontSize: 10,
                fontWeight: FontWeight.bold,
                color: StudioColors.cyan,
              ),
            ),
            const SizedBox(width: 16),
            Text(
              'Selected: $selected',
              style: const TextStyle(
                fontSize: 10,
                fontWeight: FontWeight.bold,
                color: StudioColors.violet,
              ),
            ),
            const SizedBox(width: 16),
            Text(
              'Total: ${controller.units.length}',
              style: const TextStyle(fontSize: 10, color: StudioColors.textMuted),
            ),
          ],
        ),
      ),
    );
  }
}
