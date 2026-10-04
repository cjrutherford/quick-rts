import 'package:flutter/material.dart';

import '../../engine/game_engine.dart';
import '../../state/studio_controller.dart';
import '../shared.dart';

/// Mission briefing, shown before a mission starts.
///
/// The briefing is not decoration. It is where the player learns the objective,
/// which is the difference between "kill everything" and "hold this for two
/// minutes" -- the whole reason the objective system exists.
class BriefingScreen extends StatefulWidget {
  const BriefingScreen({required this.controller, super.key});

  final StudioController controller;

  @override
  State<BriefingScreen> createState() => _BriefingScreenState();
}

class _BriefingScreenState extends State<BriefingScreen> {
  List<MissionBrief> _missions = const [];
  int _selected = 0;
  bool _loading = true;
  String? _error;

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    try {
      await widget.controller.refreshCampaign();
      final missions = widget.controller.campaignMissions;
      if (!mounted) return;
      setState(() {
        _missions = missions;
        // Land on the first mission that is actually playable rather than
        // whichever happens to be first.
        final firstOpen = missions.indexWhere(widget.controller.isUnlocked);
        _selected = firstOpen < 0 ? 0 : firstOpen;
        _loading = false;
      });
    } catch (e) {
      if (!mounted) return;
      setState(() {
        _error = '$e';
        _loading = false;
      });
    }
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      backgroundColor: StudioColors.background,
      body: Center(
        child: Container(
          width: 860,
          constraints: const BoxConstraints(maxHeight: 720),
          margin: const EdgeInsets.all(20),
          padding: const EdgeInsets.all(22),
          decoration: BoxDecoration(
            color: StudioColors.panel,
            borderRadius: BorderRadius.circular(8),
            border: Border.all(color: StudioColors.border),
          ),
          child: _body(),
        ),
      ),
    );
  }

  Widget _body() {
    if (_loading) {
      return const Center(child: CircularProgressIndicator());
    }
    if (_error != null) {
      return Column(
        mainAxisAlignment: MainAxisAlignment.center,
        children: [
          const Text(
            'The campaign could not be read.',
            style: TextStyle(color: StudioColors.crimson, fontSize: 15),
          ),
          const SizedBox(height: 8),
          Text(
            _error!,
            textAlign: TextAlign.center,
            style: const TextStyle(color: StudioColors.textMuted, fontSize: 12),
          ),
        ],
      );
    }
    if (_missions.isEmpty) {
      return const Center(
        child: Text(
          'No missions are installed.',
          style: TextStyle(color: StudioColors.textMuted),
        ),
      );
    }

    final mission = _missions[_selected.clamp(0, _missions.length - 1)];

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Row(
          children: [
            const Text(
              'MISSION BRIEFING',
              style: TextStyle(
                fontSize: 12,
                fontWeight: FontWeight.bold,
                letterSpacing: 1.1,
                color: StudioColors.teal,
              ),
            ),
            const Spacer(),
            Text(
              '${_selected + 1} of ${_missions.length}',
              style: const TextStyle(fontSize: 11, color: StudioColors.textMuted),
            ),
          ],
        ),
        const SizedBox(height: 14),
        SizedBox(
          height: 34,
          child: ListView.separated(
            scrollDirection: Axis.horizontal,
            itemCount: _missions.length,
            separatorBuilder: (_, _) => const SizedBox(width: 6),
            itemBuilder: (context, i) {
              final m = _missions[i];
              final active = i == _selected;
              // A locked mission is shown rather than hidden: the player can
              // see what is coming and what it requires. It just cannot be
              // started.
              final unlocked = widget.controller.isUnlocked(m);
              return Semantics(
                button: true,
                selected: active,
                enabled: unlocked,
                label: unlocked
                    ? m.name
                    : '${m.name}, locked until ${m.requires.join(', ')}',
                child: InkWell(
                  onTap: unlocked ? () => setState(() => _selected = i) : null,
                  borderRadius: BorderRadius.circular(4),
                  child: Container(
                    padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 7),
                    decoration: BoxDecoration(
                      color: active ? StudioColors.violetWash : StudioColors.surface,
                      borderRadius: BorderRadius.circular(4),
                      border: Border.all(
                        color: active ? StudioColors.violet : StudioColors.border,
                      ),
                    ),
                    child: Row(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        if (!unlocked) ...[
                          const Icon(
                            Icons.lock_outline,
                            size: 11,
                            color: StudioColors.textMuted,
                          ),
                          const SizedBox(width: 4),
                        ],
                        Text(
                          'Mission ${i + 1}',
                          style: TextStyle(
                            fontSize: 11,
                            fontWeight: FontWeight.bold,
                            color: !unlocked
                                ? StudioColors.textMuted
                                : active
                                ? StudioColors.textPrimary
                                : StudioColors.textMuted,
                          ),
                        ),
                      ],
                    ),
                  ),
                ),
              );
            },
          ),
        ),
        const SizedBox(height: 16),
        Text(
          mission.name,
          style: const TextStyle(fontSize: 21, fontWeight: FontWeight.bold),
        ),
        if (mission.summary.isNotEmpty) ...[
          const SizedBox(height: 3),
          Text(
            mission.summary,
            style: const TextStyle(fontSize: 13, color: StudioColors.teal),
          ),
        ],
        const SizedBox(height: 14),
        Row(
          children: [
            const Text(
              'OBJECTIVES',
              style: TextStyle(
                fontSize: 10,
                fontWeight: FontWeight.bold,
                letterSpacing: 0.9,
                color: StudioColors.teal,
              ),
            ),
            const SizedBox(width: 10),
            for (final o in mission.objectives)
              Padding(
                padding: const EdgeInsets.only(right: 6),
                child: Container(
                  padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
                  decoration: BoxDecoration(
                    color: StudioColors.surface,
                    borderRadius: BorderRadius.circular(3),
                    border: Border.all(color: StudioColors.border),
                  ),
                  child: Text(
                    o,
                    style: const TextStyle(fontSize: 11, color: StudioColors.textPrimary),
                  ),
                ),
              ),
            if (mission.seconds > 0)
              Text(
                '· about ${mission.seconds.round()}s',
                style: const TextStyle(fontSize: 11, color: StudioColors.textMuted),
              ),
          ],
        ),
        const SizedBox(height: 12),
        Expanded(
          child: Container(
            width: double.infinity,
            padding: const EdgeInsets.all(14),
            decoration: BoxDecoration(
              color: StudioColors.sunken,
              borderRadius: BorderRadius.circular(5),
              border: Border.all(color: StudioColors.border),
            ),
            child: SingleChildScrollView(
              child: Text(
                mission.briefing,
                style: const TextStyle(
                  fontSize: 13.5,
                  height: 1.65,
                  color: StudioColors.textPrimary,
                ),
              ),
            ),
          ),
        ),
        const SizedBox(height: 16),
        Row(
          children: [
            TextButton(
              onPressed: () => widget.controller.showBriefing(false),
              child: const Text('Back to editor'),
            ),
            const Spacer(),
            FilledButton.icon(
              onPressed: widget.controller.isUnlocked(mission)
                  ? () => widget.controller.startMission(mission.index)
                  : null,
              icon: Icon(
                widget.controller.isUnlocked(mission)
                    ? Icons.play_arrow
                    : Icons.lock_outline,
                size: 18,
              ),
              label: Text(
                widget.controller.isUnlocked(mission) ? 'Start mission' : 'Locked',
              ),
              style: FilledButton.styleFrom(
                backgroundColor: StudioColors.violet,
                disabledBackgroundColor: StudioColors.surface,
                padding: const EdgeInsets.symmetric(horizontal: 20, vertical: 12),
              ),
            ),
          ],
        ),
      ],
    );
  }
}

