import 'package:flutter/material.dart';

import '../../state/studio_controller.dart';
import '../insignia.dart';
import '../shared.dart';
import 'controls_reference.dart';

/// Standalone player HUD.
///
/// This is the whole game-mode interface: mission name, objective, two resource
/// counters, headcounts, pause and a way back to the editor. There is no build
/// control, no minimap and no unit panel, because the simulation has nothing to
/// offer there yet — see production plan Slice 4 (economy) and Slice 5
/// (camera/orders/minimap).
class GameHud extends StatelessWidget {
  const GameHud({required this.controller, super.key});

  final StudioController controller;

  /// The objective, read from the loaded mission.
  ///
  /// This used to be a hardcoded map keyed by mission name. Two of its three
  /// entries named missions that do not exist, which is precisely the
  /// fabricated content the readiness plan called out -- the HUD was promising
  /// the player objectives that were never checked.
  String get _objectiveText {
    final objectives = controller.objectives;
    if (objectives.isEmpty) return 'No objective';
    return objectives.map((o) => o.complete ? '${o.label} (done)' : o.label).join(' · ');
  }

  @override
  Widget build(BuildContext context) {
    // The loaded mission, not the editor's scenario dropdown: those can differ,
    // and a HUD titled with the wrong mission is a lie in the one place the
    // player looks during a fight.
    final title = controller.missionTitle.isEmpty
        ? controller.selectedScenario
        : controller.missionTitle;
    return Container(
      height: 48,
      padding: const EdgeInsets.symmetric(horizontal: 16),
      decoration: const BoxDecoration(
        color: StudioColors.panel,
        border: Border(bottom: BorderSide(color: StudioColors.border)),
      ),
      child: Row(
        children: [
          Insignia.citadel.image(24),
          const SizedBox(width: 8),
          Text(
            title.toUpperCase(),
            style: const TextStyle(
              fontWeight: FontWeight.bold,
              fontSize: 15,
              fontFamily: 'PlexCondensed',
              color: Colors.white,
              letterSpacing: 0.8,
            ),
          ),
          const SizedBox(width: 16),
          Expanded(
            child: Container(
              padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
              decoration: BoxDecoration(
                color: StudioColors.surfaceAlt,
                borderRadius: BorderRadius.circular(6),
                border: Border.all(color: StudioColors.borderStrong),
              ),
              child: Text(
                'OBJECTIVE: $_objectiveText',
                style: const TextStyle(
                  fontSize: 11,
                  fontWeight: FontWeight.w600,
                  color: Color(0xFFD1D5DB),
                ),
                overflow: TextOverflow.ellipsis,
              ),
            ),
          ),
          const SizedBox(width: 16),
          _ResourceChip(
            icon: Insignia.gold,
            label: 'Gold',
            iconColor: StudioColors.amber,
            value: controller.playerGold,
            background: const Color(0xFF1C1917),
            border: const Color(0xFF78350F),
          ),
          const SizedBox(width: 8),
          _ResourceChip(
            icon: Insignia.aether,
            label: 'Aether',
            iconColor: StudioColors.cyan,
            value: controller.playerAether,
            background: const Color(0xFF0C1929),
            border: const Color(0xFF0284C7),
          ),
          const SizedBox(width: 8),
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
            decoration: BoxDecoration(
              color: StudioColors.surface,
              borderRadius: BorderRadius.circular(4),
              border: Border.all(
                color: controller.supply.remaining <= 0
                    ? StudioColors.amber
                    : StudioColors.border,
              ),
            ),
            child: Text(
              'SUP ${controller.supply.used}/${controller.supply.cap}',
              style: TextStyle(
                color: controller.supply.remaining <= 0
                    ? StudioColors.amber
                    : StudioColors.textPrimary,
                fontWeight: FontWeight.bold,
                fontSize: 10.5,
              ),
            ),
          ),
          const SizedBox(width: 10),
          Text(
            'Vanguard: ${controller.vanguardCount}',
            style: const TextStyle(
              color: StudioColors.emerald,
              fontWeight: FontWeight.bold,
              fontSize: 11,
            ),
          ),
          const SizedBox(width: 8),
          Text(
            'Hostiles: ${controller.hostileCount}',
            style: const TextStyle(
              color: StudioColors.crimson,
              fontWeight: FontWeight.bold,
              fontSize: 11,
            ),
          ),
          const SizedBox(width: 8),
          IconButton(
            tooltip: controller.missionVoice.enabled
                ? 'Mute radio and unit voices'
                : 'Enable voice and repeat orders',
            onPressed: controller.toggleMissionVoice,
            constraints: const BoxConstraints.tightFor(width: 32, height: 32),
            padding: EdgeInsets.zero,
            iconSize: 17,
            color: controller.missionVoice.enabled
                ? StudioColors.emerald
                : StudioColors.textMuted,
            icon: Icon(
              controller.missionVoice.enabled
                  ? Icons.record_voice_over
                  : Icons.voice_over_off,
            ),
          ),
          Tooltip(
            message: controller.soundEnabled ? 'Mute SFX' : 'Unmute SFX',
            child: InkWell(
              onTap: controller.toggleSound,
              borderRadius: BorderRadius.circular(4),
              child: Container(
                width: 28,
                height: 28,
                decoration: BoxDecoration(
                  color: StudioColors.surfaceAlt,
                  borderRadius: BorderRadius.circular(4),
                  border: Border.all(color: StudioColors.border),
                ),
                child: Icon(
                  controller.soundEnabled ? Icons.volume_up : Icons.volume_off,
                  size: 14,
                  color: controller.soundEnabled
                      ? StudioColors.textPrimary
                      : StudioColors.textMuted,
                ),
              ),
            ),
          ),
          const SizedBox(width: 10),
          Semantics(
            button: true,
            label: controller.isPlaying ? 'Pause simulation' : 'Resume simulation',
            child: ElevatedButton.icon(
              onPressed: () => controller.isPlaying
                  ? controller.togglePlay()
                  : controller.togglePlay(),
              icon: Icon(
                controller.isPlaying ? Icons.pause : Icons.play_arrow,
                size: 14,
                color: Colors.white,
              ),
              label: Text(
                controller.isPlaying ? 'PAUSE' : 'PLAY',
                style: const TextStyle(
                  fontSize: 10,
                  fontWeight: FontWeight.bold,
                  color: Colors.white,
                ),
              ),
              style: ElevatedButton.styleFrom(
                backgroundColor: controller.isPlaying
                    ? Colors.red.shade700
                    : const Color(0xFF047857),
                foregroundColor: Colors.white,
                padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
              ),
            ),
          ),
          const SizedBox(width: 8),
          Semantics(
            button: true,
            label: 'Open campaign briefing',
            child: OutlinedButton.icon(
              onPressed: () => controller.showBriefing(true),
              icon: const Icon(
                Icons.menu_book,
                size: 13,
                color: StudioColors.textPrimary,
              ),
              label: const Text(
                'CAMPAIGNS',
                style: TextStyle(
                  fontSize: 10,
                  fontWeight: FontWeight.bold,
                  color: StudioColors.textPrimary,
                ),
              ),
              style: OutlinedButton.styleFrom(
                side: const BorderSide(color: StudioColors.borderStrong),
                padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 6),
              ),
            ),
          ),
          const SizedBox(width: 8),
          IconButton(
            tooltip: 'Controls (F10)',
            onPressed: () => showControlsReference(context, controller),
            icon: const Icon(
              Icons.help_outline,
              size: 18,
              color: StudioColors.textPrimary,
            ),
            visualDensity: VisualDensity.compact,
          ),
          if (!controller.isStandaloneGameBuild) ...[
            const SizedBox(width: 8),
            Semantics(
              button: true,
              label: 'Return to the Studio editor',
              child: ElevatedButton.icon(
                onPressed: controller.exitGameMode,
                icon: const Icon(Icons.edit, size: 14, color: Colors.white),
                label: const Text(
                  'EDITOR',
                  style: TextStyle(
                    fontSize: 10,
                    fontWeight: FontWeight.bold,
                    color: Colors.white,
                  ),
                ),
                style: ElevatedButton.styleFrom(
                  backgroundColor: StudioColors.violet,
                  foregroundColor: Colors.white,
                  padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
                  shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(4)),
                ),
              ),
            ),
          ],
        ],
      ),
    );
  }
}

class _ResourceChip extends StatelessWidget {
  const _ResourceChip({
    required this.icon,
    required this.label,
    required this.iconColor,
    required this.value,
    required this.background,
    required this.border,
  });

  final Insignia icon;
  final String label;
  final Color iconColor;
  final int value;
  final Color background;
  final Color border;

  @override
  Widget build(BuildContext context) {
    return Tooltip(
      message: label,
      child: Container(
        padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
        decoration: BoxDecoration(
          color: background,
          borderRadius: BorderRadius.circular(4),
          border: Border.all(color: border),
        ),
        child: Row(
          children: [
            icon.image(17),
            const SizedBox(width: 4),
            Text(
              '$value',
              style: TextStyle(
                color: iconColor,
                fontWeight: FontWeight.bold,
                fontSize: 11,
              ),
            ),
          ],
        ),
      ),
    );
  }
}
