import 'package:flutter/material.dart';

import '../../state/studio_controller.dart';
import '../insignia.dart';
import '../shared.dart';
import 'controls_reference.dart';
import 'landscape.dart';
import 'save_dialog.dart';

/// The standalone game's landing screen. Progress is managed by ProjectStore.
class CampaignTitle extends StatelessWidget {
  const CampaignTitle({
    required this.controller,
    required this.onContinue,
    super.key,
  });

  final StudioController controller;
  final VoidCallback onContinue;

  @override
  Widget build(BuildContext context) {
    final ready = controller.initialized;
    final completed = controller.project.campaignCompleted.length;
    return Scaffold(
      backgroundColor: StudioColors.background,
      body: Stack(
        fit: StackFit.expand,
        children: [
          CustomPaint(painter: const MissionLandscape('alpine', 0)),
          const DecoratedBox(
            decoration: BoxDecoration(
              gradient: LinearGradient(
                begin: Alignment.centerLeft,
                end: Alignment.centerRight,
                colors: [
                  Color(0xf8091721),
                  Color(0xd30a1923),
                  Color(0x89091822),
                ],
              ),
            ),
          ),
          SafeArea(
            child: Center(
              child: ConstrainedBox(
                constraints: const BoxConstraints(maxWidth: 1120),
                child: SingleChildScrollView(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 32,
                    vertical: 32,
                  ),
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Row(
                        children: [
                          Insignia.citadel.image(42),
                          const SizedBox(width: 12),
                          const Expanded(
                            child: Text(
                              'QUICK-RTS  /  CAMPAIGN',
                              style: TextStyle(
                                color: StudioColors.teal,
                                fontWeight: FontWeight.bold,
                                letterSpacing: 2,
                                fontSize: 12,
                              ),
                            ),
                          ),
                        ],
                      ),
                      const SizedBox(height: 48),
                      const Text(
                        'VANGUARD\nCHRONICLES',
                        style: TextStyle(
                          color: Colors.white,
                          fontFamily: 'PlexCondensed',
                          fontWeight: FontWeight.w900,
                          fontSize: 54,
                          height: .95,
                          letterSpacing: 1.2,
                        ),
                      ),
                      const SizedBox(height: 14),
                      const Text(
                        'SIX NOTES',
                        style: TextStyle(
                          color: StudioColors.teal,
                          letterSpacing: 4,
                          fontWeight: FontWeight.w700,
                          fontSize: 13,
                        ),
                      ),
                      const SizedBox(height: 20),
                      ConstrainedBox(
                        constraints: const BoxConstraints(maxWidth: 440),
                        child: const Text(
                          'Lead the Vanguard through a fractured frontier. Gather your forces, hold the line, and carry your crews into the next battle.',
                          style: TextStyle(
                            color: Color(0xffd1dce1),
                            fontSize: 15,
                            height: 1.55,
                          ),
                        ),
                      ),
                      const SizedBox(height: 30),
                      if (!ready)
                        const CircularProgressIndicator()
                      else ...[
                        Text(
                          '${controller.activeCampaignMeta.title.toUpperCase()} · $completed MISSIONS COMPLETED',
                          style: const TextStyle(
                            color: StudioColors.textMuted,
                            fontSize: 11,
                            letterSpacing: 1.2,
                            fontWeight: FontWeight.bold,
                          ),
                        ),
                        const SizedBox(height: 12),
                        Wrap(
                          spacing: 10,
                          runSpacing: 10,
                          children: [
                            FilledButton.icon(
                              onPressed: onContinue,
                              icon: const Icon(Icons.play_arrow),
                              label: Text(
                                completed == 0
                                    ? 'Choose mission'
                                    : 'Continue campaign',
                              ),
                            ),
                            OutlinedButton.icon(
                              onPressed: () =>
                                  showSaveDialog(context, controller),
                              icon: const Icon(Icons.save_outlined),
                              label: const Text('Manage saves'),
                            ),
                            OutlinedButton.icon(
                              onPressed: () =>
                                  showControlsReference(context, controller),
                              icon: const Icon(Icons.keyboard_outlined),
                              label: const Text('Controls'),
                            ),
                          ],
                        ),
                        const SizedBox(height: 12),
                        const Text(
                          'Progress is saved between missions.',
                          style: TextStyle(
                            color: StudioColors.textMuted,
                            fontSize: 12,
                          ),
                        ),
                      ],
                    ],
                  ),
                ),
              ),
            ),
          ),
        ],
      ),
    );
  }
}
