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
    final c = controller;
    final victory = c.gameStatus == 'VICTORY';
    if (c.missionComplete ||
        c.briefingVisible ||
        (!victory && c.gameStatus != 'DEFEAT')) {
      return const SizedBox.shrink();
    }
    final campaign = c.campaignMissions;
    final index = campaign.indexWhere((m) => m.id == c.missionId);
    final baseLost = !victory && c.objectives.any((o) => o.headquartersLost);
    final lost = c.objectives.where((o) => o.convoyLost).firstOrNull;
    final truck = lost?.detail.startsWith('Convoy destroyed') ?? false;
    final notes = c.isPlaytestingCustomMission
        ? c.missionDraft.world['recon'] as String? ?? ''
        : index >= 0
        ? campaign[index].recon
        : '';
    final accent = victory ? StudioColors.emerald : StudioColors.crimson;
    final title = victory
        ? 'Victory'
        : baseLost
        ? 'Headquarters destroyed'
        : lost != null
        ? 'Convoy lost'
        : 'Your forces fell';
    final advice = baseLost
        ? 'Keep a reserve at your base. Send a worker to repair the headquarters when it comes under fire.'
        : truck
        ? 'Move your squad ahead of the truck to intercept ambushes. Keep a gatherer nearby to repair it.'
        : lost != null
        ? 'Scout the route first. Keep escorts with the convoy while another squad clears the road.'
        : notes;

    return Positioned.fill(
      child: ColoredBox(
        color: Colors.black54,
        child: Center(
          child: SingleChildScrollView(
            padding: const EdgeInsets.all(12),
            child: Container(
              width: 470,
              padding: const EdgeInsets.all(20),
              decoration: BoxDecoration(
                color: StudioColors.panel,
                borderRadius: BorderRadius.circular(10),
                border: Border.all(color: StudioColors.borderStrong),
              ),
              child: Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    victory ? 'FIELD REPORT' : 'MISSION FAILED',
                    style: TextStyle(
                      color: accent,
                      fontWeight: FontWeight.bold,
                      letterSpacing: 1.6,
                      fontSize: 12,
                    ),
                  ),
                  const SizedBox(height: 6),
                  Text(
                    title,
                    style: const TextStyle(
                      color: Colors.white,
                      fontFamily: 'PlexCondensed',
                      fontWeight: FontWeight.bold,
                      fontSize: 27,
                    ),
                  ),
                  if ((!baseLost && lost != null) || c.missionTitle.isNotEmpty)
                    Text(
                      baseLost ? c.missionTitle : lost?.label ?? c.missionTitle,
                      style: const TextStyle(color: StudioColors.textMuted),
                    ),
                  if (!victory && advice.isNotEmpty) ...[
                    const SizedBox(height: 16),
                    Text(
                      advice,
                      style: const TextStyle(
                        color: StudioColors.textPrimary,
                        height: 1.45,
                      ),
                    ),
                  ],
                  const SizedBox(height: 18),
                  Wrap(
                    spacing: 8,
                    runSpacing: 8,
                    crossAxisAlignment: WrapCrossAlignment.center,
                    children: [
                      if (victory)
                        _ProgressionButton(
                          controller: c,
                          currentIndex: index,
                          lastMission: index >= 0 && index == campaign.length - 1,
                        ),
                      FilledButton.icon(
                        onPressed: c.retryCurrentMission,
                        icon: const Icon(Icons.refresh, size: 17),
                        label: Text(victory ? 'Replay mission' : 'Retry mission'),
                      ),
                      if (c.isPlaytestingCustomMission)
                        TextButton(
                          onPressed: c.exitGameMode,
                          child: const Text('Return to Studio'),
                        )
                      else if (!victory && index >= 0)
                        TextButton(
                          onPressed: c.dismissCompletion,
                          child: const Text('Campaign list'),
                        ),
                      ControlsButton(controller: c),
                    ],
                  ),
                ],
              ),
            ),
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
