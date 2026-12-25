import 'package:flutter/material.dart';

import '../../state/studio_controller.dart';
import '../insignia.dart';
import '../shared.dart';
import 'controls_reference.dart';
import 'livery_picker.dart';
import 'mission_overlay.dart';

/// Keep the command strip stable while radio calls and objective details change.
class GameHud extends StatelessWidget {
  const GameHud({required this.controller, super.key});
  final StudioController controller;

  @override
  Widget build(BuildContext context) {
    final c = controller;
    final title = c.missionTitle.isEmpty ? c.selectedScenario : c.missionTitle;
    final elapsed = c.missionElapsed.floor();
    final clock =
        '${(elapsed ~/ 60).toString().padLeft(2, '0')}:${(elapsed % 60).toString().padLeft(2, '0')}';
    final supply = c.supply;
    return Container(
      height: 52,
      padding: const EdgeInsets.symmetric(horizontal: 10),
      decoration: const BoxDecoration(
        gradient: LinearGradient(colors: [StudioColors.panelAlt, StudioColors.panel]),
        border: Border(bottom: BorderSide(color: StudioColors.borderStrong)),
      ),
      child: LayoutBuilder(
        builder: (context, bounds) {
          final wide = bounds.maxWidth >= 900;
          final compact = bounds.maxWidth < 810;
          final actions = [
            (
              c.missionVoice.enabled ? Icons.record_voice_over : Icons.voice_over_off,
              c.missionVoice.enabled
                  ? 'Mute radio and unit voices'
                  : 'Enable voice and repeat orders',
              c.toggleMissionVoice,
            ),
            (
              c.soundEnabled ? Icons.volume_up : Icons.volume_off,
              c.soundEnabled ? 'Mute SFX' : 'Unmute SFX',
              c.toggleSound,
            ),
            (Icons.forum_outlined, 'Radio log', () => showRadioLog(context, c)),
            (Icons.format_paint, 'Army skins', () => showLiveryPicker(context, c)),
            (
              Icons.help_outline,
              'Controls (F10)',
              () => showControlsReference(context, c),
            ),
            if (!c.isStandaloneGameBuild)
              (Icons.edit_outlined, 'Return to the Studio editor', c.exitGameMode),
          ];
          return Row(
            children: [
              if (!compact) ...[Insignia.citadel.image(28), const SizedBox(width: 10)],
              Expanded(
                child: Tooltip(
                  message: title,
                  child: Column(
                    mainAxisAlignment: MainAxisAlignment.center,
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(
                        title.replaceFirst(RegExp(r'^Mission \d+:\s*'), '').toUpperCase(),
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: const TextStyle(
                          fontFamily: 'PlexCondensed',
                          fontSize: 16,
                          letterSpacing: 0.8,
                          color: Colors.white,
                        ),
                      ),
                      Text(
                        '${c.gameStatus != 'PLAYING'
                            ? c.gameStatus
                            : c.isPlaying
                            ? "LIVE"
                            : "PAUSED"}   $clock',
                        maxLines: 1,
                        style: TextStyle(
                          fontSize: 10,
                          fontWeight: FontWeight.bold,
                          letterSpacing: 1,
                          color: c.isPlaying ? StudioColors.teal : StudioColors.amber,
                          fontFeatures: const [FontFeature.tabularFigures()],
                        ),
                      ),
                    ],
                  ),
                ),
              ),
              if (wide) ...[
                Tooltip(
                  message: 'Vanguard / hostiles',
                  child: Row(
                    children: [
                      const Icon(
                        Icons.shield_outlined,
                        size: 15,
                        color: StudioColors.teal,
                      ),
                      Text(
                        ' ${c.vanguardCount}   ',
                        style: const TextStyle(color: StudioColors.teal),
                      ),
                      const Icon(Icons.gps_fixed, size: 15, color: Color(0xffff8585)),
                      Text(
                        ' ${c.hostileCount}',
                        style: const TextStyle(color: Color(0xffff8585)),
                      ),
                    ],
                  ),
                ),
                const SizedBox(width: 14),
              ],
              if (bounds.maxWidth >= 475) ...[
                _ResourceChip(
                  icon: Insignia.gold,
                  label:
                      'Gold · Right-click a mine with Harvesters to deliver gold to a Refinery.',
                  iconColor: StudioColors.amber,
                  value: c.playerGold,
                  background: const Color(0xff271f14),
                  border: const Color(0xff54442c),
                ),
                const SizedBox(width: 6),
                InkWell(
                  onTap: c.locateAether,
                  child: _ResourceChip(
                    icon: Insignia.aether,
                    label: c.units.any((u) => u.alliance == 4 && u.resourceRemaining > 0)
                        ? 'Click to locate an Aether Rift. Build a Refinery on it for automatic extraction.'
                        : 'Aether · No supplied rifts remain on this map.',
                    iconColor: StudioColors.cyan,
                    value: c.playerAether,
                    background: const Color(0xff0c1c29),
                    border: const Color(0xff23506b),
                  ),
                ),
                const SizedBox(width: 8),
                Tooltip(
                  message: 'Supply used / capacity',
                  child: Row(
                    children: [
                      Icon(
                        Icons.groups_outlined,
                        size: 17,
                        color: supply.remaining <= 0
                            ? StudioColors.amber
                            : StudioColors.textMuted,
                      ),
                      Text(
                        ' ${supply.used}/${supply.cap}',
                        style: const TextStyle(
                          fontSize: 12,
                          color: StudioColors.textPrimary,
                        ),
                      ),
                    ],
                  ),
                ),
              ],
              const VerticalDivider(indent: 13, endIndent: 13, width: 22),
              if (compact)
                PopupMenuButton<int>(
                  tooltip: 'Audio, controls and Studio',
                  onSelected: (i) => actions[i].$3(),
                  itemBuilder: (_) => [
                    for (final (i, a) in actions.indexed)
                      PopupMenuItem(value: i, child: Text(a.$2)),
                  ],
                )
              else
                for (final a in actions)
                  IconButton(
                    tooltip: a.$2,
                    onPressed: a.$3,
                    icon: Icon(a.$1, size: 18, color: StudioColors.textPrimary),
                    visualDensity: VisualDensity.compact,
                  ),
              PopupMenuButton<double>(
                tooltip: 'Simulation speed',
                initialValue: c.gameSpeed,
                onSelected: (speed) {
                  c.gameSpeed = speed;
                  c.notifyStateChanged();
                },
                itemBuilder: (_) => const [
                  PopupMenuItem(value: .5, child: Text('0.5×   Slow')),
                  PopupMenuItem(value: .75, child: Text('0.75×   Standard')),
                  PopupMenuItem(value: 1.0, child: Text('1×   Fast')),
                ],
                child: Padding(
                  padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 10),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Text(
                        '${c.gameSpeed}×',
                        style: const TextStyle(color: StudioColors.teal, fontSize: 12),
                      ),
                      const Icon(
                        Icons.arrow_drop_down,
                        size: 16,
                        color: StudioColors.teal,
                      ),
                    ],
                  ),
                ),
              ),
              IconButton.filled(
                tooltip: c.isPlaying ? 'Pause simulation' : 'Resume simulation',
                onPressed: c.gameStatus == 'PLAYING' ? c.togglePlay : null,
                icon: Icon(c.isPlaying ? Icons.pause : Icons.play_arrow, size: 18),
                style: IconButton.styleFrom(
                  backgroundColor: c.isPlaying
                      ? StudioColors.surfaceAlt
                      : StudioColors.teal,
                  foregroundColor: c.isPlaying ? Colors.white : StudioColors.sunken,
                ),
              ),
              if (!c.isPlaytestingCustomMission && bounds.maxWidth >= 600)
                TextButton.icon(
                  onPressed: () => c.showBriefing(true),
                  icon: const Icon(Icons.menu_book, size: 16),
                  label: const Text(
                    'CAMPAIGNS',
                    style: TextStyle(fontSize: 11, fontWeight: FontWeight.bold),
                  ),
                )
              else if (!c.isPlaytestingCustomMission)
                IconButton(
                  tooltip: 'Open campaign briefing',
                  onPressed: () => c.showBriefing(true),
                  icon: const Icon(Icons.menu_book, size: 18),
                ),
            ],
          );
        },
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
            icon.image(19),
            if (icon == Insignia.aether)
              const Icon(Icons.my_location, size: 12, color: StudioColors.cyan),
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
