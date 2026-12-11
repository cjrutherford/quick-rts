import 'package:flutter/material.dart';

import '../../engine/game_engine.dart';
import '../../state/studio_controller.dart';
import '../shared.dart';
import 'controls_reference.dart';
import 'landscape.dart';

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
      await widget.controller.refreshInstalledCampaigns(notify: false);
      await widget.controller.refreshCampaignMeta(notify: false);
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
          width: 1120,
          constraints: const BoxConstraints(maxHeight: 800),
          margin: const EdgeInsets.all(12),
          padding: EdgeInsets.all(MediaQuery.sizeOf(context).width < 600 ? 10 : 20),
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

    final compact = MediaQuery.sizeOf(context).width < 850;
    final c = widget.controller;
    final done = c.project.campaignCompleted;
    final completed = _missions.where((m) => done.contains(m.id)).length;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Row(
          children: [
            const Icon(Icons.shield_outlined, color: StudioColors.teal, size: 29),
            const SizedBox(width: 10),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    c.activeCampaignMeta.title.toUpperCase(),
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: const TextStyle(
                      fontFamily: 'PlexCondensed',
                      fontSize: 22,
                      fontWeight: FontWeight.bold,
                      letterSpacing: 1,
                      color: Colors.white,
                    ),
                  ),
                  if (c.activeCampaignMeta.author.isNotEmpty)
                    Text(
                      'by ${c.activeCampaignMeta.author} · v${c.activeCampaignMeta.version}',
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: const TextStyle(fontSize: 11),
                    ),
                ],
              ),
            ),
            if (!compact) ...[
              const _FactionPill(label: 'Iron Vanguard', color: StudioColors.cyan),
              const SizedBox(width: 6),
              const _FactionPill(label: 'Crimson Swarm', color: Color(0xffff8085)),
              const SizedBox(width: 6),
              const _FactionPill(label: 'Obsidian Order', color: StudioColors.amber),
            ],
          ],
        ),
        const SizedBox(height: 16),
        Expanded(
          child: Flex(
            direction: compact ? Axis.vertical : Axis.horizontal,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              SizedBox(
                width: compact ? null : 255,
                height: compact ? 92 : null,
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    Row(
                      children: [
                        Expanded(
                          child: FittedBox(
                            fit: BoxFit.scaleDown,
                            alignment: Alignment.centerLeft,
                            child: Text(
                              'MISSIONS   $completed/${_missions.length}',
                              style: _label,
                            ),
                          ),
                        ),
                        const SizedBox(width: 8),
                        InkWell(
                          onTap: () {
                            widget.controller.toggleDemoUnlockAll();
                            setState(() {});
                          },
                          borderRadius: BorderRadius.circular(4),
                          child: Container(
                            padding: const EdgeInsets.symmetric(
                              horizontal: 8,
                              vertical: 5,
                            ),
                            decoration: BoxDecoration(
                              color: widget.controller.demoUnlockAll
                                  ? StudioColors.emerald.withValues(alpha: 0.18)
                                  : StudioColors.surface,
                              borderRadius: BorderRadius.circular(4),
                              border: Border.all(
                                color: widget.controller.demoUnlockAll
                                    ? StudioColors.emerald
                                    : StudioColors.borderStrong,
                              ),
                            ),
                            child: Row(
                              mainAxisSize: MainAxisSize.min,
                              children: [
                                Icon(
                                  widget.controller.demoUnlockAll
                                      ? Icons.lock_open
                                      : Icons.lock_outline,
                                  size: 12,
                                  color: widget.controller.demoUnlockAll
                                      ? StudioColors.emerald
                                      : StudioColors.textMuted,
                                ),
                                const SizedBox(width: 4),
                                Text(
                                  widget.controller.demoUnlockAll
                                      ? 'All Unlocked'
                                      : 'Unlock All',
                                  style: TextStyle(
                                    fontSize: 10.5,
                                    fontWeight: FontWeight.w600,
                                    color: widget.controller.demoUnlockAll
                                        ? StudioColors.emerald
                                        : StudioColors.textPrimary,
                                  ),
                                ),
                              ],
                            ),
                          ),
                        ),
                      ],
                    ),
                    const SizedBox(height: 10),
                    Expanded(
                      child: ListView.separated(
                        scrollDirection: compact ? Axis.horizontal : Axis.vertical,
                        itemCount: _missions.length,
                        separatorBuilder: (_, _) =>
                            SizedBox(width: compact ? 5 : 0, height: compact ? 0 : 5),
                        itemBuilder: (context, i) {
                          final m = _missions[i];
                          final active = i == _selected;
                          final open = c.isUnlocked(m);
                          return Semantics(
                            button: true,
                            selected: active,
                            label: open
                                ? m.name
                                : '${m.name}, locked until ${m.requires.join(', ')}',
                            child: Material(
                              color: active
                                  ? const Color(0xff183d48)
                                  : StudioColors.surface,
                              child: InkWell(
                                onTap: () => setState(() => _selected = i),
                                child: Container(
                                  width: compact ? 220 : null,
                                  height: 43,
                                  padding: const EdgeInsets.symmetric(horizontal: 10),
                                  decoration: BoxDecoration(
                                    border: Border(
                                      left: BorderSide(
                                        color: active
                                            ? StudioColors.teal
                                            : StudioColors.border,
                                        width: 3,
                                      ),
                                    ),
                                  ),
                                  child: Row(
                                    children: [
                                      Text(
                                        _number(i),
                                        style: TextStyle(
                                          fontFamily: 'PlexCondensed',
                                          fontSize: 16,
                                          fontWeight: FontWeight.bold,
                                          color: active
                                              ? StudioColors.teal
                                              : StudioColors.textMuted,
                                        ),
                                      ),
                                      const SizedBox(width: 10),
                                      Expanded(
                                        child: Text(
                                          _name(m),
                                          maxLines: 2,
                                          overflow: TextOverflow.ellipsis,
                                          style: TextStyle(
                                            fontSize: 13,
                                            fontWeight: FontWeight.w600,
                                            color: open || active
                                                ? Colors.white
                                                : StudioColors.textMuted,
                                          ),
                                        ),
                                      ),
                                      if (done.contains(m.id))
                                        const Icon(
                                          Icons.check_circle,
                                          size: 15,
                                          color: StudioColors.emerald,
                                        )
                                      else if (!open)
                                        const Icon(
                                          Icons.lock_outline,
                                          size: 14,
                                          color: StudioColors.textMuted,
                                        )
                                      else if (active)
                                        const Icon(
                                          Icons.chevron_right,
                                          size: 17,
                                          color: StudioColors.teal,
                                        ),
                                    ],
                                  ),
                                ),
                              ),
                            ),
                          );
                        },
                      ),
                    ),
                  ],
                ),
              ),
              const SizedBox(width: 20, height: 10),
              Expanded(
                child: SingleChildScrollView(
                  key: ValueKey(mission.id),
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [
                      ClipRect(
                        child: CustomPaint(
                          painter: MissionLandscape(mission.theme, _selected),
                          child: Container(
                            constraints: const BoxConstraints(minHeight: 154),
                            padding: const EdgeInsets.all(20),
                            alignment: Alignment.centerLeft,
                            child: FractionallySizedBox(
                              widthFactor: .66,
                              child: Column(
                                crossAxisAlignment: CrossAxisAlignment.start,
                                children: [
                                  Text('MISSION  ${_number(_selected)}', style: _label),
                                  const SizedBox(height: 4),
                                  Text(
                                    _name(mission),
                                    style: const TextStyle(
                                      fontFamily: 'PlexCondensed',
                                      fontWeight: FontWeight.bold,
                                      fontSize: 34,
                                      height: 1.08,
                                      color: Colors.white,
                                      shadows: [
                                        Shadow(blurRadius: 8, color: Colors.black),
                                      ],
                                    ),
                                  ),
                                  const SizedBox(height: 12),
                                  _RegionBadge(
                                    theme: mission.theme,
                                    label: mission.region,
                                  ),
                                ],
                              ),
                            ),
                          ),
                        ),
                      ),
                      if (mission.summary.isNotEmpty)
                        Padding(
                          padding: const EdgeInsets.only(top: 14),
                          child: Text(
                            mission.summary,
                            style: const TextStyle(
                              fontSize: 14,
                              height: 1.45,
                              fontWeight: FontWeight.w600,
                              color: StudioColors.textPrimary,
                            ),
                          ),
                        ),
                      const SizedBox(height: 16),
                      Container(
                        color: StudioColors.surfaceAlt,
                        padding: const EdgeInsets.all(13),
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            Row(
                              children: [
                                const Text('OBJECTIVES', style: _label),
                                const Spacer(),
                                if (mission.seconds > 0)
                                  Text('~${mission.seconds.round()}s'),
                              ],
                            ),
                            for (final objective in mission.objectives)
                              Padding(
                                padding: const EdgeInsets.only(top: 6),
                                child: Row(
                                  children: [
                                    const Icon(
                                      Icons.gps_fixed,
                                      color: StudioColors.teal,
                                      size: 15,
                                    ),
                                    const SizedBox(width: 9),
                                    Expanded(
                                      child: Text(
                                        objective,
                                        style: const TextStyle(
                                          fontSize: 14,
                                          color: Colors.white,
                                        ),
                                      ),
                                    ),
                                  ],
                                ),
                              ),
                          ],
                        ),
                      ),
                      const SizedBox(height: 16),
                      Text(
                        mission.briefing,
                        style: const TextStyle(
                          fontSize: 14,
                          height: 1.5,
                          color: StudioColors.textPrimary,
                        ),
                      ),
                    ],
                  ),
                ),
              ),
            ],
          ),
        ),
        const Divider(height: 26, color: StudioColors.borderStrong),
        Wrap(
          spacing: 12,
          runSpacing: 6,
          alignment: WrapAlignment.end,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            if (widget.controller.installedCampaigns.isNotEmpty ||
                widget.controller.activeCampaignMeta.custom)
              PopupMenuButton<String>(
                tooltip: 'Switch campaign package',
                color: StudioColors.surface,
                onSelected: (choice) async {
                  setState(() => _loading = true);
                  if (choice == '__builtin__') {
                    await widget.controller.resetToBuiltInCampaign();
                  } else {
                    await widget.controller.loadInstalledCampaign(choice);
                  }
                  await _load();
                },
                itemBuilder: (_) => [
                  const PopupMenuItem(
                    value: '__builtin__',
                    child: Text('Vanguard Chronicles (Built-in)'),
                  ),
                  for (final c in widget.controller.installedCampaigns)
                    PopupMenuItem(
                      value: c.path,
                      child: Text('${c.title} (${c.missionCount}m)'),
                    ),
                ],
                child: Container(
                  padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 5),
                  decoration: BoxDecoration(
                    color: StudioColors.surface,
                    borderRadius: BorderRadius.circular(4),
                    border: Border.all(color: StudioColors.borderStrong),
                  ),
                  child: const Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Icon(
                        Icons.folder_special,
                        size: 13,
                        color: StudioColors.violetSoft,
                      ),
                      SizedBox(width: 5),
                      Text('Switch Campaign', style: TextStyle(fontSize: 11)),
                    ],
                  ),
                ),
              ),
            if (!widget.controller.isStandaloneGameBuild)
              TextButton(
                onPressed: () => widget.controller.showBriefing(false),
                child: const Text('Back to editor'),
              ),

            if (mission.index == 0 && widget.controller.isUnlocked(mission)) ...[
              Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  Checkbox(
                    activeColor: StudioColors.teal,
                    checkColor: StudioColors.sunken,
                    value: widget.controller.guidedTutorial,
                    onChanged: (v) =>
                        setState(() => widget.controller.guidedTutorial = v ?? false),
                  ),
                  const Text(
                    'Guided Basic Training',
                    style: TextStyle(color: StudioColors.textPrimary, fontSize: 12),
                  ),
                ],
              ),
            ],
            OutlinedButton.icon(
              style: OutlinedButton.styleFrom(
                foregroundColor: StudioColors.teal,
                side: const BorderSide(color: StudioColors.borderStrong),
              ),
              onPressed: () => showControlsReference(context, widget.controller),
              icon: const Icon(Icons.keyboard, size: 16),
              label: const Text('Controls'),
            ),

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
                backgroundColor: StudioColors.teal,
                foregroundColor: StudioColors.sunken,
                disabledBackgroundColor: StudioColors.surface,
                padding: const EdgeInsets.symmetric(horizontal: 20, vertical: 12),
              ),
            ),
          ],
        ),
      ],
    );
  }

  static const _label = TextStyle(
    fontSize: 11,
    fontWeight: FontWeight.bold,
    letterSpacing: 1.45,
    color: StudioColors.teal,
  );
  String _number(int index) => (index + 1).toString().padLeft(2, '0');
  String _name(MissionBrief m) => m.name.replaceFirst(RegExp(r'^Mission \d+:\s*'), '');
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
          _Transmission(message: message, reply: controller.showingUnitReply),
        Wrap(
          spacing: 8,
          runSpacing: 5,
          children: [
            for (final o in objectives)
              Container(
                constraints: const BoxConstraints(minWidth: 210, maxWidth: 290),
                padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
                decoration: BoxDecoration(
                  color: StudioColors.panel.withValues(alpha: 0.92),
                  borderRadius: BorderRadius.circular(4),
                  border: Border.all(
                    color: o.complete ? StudioColors.emerald : StudioColors.border,
                  ),
                ),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Row(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        Icon(
                          o.complete ? Icons.check_circle : Icons.radio_button_unchecked,
                          size: 13,
                          color: o.complete
                              ? StudioColors.emerald
                              : StudioColors.textMuted,
                        ),
                        const SizedBox(width: 6),
                        Flexible(
                          child: Text(
                            o.label,
                            style: TextStyle(
                              fontSize: 11.5,
                              fontWeight: FontWeight.w600,
                              color: o.complete
                                  ? StudioColors.emerald
                                  : StudioColors.textPrimary,
                            ),
                            overflow: TextOverflow.ellipsis,
                          ),
                        ),
                        if (o.detail.isNotEmpty) ...[
                          const SizedBox(width: 6),
                          Text(
                            o.detail,
                            style: const TextStyle(
                              fontSize: 10,
                              color: StudioColors.textMuted,
                            ),
                          ),
                        ],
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
                          valueColor: const AlwaysStoppedAnimation(
                            StudioColors.violetSoft,
                          ),
                        ),
                      ),
                    ],
                  ],
                ),
              ),
          ],
        ),
        const SizedBox(height: 6),
      ],
    );
  }
}

