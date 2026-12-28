import 'package:flutter/material.dart';

import '../../engine/game_engine.dart';
import '../../state/studio_controller.dart';
import '../insignia.dart';
import '../shared.dart';
import 'controls_reference.dart';
import 'landscape.dart';
import 'iron_pass.dart';
import 'portraits.dart';
import 'livery_picker.dart';
import 'mission_overlay.dart';
import 'save_dialog.dart';

/// Mission briefing, shown before a mission starts.
///
/// The briefing is not decoration. It is where the player learns the objective,
/// which is the difference between "kill everything" and "hold this for two
/// minutes" -- the whole reason the objective system exists.
class BriefingScreen extends StatefulWidget {
  const BriefingScreen({required this.controller, this.onBackToTitle, super.key});

  final StudioController controller;
  final VoidCallback? onBackToTitle;

  @override
  State<BriefingScreen> createState() => _BriefingScreenState();
}

class _BriefingScreenState extends State<BriefingScreen> {
  List<MissionBrief> _missions = const [];
  int _selected = 0;
  final _briefingScroll = ScrollController(keepScrollOffset: false);
  bool _loading = true;
  String? _error;

  @override
  void initState() {
    super.initState();
    _load();
  }

  void _readSelected() {
    final c = widget.controller;
    c.missionVoice.stopNarration();
    if (_missions.isNotEmpty && c.isUnlocked(_missions[_selected])) {
      c.missionVoice.narrate(_missions[_selected].briefing);
    }
  }

  @override
  void dispose() {
    widget.controller.missionVoice.stopNarration();
    _briefingScroll.dispose();
    super.dispose();
  }

