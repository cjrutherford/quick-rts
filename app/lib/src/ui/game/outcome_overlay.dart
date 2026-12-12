import 'package:flutter/material.dart';

import '../../state/studio_controller.dart';
import '../shared.dart';
import 'controls_reference.dart';

/// Victory / defeat banner with campaign progression.
class OutcomeOverlay extends StatelessWidget {
  const OutcomeOverlay({required this.controller, super.key});

  final StudioController controller;

  @override
  Widget build(BuildContext context) {
    final status = controller.gameStatus;
    if (status != 'VICTORY' && status != 'DEFEAT') {
      return const SizedBox.shrink();
    }
    final victory = status == 'VICTORY';
    final campaign = controller.campaignMissions;
    final currentIndex = campaign.indexWhere((m) => m.id == controller.missionId);
    final lastMission = currentIndex >= 0 && currentIndex >= campaign.length - 1;

    return Positioned(
      top: 20,
      left: 40,
      right: 40,
      child: Center(
        child: Container(
          padding: const EdgeInsets.symmetric(horizontal: 24, vertical: 16),
          decoration: BoxDecoration(
            color: victory ? const Color(0xEE064E3B) : const Color(0xEE7F1D1D),
            borderRadius: BorderRadius.circular(12),
            border: Border.all(
              color: victory ? StudioColors.emerald : StudioColors.crimson,
              width: 2,
            ),
            boxShadow: const [
              BoxShadow(color: Colors.black87, blurRadius: 16, offset: Offset(0, 6)),
            ],
          ),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              Text(
                victory
                    ? (lastMission ? 'CAMPAIGN COMPLETE' : 'VICTORY - OBJECTIVES MET')
                    : controller.objectives.any((o) => o.detail == 'convoy lost')
                    ? 'DEFEAT - CONVOY LOST'
                    : 'DEFEAT - ALL VANGUARD FORCES LOST!',
                textAlign: TextAlign.center,
                style: const TextStyle(
                  fontSize: 18,
                  fontWeight: FontWeight.bold,
                  color: Colors.white,
                  letterSpacing: 1.2,
                ),
              ),
              const SizedBox(height: 12),
              Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  if (victory) ...[
                    _ProgressionButton(
                      controller: controller,
                      currentIndex: currentIndex,
                      lastMission: lastMission,
                    ),
                    const SizedBox(width: 10),
                  ],
                  ElevatedButton.icon(
                    onPressed: controller.retryCurrentMission,
                    icon: const Icon(Icons.refresh, size: 16, color: Colors.white),
                    label: Text(
                      victory ? 'REPLAY MISSION' : 'RETRY MISSION',
                      style: const TextStyle(
                        fontSize: 11,
                        fontWeight: FontWeight.bold,
                        color: Colors.white,
                      ),
                    ),
                    style: ElevatedButton.styleFrom(
                      backgroundColor: victory
                          ? StudioColors.borderStrong
                          : const Color(0xFFDC2626),
                      foregroundColor: Colors.white,
                      padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 8),
                    ),
                  ),
                  const SizedBox(width: 6),
                  ControlsButton(controller: controller),
                ],
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class _ProgressionButton extends StatelessWidget {
  const _ProgressionButton({
    required this.controller,
    required this.currentIndex,
    required this.lastMission,
  });

  final StudioController controller;
  final int currentIndex;
  final bool lastMission;

  @override
  Widget build(BuildContext context) {
    final campaign = controller.campaignMissions;
    // Outside the campaign (a free-play scenario), or on the last mission,
    // there is nothing to advance to, so offer a return to the campaign.
    if (currentIndex < 0 || lastMission || campaign.length < 2) {
      return ElevatedButton.icon(
        onPressed: () {
          controller.isPlaying = true;
          controller.loadScenario(StudioController.firstScenario);
        },
        icon: const Icon(Icons.replay, size: 16, color: Colors.white),
        label: const Text(
          'REPLAY FROM THE START',
          style: TextStyle(
            fontSize: 11,
            fontWeight: FontWeight.bold,
            color: Colors.white,
          ),
        ),
        style: ElevatedButton.styleFrom(
          backgroundColor: const Color(0xFF059669),
          foregroundColor: Colors.white,
          padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 8),
        ),
      );
    }

    // Named from the campaign documents rather than a hardcoded list, so the
    // button cannot offer a mission that does not exist or is still locked.
    final next = campaign[currentIndex + 1];
    final unlocked = controller.isUnlocked(next);
    final label = unlocked
        ? 'PROCEED TO ${next.name.split(':').last.toUpperCase()}'
        : 'NEXT MISSION LOCKED';
    return ElevatedButton.icon(
      onPressed: unlocked ? controller.advanceCampaign : null,
      icon: Icon(
        unlocked ? Icons.arrow_forward : Icons.lock_outline,
        size: 16,
        color: Colors.white,
      ),
      label: Text(
        label,
        style: const TextStyle(
          fontSize: 11,
          fontWeight: FontWeight.bold,
          color: Colors.white,
        ),
      ),
      style: ElevatedButton.styleFrom(
        backgroundColor: const Color(0xFF059669),
        foregroundColor: Colors.white,
        disabledBackgroundColor: const Color(0xFF374151),
        padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 8),
      ),
    );
  }
}