class _Transmission extends StatelessWidget {
  const _Transmission({required this.message, required this.reply});
  final String message;
  final bool reply;

  @override
  Widget build(BuildContext context) {
    final color = reply ? StudioColors.teal : StudioColors.amber;
    return Container(
      margin: const EdgeInsets.only(bottom: 6),
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 7),
      decoration: BoxDecoration(
        color: Color.alphaBlend(color.withValues(alpha: .1), StudioColors.sunken),
        border: Border(left: BorderSide(color: color, width: 3)),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Icon(
            reply ? Icons.graphic_eq : Icons.campaign_outlined,
            color: color,
            size: 18,
          ),
          const SizedBox(width: 8),
          Flexible(
            child: Text(
              message,
              style: TextStyle(
                fontWeight: FontWeight.w600,
                fontSize: 13,
                color: reply ? StudioColors.textPrimary : color,
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class _FactionPill extends StatelessWidget {
  const _FactionPill({required this.label, required this.color});

  final String label;
  final Color color;

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 2),
      decoration: BoxDecoration(
        color: color.withValues(alpha: 0.14),
        borderRadius: BorderRadius.circular(3),
        border: Border.all(color: color.withValues(alpha: 0.55)),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Container(
            width: 6,
            height: 6,
            decoration: BoxDecoration(color: color, shape: BoxShape.circle),
          ),
          const SizedBox(width: 5),
          Text(
            label,
            style: TextStyle(fontSize: 10, fontWeight: FontWeight.w600, color: color),
          ),
        ],
      ),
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
                    ControlsButton(controller: controller),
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
        '${controller.units.where((u) => u.alliance == 0 && (u.defId.contains('worker') || (u.defId.isEmpty && u.speed > 0 && u.colorG > u.colorR))).length}',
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

/// Colour-coded regional biome pill displayed beside each chapter title.
class _RegionBadge extends StatelessWidget {
  const _RegionBadge({required this.theme, required this.label});

  final String theme;
  final String label;

  @override
  Widget build(BuildContext context) {
    final (Color accent, IconData icon) = switch (theme) {
      'badlands' => (const Color(0xFFE09F5A), Icons.landscape),
      'swamp' => (const Color(0xFF4ADE80), Icons.water),
      'obsidian' => (StudioColors.violetSoft, Icons.auto_awesome),
      'frost' => (const Color(0xFF7DD3FC), Icons.ac_unit),
      'ashlands' => (const Color(0xFFFB7185), Icons.local_fire_department),
      _ => (StudioColors.emerald, Icons.terrain),
    };
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 4),
      decoration: BoxDecoration(
        color: accent.withValues(alpha: 0.14),
        borderRadius: BorderRadius.circular(14),
        border: Border.all(color: accent.withValues(alpha: 0.55)),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Icon(icon, size: 13, color: accent),
          const SizedBox(width: 5),
          Flexible(
            child: Text(
              label.toUpperCase(),
              style: TextStyle(
                fontSize: 10,
                fontWeight: FontWeight.bold,
                letterSpacing: 0.8,
                color: accent,
              ),
            ),
          ),
        ],
      ),
    );
  }
}