  Future<void> _load() async {
    widget.controller.missionVoice.stopNarration();
    try {
      await widget.controller.refreshInstalledCampaigns(notify: false);
      await widget.controller.refreshCampaignMeta(notify: false);
      await widget.controller.refreshCampaign();
      final missions = widget.controller.campaignMissions;
      if (!mounted) return;
      setState(() {
        _missions = missions;
        final c = widget.controller;
        final requested = missions.indexWhere(
          (m) => m.id == c.nextBriefingId && c.isUnlocked(m),
        );
        c.nextBriefingId = null;
        final pending = missions.indexWhere(
          (m) => c.isUnlocked(m) && !c.project.campaignCompleted.contains(m.id),
        );
        final firstOpen = missions.indexWhere(c.isUnlocked);
        _selected = requested >= 0
            ? requested
            : pending >= 0
            ? pending
            : (firstOpen < 0 ? 0 : firstOpen);
        _loading = false;
      });
      _readSelected();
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
            gradient: LinearGradient(
              begin: Alignment.topLeft,
              end: Alignment.bottomRight,
              colors: [
                Color.alphaBlend(
                  StudioColors.teal.withValues(alpha: .07),
                  StudioColors.panel,
                ),
                StudioColors.panel,
                StudioColors.sunken,
              ],
              stops: const [0, .42, 1],
            ),
            boxShadow: const [
              BoxShadow(color: Color(0x66000000), blurRadius: 36, offset: Offset(0, 12)),
            ],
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
    final pilot =
        !c.activeCampaignMeta.custom && mission.id == StudioController.ironPassId;
    final chapter = c.activeCampaignMeta.custom
        ? 0
        : StudioController.chapterIds.indexOf(mission.id) + 1;
    // Preserve runtime slots for progress and replays. Brief the return trip
    // after the outward route, before optional rescues or the final broadcast.
    final fieldOrders = mission.objectives.toList();
    if ((chapter == 6 || chapter == 9 || chapter == 10) && fieldOrders.length >= 8) {
      final returnTrip = fieldOrders.removeAt(2);
      fieldOrders.insert(7, returnTrip);
    }
    final done = c.project.campaignCompleted;
    final completed = _missions.where((m) => done.contains(m.id)).length;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Row(
          children: [
            Insignia.citadel.image(36),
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
            if (!compact)
              for (final (side, name, colour) in const [
                (0, 'Iron Vanguard', StudioColors.cyan),
                (1, 'Crimson Swarm', Color(0xffff8085)),
                (2, 'Obsidian Order', StudioColors.amber),
              ])
                Padding(
                  padding: const EdgeInsets.only(right: 6),
                  child: _FactionPill(
                    label: name,
                    color: c.liveries.colour(side, colour),
                  ),
                ),
            if (c.isUnlocked(mission))
              FilterChip(
                tooltip: 'Larger enemy waves (about 50% more troops).',
                label: const Text('Veteran waves', style: TextStyle(fontSize: 12)),
                visualDensity: VisualDensity.compact,
                selected: c.veteranWaves,
                onSelected: (value) => setState(() => c.veteranWaves = value),
              ),
            SizedBox(
              height: 34,
              child: compact
                  ? IconButton(
                      tooltip: 'Army skins',
                      onPressed: () => showLiveryPicker(context, c),
                      color: StudioColors.teal,
                      iconSize: 18,
                      padding: EdgeInsets.zero,
                      icon: const Icon(Icons.format_paint),
                    )
                  : TextButton.icon(
                      onPressed: () => showLiveryPicker(context, c),
                      style: TextButton.styleFrom(foregroundColor: StudioColors.teal),
                      icon: const Icon(Icons.format_paint, size: 16),
                      label: const Text('Army skins'),
                    ),
            ),
          ],
        ),
        SizedBox(
          height: 16,
          child: Row(
            children: [
              for (final (index, mission) in _missions.indexed)
                Expanded(
                  child: Container(
                    height: 2,
                    margin: const EdgeInsets.symmetric(horizontal: 1),
                    color: c.project.campaignCompleted.contains(mission.id)
                        ? StudioColors.emerald
                        : index == _selected
                        ? StudioColors.amber
                        : StudioColors.border,
                  ),
                ),
            ],
          ),
        ),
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
                                onTap: () {
                                  setState(() => _selected = i);
                                  _readSelected();
                                },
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
                child: Scrollbar(
                  controller: _briefingScroll,
                  thumbVisibility: true,
                  child: SingleChildScrollView(
                    controller: _briefingScroll,
                    padding: const EdgeInsets.only(right: 10),
                    key: ValueKey(mission.id),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: [
                        ClipRect(
                          child: Stack(
                            children: [
                              if (chapter > 1)
                                Positioned.fill(child: ChapterArt(chapter)),
                              if (chapter > 1)
                                const Positioned.fill(
                                  child: DecoratedBox(
                                    decoration: BoxDecoration(
                                      gradient: LinearGradient(
                                        colors: [Color(0xe0050e19), Color(0x18050e19)],
                                      ),
                                    ),
                                  ),
                                ),
                              CustomPaint(
                                painter: chapter > 0
                                    ? null
                                    : MissionLandscape(mission.theme, _selected),
                                child: Container(
                                  decoration: pilot
                                      ? const BoxDecoration(
                                          image: DecorationImage(
                                            image: AssetImage(ironPassArt),
                                            fit: BoxFit.cover,
                                            alignment: Alignment(0, .42),
                                          ),
                                        )
                                      : null,
                                  constraints: BoxConstraints(
                                    minHeight: chapter > 0 ? 192 : 154,
                                  ),
                                  padding: const EdgeInsets.all(20),
                                  alignment: Alignment.centerLeft,
                                  child: FractionallySizedBox(
                                    widthFactor: .66,
                                    child: Column(
                                      crossAxisAlignment: CrossAxisAlignment.start,
                                      children: [
                                        Text(
                                          'MISSION  ${_number(_selected)}',
                                          style: _label,
                                        ),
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
                            ],
                          ),
                        ),
                        if (mission.briefing.isNotEmpty && c.isUnlocked(mission))
                          Wrap(
                            crossAxisAlignment: WrapCrossAlignment.center,
                            children: [
                              TextButton.icon(
                                style: TextButton.styleFrom(
                                  foregroundColor: StudioColors.teal,
                                ),
                                icon: const Icon(Icons.replay, size: 17),
                                label: const Text('Replay briefing'),
                                onPressed: () {
                                  if (!c.missionVoice.enabled) {
                                    c.toggleMissionVoice();
                                  }
                                  _readSelected();
                                },
                              ),
                              IconButton(
                                tooltip: 'Stop briefing',
                                icon: const Icon(Icons.stop_circle_outlined, size: 19),
                                onPressed: c.missionVoice.stopNarration,
                              ),
                              IconButton(
                                tooltip: c.missionVoice.enabled
                                    ? 'Mute voices'
                                    : 'Enable voices',
                                icon: Icon(
                                  c.missionVoice.enabled
                                      ? Icons.volume_up
                                      : Icons.volume_off,
                                  size: 19,
                                ),
                                onPressed: () {
                                  setState(c.toggleMissionVoice);
                                  if (c.missionVoice.enabled) _readSelected();
                                },
                              ),
                            ],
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
                                    Text(
                                      mission.seconds < 60
                                          ? '${mission.seconds.round()}s'
                                          : '${(mission.seconds / c.gameSpeed / 60).floor()}+ min',
                                    ),
                                ],
                              ),
                              if (mission.hasReturningCrew(
                                c.project.save.veteranFlags(c.project.activeCampaignId),
                              ))
                                const Padding(
                                  padding: EdgeInsets.only(top: 8),
                                  child: Text(
                                    'Veteran support available from an earlier rescue',
                                    style: TextStyle(
                                      color: StudioColors.emerald,
                                      fontSize: 12,
                                    ),
                                  ),
                                ),
                              for (final objective in fieldOrders)
                                Padding(
                                  padding: const EdgeInsets.only(top: 6),
                                  child: Row(
                                    children: [
                                      Icon(
                                        mission.operations[objective]?['optional'] == true
                                            ? Icons.explore_outlined
                                            : Icons.gps_fixed,
                                        color:
                                            mission.operations[objective]?['optional'] ==
                                                true
                                            ? StudioColors.teal
                                            : StudioColors.amber,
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
                        if (mission.briefing.isNotEmpty)
                          _FieldBriefing(
                            text: mission.briefing,
                            campaignCast: !c.activeCampaignMeta.custom,
                            pilot: chapter > 0,
                          ),
                        if (mission.recon.isNotEmpty) ...[
                          const SizedBox(height: 12),
                          Text(
                            'RECON  /  FIELD NOTES',
                            style: Theme.of(context).textTheme.labelSmall?.copyWith(
                              color: StudioColors.teal,
                              letterSpacing: 1.4,
                            ),
                          ),
                          const SizedBox(height: 5),
                          Text(
                            mission.recon,
                            style: const TextStyle(
                              fontSize: 12,
                              height: 1.45,
                              color: StudioColors.textMuted,
                            ),
                          ),
                        ],
                      ],
                    ),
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
            if (widget.onBackToTitle != null)
              TextButton(
                style: TextButton.styleFrom(foregroundColor: StudioColors.teal),
                onPressed: widget.onBackToTitle,
                child: const Text('Title screen'),
              ),
            IconButton(
              tooltip: 'Manage saves',
              onPressed: () async {
                await showSaveDialog(context, widget.controller);
                if (mounted) await _load();
              },
              icon: const Icon(Icons.save_outlined, size: 18),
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
                  ? () {
                      widget.controller.missionVoice.stopNarration();
                      widget.controller.startMission(mission.index);
                    }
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

/// The first paragraph sets the scene. Further paragraphs carry field orders.
class _FieldBriefing extends StatelessWidget {
  const _FieldBriefing({
    required this.text,
    required this.campaignCast,
    this.pilot = false,
  });
  final bool pilot;
  final bool campaignCast;
  final String text;

  @override
  Widget build(BuildContext context) {
    final paragraphs = text.trim().split(RegExp(r'\r?\n\s*\r?\n'));
    final named = campaignCast && paragraphs.length == 3;
    Widget speaker(String name) => Padding(
      padding: const EdgeInsets.only(bottom: 4, top: 6),
      child: Row(
        children: [
          if (pilot) ...[
            Portrait(
              speaker: name,
              uniform: StudioColors.teal,
              illustrated: true,
              size: 40,
            ),
            const SizedBox(width: 9),
          ],
          Text(
            name,
            style: const TextStyle(
              fontSize: 12,
              fontWeight: FontWeight.bold,
              color: StudioColors.amber,
            ),
          ),
        ],
      ),
    );
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (named) speaker('Scout Lyric'),
        Text(
          paragraphs.first,
          style: const TextStyle(
            fontSize: 15,
            height: 1.5,
            color: StudioColors.textPrimary,
          ),
        ),
        if (paragraphs.length > 1) ...[
          const SizedBox(height: 14),
          const Row(
            children: [
              Icon(Icons.map_outlined, size: 16, color: StudioColors.teal),
              SizedBox(width: 8),
              Text(
                'FIELD ORDERS',
                style: TextStyle(
                  color: StudioColors.teal,
                  fontSize: 11,
                  letterSpacing: 1.5,
                  fontWeight: FontWeight.bold,
                ),
              ),
            ],
          ),
          const SizedBox(height: 6),
          for (final (index, line) in paragraphs.skip(1).indexed) ...[
            if (named) speaker(index == 0 ? 'Commander Vance' : 'Chief Rowan'),
            Text(
              line,
              style: const TextStyle(
                fontSize: 14,
                height: 1.5,
                color: StudioColors.textPrimary,
              ),
            ),
          ],
        ],
      ],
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
            style: TextStyle(
              fontSize: 10,
              fontWeight: FontWeight.w600,
              color: Color.lerp(color, Colors.white, .45),
            ),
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
    final dispatch = controller.isPlaytestingCustomMission
        ? controller.missionDraft.debriefing
        : index >= 0
        ? campaign[index].debriefing
        : '';
    final finished =
        index >= 0 &&
        !controller.isPlaytestingCustomMission &&
        campaign.every((m) => controller.project.campaignCompleted.contains(m.id));

    return Positioned.fill(
      child: ColoredBox(
        color: Colors.black.withValues(alpha: 0.82),
        child: Center(
          child: SingleChildScrollView(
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
                  Text(
                    finished ? 'CAMPAIGN COMPLETE' : 'MISSION COMPLETE',
                    textAlign: TextAlign.center,
                    style: const TextStyle(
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
                  if (controller.ironPassPilot || controller.storyChapter == 10)
                    ConvoyArrival(finale: controller.storyChapter == 10)
                  else if (controller.storyChapter > 1)
                    AspectRatio(
                      aspectRatio: 16 / 9,
                      child: ChapterArt(controller.storyChapter),
                    ),
                  if (dispatch.isNotEmpty) ...[
                    Container(
                      padding: const EdgeInsets.all(16),
                      decoration: const BoxDecoration(
                        color: StudioColors.surfaceAlt,
                        border: Border(
                          left: BorderSide(color: StudioColors.teal, width: 3),
                        ),
                      ),
                      child: Text(
                        dispatch,
                        style: const TextStyle(fontSize: 15, height: 1.5),
                      ),
                    ),
                    const SizedBox(height: 16),
                  ],
                  // The last word belongs to whoever saw it end.
                  if (controller.radio.log.lastOrNull case final last?) ...[
                    RadioCard(
                      pilot: controller.storyChapter > 0,
                      call: last,
                      uniform: controller.liveries.colour(0, StudioColors.cyan),
                    ),
                    const SizedBox(height: 16),
                  ],
                  _Stats(controller: controller),
                  const SizedBox(height: 20),
                  Wrap(
                    alignment: WrapAlignment.spaceBetween,
                    crossAxisAlignment: WrapCrossAlignment.center,
                    children: [
                      if (!controller.isPlaytestingCustomMission && unlocked)
                        TextButton(
                          onPressed: controller.dismissCompletion,
                          child: const Text('Campaign list'),
                        ),
                      ControlsButton(controller: controller),
                      if (controller.isPlaytestingCustomMission)
                        FilledButton.icon(
                          onPressed: controller.exitGameMode,
                          icon: const Icon(Icons.edit, size: 18),
                          label: const Text('Return to Studio'),
                        )
                      else if (next != null && unlocked)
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
    final elapsed = controller.missionElapsed.floor();
    final campaign = controller.campaignMissions;
    final index = campaign.indexWhere((m) => m.id == controller.missionId);
    final awards = <String, String>{};
    if (!controller.isPlaytestingCustomMission && index >= 0) {
      for (final o in objectives) {
        final award = campaign[index].operations[o.label]?['award'];
        if (!o.complete || award is! String || award.isEmpty) continue;
        final next = campaign
            .skip(index + 1)
            .where((m) => m.hasReturningCrew({award}))
            .firstOrNull;
        if (next != null) awards[o.label] = next.name;
      }
    }
    final entries = <(String, String)>[
      ('Mission time', '${elapsed ~/ 60}:${(elapsed % 60).toString().padLeft(2, '0')}'),
      (
        'Objectives',
        '${objectives.where((o) => o.complete).length} of ${objectives.length}',
      ),
      ('Gold remaining', '${controller.playerGold} g'),
      (
        'Workers alive',
        '${controller.units.where((u) => u.alliance == 0 && (u.defId.contains('worker') || (u.defId.isEmpty && u.speed > 0 && u.colorG > u.colorR))).length}',
      ),
      (
        'Hostiles left',
        '${controller.units.where((u) => u.alliance == 1 || u.alliance == 2).length}',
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
                Icon(
                  o.complete ? Icons.check_circle : Icons.remove_circle_outline,
                  size: 14,
                  color: o.complete ? StudioColors.emerald : StudioColors.textMuted,
                ),
                const SizedBox(width: 6),
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(
                        o.label,
                        style: const TextStyle(
                          fontSize: 12,
                          color: StudioColors.textPrimary,
                        ),
                      ),
                      if (awards[o.label] case final chapter?)
                        Text(
                          'Veteran support available in $chapter',
                          style: const TextStyle(fontSize: 12, color: StudioColors.teal),
                        ),
                    ],
                  ),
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
