import 'package:flutter/material.dart';

import '../../state/radio.dart';
import '../../state/studio_controller.dart';
import '../shared.dart';
import 'portraits.dart';

const ironPassArt = 'assets/campaign/iron_pass.webp';

/// The dispatcher's gate board is independent of the radio queue. Even with
/// speech muted or a briefing skipped it tells the player what to protect.
class GateBoard extends StatelessWidget {
  const GateBoard(this.controller, {super.key, this.compact = false});
  final StudioController controller;
  final bool compact;

  @override
  Widget build(BuildContext context) {
    final c = controller;
    // Same stable objective order as the built-in mission. Display text can change.
    final [outpost, pass, patrol, cover] = c.objectives;
    final truck = pass.complete && !cover.complete;
    final target = truck
        ? cover
        : !outpost.complete
        ? outpost
        : pass;
    final marker = c.missionMarkers.where((m) => m.label == target.label).firstOrNull;
    final flare = c.missionMarkers.where((m) => m.label == patrol.label).firstOrNull;
    final diverted = c.radio.log.any((call) => call.speaker == 'Archon Kael');
    final urgent =
        truck && (cover.detail.contains('Ambushed') || cover.detail.contains('gatherer'));
    final color = urgent
        ? const Color(0xffff9170)
        : cover.complete
        ? StudioColors.teal
        : StudioColors.amber;
    final order = switch (cover.detail) {
      _ when cover.complete && !outpost.complete => 'Six is safe. Send 3 to the outpost.',
      _ when cover.complete => 'All six trucks home',
      _ when truck && cover.detail.contains('Ambushed') =>
        'Ambush! Clear the road around Six.',
      _ when urgent => 'Send a Harvester to repair Six.',
      _ when truck && cover.detail.contains('Needs cover') =>
        'Select 3 and right-click Six',
      _ when truck => 'Escort Six to HQ · ${(cover.fraction * 100).floor()}%',
      _ when !outpost.complete =>
        '3 to the outpost · ${(15 * (1 - outpost.fraction)).ceil()}s left',
      _ => 'Keep 3 in the pass · ${(150 * (1 - pass.fraction)).ceil()}s left',
    };
    return Material(
      color: const Color(0xf2081621),
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(7),
        side: BorderSide(color: color.withValues(alpha: .65)),
      ),
      child: InkWell(
        canRequestFocus: false,
        onTap: marker == null ? null : () => c.locateObjective(marker),
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 7),
          child: Row(
            children: [
              if (!compact) ...[
                Portrait(
                  speaker:
                      patrol.complete &&
                          c.radio.current?.text == RadioCall(patrol.reaction).text
                      ? 'Lieutenant Goose'
                      : diverted && !pass.complete
                      ? 'Archon Kael'
                      : 'Convoy Lead',
                  uniform: StudioColors.cyan,
                  illustrated: true,
                  size: 54,
                ),
                const SizedBox(width: 10),
              ],
              Expanded(
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Row(
                      children: [
                        Expanded(
                          child: Text(
                            cover.complete ? '6/6  •  HOME' : '5/6 HOME',
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: TextStyle(
                              color: color,
                              fontSize: 11,
                              fontWeight: FontWeight.w800,
                              letterSpacing: 1,
                            ),
                          ),
                        ),
                        for (var i = 0; i < 6; i++)
                          Container(
                            width: 7,
                            height: 10,
                            margin: const EdgeInsets.only(left: 3),
                            decoration: BoxDecoration(
                              color: i < 5 || cover.complete ? StudioColors.teal : color,
                              borderRadius: BorderRadius.circular(2),
                            ),
                          ),
                      ],
                    ),
                    const SizedBox(height: 3),
                    if (diverted && !pass.complete)
                      const Text(
                        'Kael diverted the Swarm here.',
                        style: TextStyle(color: Color(0xffe0caff), fontSize: 12),
                      ),
                    if (!diverted && !pass.complete)
                      const Text(
                        'Save Six’s hospital truck.',
                        style: TextStyle(color: StudioColors.textMuted, fontSize: 12),
                      ),
                    if (truck)
                      Text(
                        cover.detail
                            .split(' · ')
                            .where((s) => s.contains('HP') || s.endsWith('escorts'))
                            .join(' · '),
                        style: TextStyle(color: color, fontSize: 12),
                      ),
                    Text(
                      order,
                      style: const TextStyle(
                        fontSize: 13,
                        fontWeight: FontWeight.w600,
                        color: Colors.white,
                      ),
                    ),
                    if (outpost.complete &&
                        !pass.complete &&
                        !patrol.complete &&
                        flare != null)
                      InkWell(
                        onTap: () => c.locateObjective(flare),
                        child: const Padding(
                          padding: EdgeInsets.symmetric(vertical: 5),
                          child: Text(
                            '↖  Send 2 west to guard Six',
                            style: TextStyle(
                              color: StudioColors.teal,
                              fontWeight: FontWeight.bold,
                              fontSize: 12,
                            ),
                          ),
                        ),
                      ),
                    if (!cover.complete &&
                        (truck || (outpost.complete && patrol.complete)))
                      Text(
                        truck && cover.fraction < .5
                            ? 'Watch the east road'
                            : patrol.complete
                            ? 'Pine Patrol guards the west'
                            : 'Watch the west road',
                        style: const TextStyle(color: StudioColors.teal, fontSize: 12),
                      ),
                  ],
                ),
              ),
              if (marker != null) ...[
                const SizedBox(width: 8),
                Icon(Icons.my_location, size: 17, color: color),
              ],
            ],
          ),
        ),
      ),
    );
  }
}

/// The six bays are a visual echo of the incomplete gate board during play.
class ConvoyArrival extends StatelessWidget {
  const ConvoyArrival({super.key, this.finale = false});
  final bool finale;
  @override
  Widget build(BuildContext context) => Column(
    children: [
      ClipRRect(
        borderRadius: BorderRadius.circular(6),
        child: Image.asset(
          'assets/campaign/homecoming.webp',
          fit: BoxFit.cover,
          semanticLabel: 'Lyric and the child watch Six drive through the gate at dawn.',
        ),
      ),
      const SizedBox(height: 12),
      Text(
        finale ? 'IRON PASS   /   7 OF 7 HOME' : 'IRON PASS   /   6 OF 6 HOME',
        style: TextStyle(
          color: StudioColors.teal,
          fontWeight: FontWeight.bold,
          letterSpacing: 1.8,
          fontSize: 12,
        ),
      ),
      const SizedBox(height: 8),
      Row(
        mainAxisAlignment: MainAxisAlignment.center,
        children: [
          for (var i = 1; i <= (finale ? 7 : 6); i++)
            Flexible(
              child: Container(
                constraints: const BoxConstraints(maxWidth: 52),
                margin: const EdgeInsets.symmetric(horizontal: 3),
                padding: const EdgeInsets.symmetric(vertical: 6),
                decoration: BoxDecoration(
                  borderRadius: BorderRadius.circular(4),
                  color: const Color(0xff142d36),
                  border: Border.all(
                    color: i == 6 ? StudioColors.amber : StudioColors.teal,
                  ),
                ),
                child: Icon(
                  i == 6 ? Icons.local_hospital : Icons.local_shipping,
                  size: 20,
                  color: i == 6 ? StudioColors.amber : StudioColors.teal,
                ),
              ),
            ),
        ],
      ),
      const SizedBox(height: 14),
    ],
  );
}