/// Live objective list and wave announcements, drawn over the HUD.
class ObjectivePanel extends StatelessWidget {
  const ObjectivePanel({required this.controller, super.key});

  final StudioController controller;

  @override
  Widget build(BuildContext context) {
    final objectives = controller.objectives;
    final message = controller.missionMessage;
    if (objectives.isEmpty && message == null) return const SizedBox.shrink();

    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      mainAxisSize: MainAxisSize.min,
      children: [
        if (message != null)
          Container(
            margin: const EdgeInsets.only(bottom: 6),
            padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
            decoration: BoxDecoration(
              color: StudioColors.amber.withValues(alpha: 0.16),
              borderRadius: BorderRadius.circular(4),
              border: Border.all(color: StudioColors.amber),
            ),
            child: Text(
              message,
              style: const TextStyle(
                fontSize: 12,
                fontWeight: FontWeight.bold,
                color: StudioColors.amber,
              ),
            ),
          ),
        for (final o in objectives)
          Container(
            margin: const EdgeInsets.only(bottom: 5),
            width: 260,
            padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
            decoration: BoxDecoration(
              color: StudioColors.panel.withValues(alpha: 0.88),
              borderRadius: BorderRadius.circular(4),
              border: Border.all(
                color: o.complete ? StudioColors.emerald : StudioColors.border,
              ),
            ),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Row(
                  children: [
                    Icon(
                      o.complete ? Icons.check_circle : Icons.radio_button_unchecked,
                      size: 13,
                      color: o.complete ? StudioColors.emerald : StudioColors.textMuted,
                    ),
                    const SizedBox(width: 6),
                    Expanded(
                      child: Text(
                        o.label,
                        style: TextStyle(
                          fontSize: 12,
                          fontWeight: FontWeight.w600,
                          color: o.complete
                              ? StudioColors.emerald
                              : StudioColors.textPrimary,
                        ),
                        overflow: TextOverflow.ellipsis,
                      ),
                    ),
                    if (o.detail.isNotEmpty)
                      Text(
                        o.detail,
                        style: const TextStyle(
                          fontSize: 10,
                          color: StudioColors.textMuted,
                        ),
                      ),
                  ],
                ),
                if (o.fraction > 0 && !o.complete) ...[
                  const SizedBox(height: 4),
                  ClipRRect(
                    borderRadius: BorderRadius.circular(2),
                    child: LinearProgressIndicator(
                      value: o.fraction.clamp(0.0, 1.0),
                      minHeight: 3,
                      backgroundColor: StudioColors.border,
                      valueColor: const AlwaysStoppedAnimation(StudioColors.violetSoft),
                    ),
                  ),
                ],
              ],
            ),
          ),
      ],
    );
  }
}

/// Between-mission summary.
///
/// Victory used to be a banner with a button. This is the thing that tells the
/// player what just happened and what it cost -- the numbers only exist because
/// a mission records them, and a summary that cannot say "you spent 1,500 gold"
/// teaches nothing.
class MissionCompleteScreen extends StatelessWidget {
  const MissionCompleteScreen({required this.controller, super.key});

  final StudioController controller;

  @override
  Widget build(BuildContext context) {
    final campaign = controller.campaignMissions;
    final index = campaign.indexWhere((m) => m.id == controller.missionId);
    final next = index >= 0 && index + 1 < campaign.length ? campaign[index + 1] : null;
    final unlocked = next != null && controller.isUnlocked(next);

    return Positioned.fill(
      child: ColoredBox(
        color: Colors.black.withValues(alpha: 0.82),
        child: Center(
          child: Container(
            width: 560,
            padding: const EdgeInsets.all(24),
            decoration: BoxDecoration(
              color: StudioColors.panel,
              borderRadius: BorderRadius.circular(8),
              border: Border.all(color: StudioColors.emerald),
            ),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                const Text(
                  'MISSION COMPLETE',
                  textAlign: TextAlign.center,
                  style: TextStyle(
                    fontSize: 20,
                    fontWeight: FontWeight.bold,
                    letterSpacing: 1.4,
                    color: StudioColors.emerald,
                  ),
                ),
                const SizedBox(height: 4),
                Text(
                  controller.missionTitle,
                  textAlign: TextAlign.center,
                  style: const TextStyle(fontSize: 13, color: StudioColors.textMuted),
                ),
                const SizedBox(height: 18),
                _Stats(controller: controller),
                const SizedBox(height: 20),
                Row(
                  children: [
                    TextButton(
                      onPressed: controller.dismissCompletion,
                      child: const Text('Campaign list'),
                    ),
                    const Spacer(),
                    if (next != null && unlocked)
                      FilledButton.icon(
                        onPressed: controller.advanceCampaign,
                        icon: const Icon(Icons.arrow_forward, size: 18),
                        label: Text('Next: ${next.name.split(':').last}'),
                        style: FilledButton.styleFrom(
                          backgroundColor: StudioColors.violet,
                          padding: const EdgeInsets.symmetric(
                            horizontal: 18,
                            vertical: 12,
                          ),
                        ),
                      )
                    else
                      FilledButton.icon(
                        onPressed: controller.dismissCompletion,
                        icon: const Icon(Icons.list, size: 18),
                        label: const Text('Back to campaign'),
                        style: FilledButton.styleFrom(
                          backgroundColor: StudioColors.violet,
                        ),
                      ),
                  ],
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

class _Stats extends StatelessWidget {
  const _Stats({required this.controller});

  final StudioController controller;

  @override
  Widget build(BuildContext context) {
    final objectives = controller.objectives;
    final entries = <(String, String)>[
      (
        'Objectives',
        '${objectives.where((o) => o.complete).length} of ${objectives.length}',
      ),
      ('Gold committed', '${controller.playerGold} g remaining'),
      (
        'Workers alive',
        '${controller.units.where((u) => u.speed > 0 && u.colorG > u.colorR).length}',
      ),
      (
        'Hostiles left',
        '${controller.units.where((u) => u.alliance != 0 && u.alliance != 3).length}',
      ),
    ];

    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        for (final (label, value) in entries)
          Padding(
            padding: const EdgeInsets.symmetric(vertical: 3),
            child: Row(
              children: [
                SizedBox(
                  width: 150,
                  child: Text(
                    label,
                    style: const TextStyle(fontSize: 12, color: StudioColors.textMuted),
                  ),
                ),
                Text(
                  value,
                  style: const TextStyle(
                    fontSize: 13,
                    fontWeight: FontWeight.w600,
                    color: StudioColors.textPrimary,
                  ),
                ),
              ],
            ),
          ),
        for (final o in objectives)
          Padding(
            padding: const EdgeInsets.only(top: 4),
            child: Row(
              children: [
                Icon(Icons.check_circle, size: 14, color: StudioColors.emerald),
                const SizedBox(width: 6),
                Text(
                  o.label,
                  style: const TextStyle(fontSize: 12, color: StudioColors.textPrimary),
                ),
              ],
            ),
          ),
      ],
    );
  }
}
