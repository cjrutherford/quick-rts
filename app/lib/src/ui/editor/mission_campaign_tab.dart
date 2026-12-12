import 'package:flutter/material.dart';

import '../../data/authoring_models.dart';
import '../../state/studio_controller.dart';
import '../shared.dart';

/// Story, Mission Designer, Campaign Sequencer & `.rtscampaign` Publisher.
///
/// Turns the Studio into a full narrative RTS authoring tool: design the
/// briefing, objectives, and timed story/wave triggers for each chapter,
/// playtest instantly, sequence chapters into a campaign, and export a
/// self-contained `.rtscampaign` bundle playable in Standalone Game Mode.
class MissionCampaignTab extends StatefulWidget {
  const MissionCampaignTab({required this.controller, super.key});

  final StudioController controller;

  @override
  State<MissionCampaignTab> createState() => _MissionCampaignTabState();
}

class _MissionCampaignTabState extends State<MissionCampaignTab> {
  int _subTab = 0; // 0 = Mission & Story, 1 = Campaign & Release

  late final TextEditingController _missionId;
  late final TextEditingController _missionName;
  late final TextEditingController _missionSummary;
  late final TextEditingController _missionBriefing;
  late final TextEditingController _startGold;
  late final TextEditingController _startAether;

  late final TextEditingController _campTitle;
  late final TextEditingController _campAuthor;
  late final TextEditingController _campVersion;
  late final TextEditingController _campDesc;

  String _syncedMissionId = '';
  String? _statusError;

  StudioController get c => widget.controller;

  @override
  void initState() {
    super.initState();
    _missionId = TextEditingController();
    _missionName = TextEditingController();
    _missionSummary = TextEditingController();
    _missionBriefing = TextEditingController();
    _startGold = TextEditingController(text: '${c.playerGold}');
    _startAether = TextEditingController(text: '${c.playerAether}');
    _campTitle = TextEditingController(text: c.campaignDraft.title);
    _campAuthor = TextEditingController(text: c.campaignDraft.author);
    _campVersion = TextEditingController(text: c.campaignDraft.version);
    _campDesc = TextEditingController(text: c.campaignDraft.description);
    _pullDraftIntoControllers();
  }

  void _pullDraftIntoControllers() {
    final d = c.missionDraft;
    _syncedMissionId = '${d.id}|${d.name}';
    _missionId.text = d.id;
    _missionName.text = d.name;
    _missionSummary.text = d.summary;
    _missionBriefing.text = d.briefing;
    _startGold.text = '${c.playerGold}';
    _startAether.text = '${c.playerAether}';
  }

  @override
  void dispose() {
    for (final ctrl in [
      _missionId,
      _missionName,
      _missionSummary,
      _missionBriefing,
      _startGold,
      _startAether,
      _campTitle,
      _campAuthor,
      _campVersion,
      _campDesc,
    ]) {
      ctrl.dispose();
    }
    super.dispose();
  }

  void _commitMissionTextFields() {
    c.missionDraft.id = MissionDraft.sanitizeId(_missionId.text);
    c.missionDraft.name = _missionName.text;
    c.missionDraft.summary = _missionSummary.text;
    c.missionDraft.briefing = _missionBriefing.text;
    _syncedMissionId = '${c.missionDraft.id}|${c.missionDraft.name}';
  }

  void _commitCampaignTextFields() {
    c.updateCampaignDraft(() {
      c.campaignDraft.title = _campTitle.text.trim();
      c.campaignDraft.id = MissionDraft.sanitizeId(_campTitle.text);
      c.campaignDraft.author = _campAuthor.text.trim();
      c.campaignDraft.version = _campVersion.text.trim();
      c.campaignDraft.description = _campDesc.text.trim();
    });
  }

  @override
  Widget build(BuildContext context) {
    final keyNow = '${c.missionDraft.id}|${c.missionDraft.name}';
    if (keyNow != _syncedMissionId) {
      _pullDraftIntoControllers();
    }

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        _ModeBar(active: _subTab, onSelect: (i) => setState(() => _subTab = i)),
        if (_statusError != null)
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
            color: StudioColors.crimson.withValues(alpha: 0.18),
            child: Row(
              children: [
                Expanded(
                  child: Text(
                    _statusError!,
                    style: const TextStyle(fontSize: 10.5, color: StudioColors.crimson),
                  ),
                ),
                InkWell(
                  onTap: () => setState(() => _statusError = null),
                  child: const Icon(Icons.close, size: 13, color: StudioColors.crimson),
                ),
              ],
            ),
          ),
        Expanded(
          child: _subTab == 0
              ? _buildMissionDesigner(context)
              : _buildCampaignPublisher(context),
        ),
      ],
    );
  }

  Widget _buildMissionDesigner(BuildContext context) {
    final draft = c.missionDraft;
    return ListView(
      padding: const EdgeInsets.all(12),
      children: [
        Row(
          children: [
            Expanded(
              child: ElevatedButton.icon(
                onPressed: () async {
                  _commitMissionTextFields();
                  final err = await c.playtestCurrentMission();
                  if (mounted) setState(() => _statusError = err);
                },
                icon: const Icon(Icons.play_arrow, size: 15),
                label: const Text('Playtest', style: TextStyle(fontSize: 11)),
                style: ElevatedButton.styleFrom(
                  backgroundColor: StudioColors.emerald,
                  foregroundColor: Colors.white,
                  padding: const EdgeInsets.symmetric(vertical: 8),
                ),
              ),
            ),
            const SizedBox(width: 6),
            Expanded(
              child: ElevatedButton.icon(
                onPressed: () async {
                  _commitMissionTextFields();
                  final err = await c.saveMissionToCampaign();
                  if (mounted) setState(() => _statusError = err);
                },
                icon: const Icon(Icons.playlist_add, size: 15),
                label: const Text('Add to Campaign', style: TextStyle(fontSize: 10.5)),
                style: ElevatedButton.styleFrom(
                  backgroundColor: StudioColors.violet,
                  foregroundColor: Colors.white,
                  padding: const EdgeInsets.symmetric(vertical: 8),
                ),
              ),
            ),
          ],
        ),
        const SizedBox(height: 12),
        const SectionHeader('Story & Chapter Briefing'),
        const SizedBox(height: 6),
        _input('Mission ID', _missionId, onChanged: (_) => _commitMissionTextFields()),
        _input(
          'Chapter Title',
          _missionName,
          onChanged: (_) => _commitMissionTextFields(),
        ),
        _input(
          'One-Line Summary',
          _missionSummary,
          onChanged: (_) => _commitMissionTextFields(),
        ),
        _input(
          'Story Briefing (shown before mission starts)',
          _missionBriefing,
          maxLines: 4,
          onChanged: (_) => _commitMissionTextFields(),
        ),
        Row(
          children: [
            Expanded(
              child: _input(
                'Start Gold',
                _startGold,
                onChanged: (v) {
                  final parsed = int.tryParse(v);
                  if (parsed != null) c.setStartingResources(gold: parsed);
                },
              ),
            ),
            const SizedBox(width: 6),
            Expanded(
              child: _input(
                'Start Aether',
                _startAether,
                onChanged: (v) {
                  final parsed = int.tryParse(v);
                  if (parsed != null) c.setStartingResources(aether: parsed);
                },
              ),
            ),
          ],
        ),
        if (c.campaignDraft.missions.isNotEmpty) ...[
          const SizedBox(height: 6),
          const Text(
            'Requires Completed (Unlock DAG):',
            style: TextStyle(fontSize: 10, color: StudioColors.textMuted),
          ),
          const SizedBox(height: 4),
          Wrap(
            spacing: 4,
            runSpacing: 4,
            children: [
              for (final m in c.campaignDraft.missions)
                if ((m['id'] as String?) != draft.id)
                  FilterChip(
                    label: Text(
                      (m['name'] as String? ?? m['id'] as String? ?? ''),
                      style: const TextStyle(fontSize: 10),
                    ),
                    selected: draft.requires.contains(m['id']),
                    onSelected: (sel) {
                      c.updateMissionDraft(() {
                        final id = m['id'] as String;
                        if (sel) {
                          if (!draft.requires.contains(id)) draft.requires.add(id);
                        } else {
                          draft.requires.remove(id);
                        }
                      });
                    },
                    visualDensity: VisualDensity.compact,
                    selectedColor: StudioColors.violetWash,
                    backgroundColor: StudioColors.surface,
                  ),
            ],
          ),
        ],
        const SizedBox(height: 12),
        Row(
          children: [
            const Expanded(child: SectionHeader('Objectives')),
            PopupMenuButton<String>(
              tooltip: 'Add objective',
              color: StudioColors.surface,
              onSelected: (type) {
                c.updateMissionDraft(() {
                  draft.objectives.add(_defaultObjective(type));
                });
              },
              itemBuilder: (_) => const [
                PopupMenuItem(value: 'eliminate', child: Text('Eliminate Enemies')),
                PopupMenuItem(value: 'hold_zone', child: Text('Hold Zone')),
                PopupMenuItem(value: 'survive', child: Text('Survive Duration')),
                PopupMenuItem(value: 'reach', child: Text('Reach Target Point')),
                PopupMenuItem(value: 'escort', child: Text('Escort Convoy')),
                PopupMenuItem(value: 'spend', child: Text('Economy: Spend Gold')),
              ],
              child: Container(
                padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 3),
                decoration: BoxDecoration(
                  color: StudioColors.violetWash,
                  borderRadius: BorderRadius.circular(4),
                  border: Border.all(color: StudioColors.violet),
                ),
                child: const Text(
                  '+ Objective',
                  style: TextStyle(fontSize: 10, fontWeight: FontWeight.bold),
                ),
              ),
            ),
          ],
        ),
        const SizedBox(height: 6),
        for (var i = 0; i < draft.objectives.length; i++)
          _ObjectiveCard(
            controller: c,
            objective: draft.objectives[i],
            onDelete: draft.objectives.length > 1
                ? () => c.updateMissionDraft(() => draft.objectives.removeAt(i))
                : null,
          ),
        const SizedBox(height: 12),
        Row(
          children: [
            const Expanded(child: SectionHeader('Story Events & Waves')),
            PopupMenuButton<String>(
              tooltip: 'Add timed event or wave',
              color: StudioColors.surface,
              onSelected: (action) {
                c.updateMissionDraft(() {
                  if (action == 'message') {
                    draft.triggers.add(
                      MissionTriggerDraft(
                        action: 'message',
                        atSecond: 15,
                        text: 'Incoming transmission: hold the perimeter!',
                      ),
                    );
                  } else {
                    draft.triggers.add(
                      MissionTriggerDraft(
                        action: 'spawn_wave',
                        atSecond: 30,
                        label: 'Enemy Assault Wave',
                        defId: 'swarm_spawnling',
                        x: 0.65,
                        y: 0.65,
                        count: 5,
                      ),
                    );
                  }
                });
              },
              itemBuilder: (_) => const [
                PopupMenuItem(
                  value: 'message',
                  child: Text('Story Dialogue / Transmission'),
                ),
                PopupMenuItem(
                  value: 'spawn_wave',
                  child: Text('Timed Enemy / Ally Wave'),
                ),
              ],
              child: Container(
                padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 3),
                decoration: BoxDecoration(
                  color: StudioColors.violetWash,
                  borderRadius: BorderRadius.circular(4),
                  border: Border.all(color: StudioColors.violet),
                ),
                child: const Text(
                  '+ Trigger',
                  style: TextStyle(fontSize: 10, fontWeight: FontWeight.bold),
                ),
              ),
            ),
          ],
        ),
        const SizedBox(height: 6),
        for (var i = 0; i < draft.triggers.length; i++)
          _TriggerCard(
            controller: c,
            trigger: draft.triggers[i],
            onDelete: () => c.updateMissionDraft(() => draft.triggers.removeAt(i)),
          ),
        const SizedBox(height: 12),
        const SectionHeader('Remix Existing Mission'),
        const SizedBox(height: 6),
        Wrap(
          spacing: 5,
          runSpacing: 5,
          children: [
            for (var i = 0; i < 5; i++)
              OutlinedButton(
                onPressed: () async {
                  final err = await c.remixCatalogueMission(i);
                  if (mounted) {
                    setState(() {
                      _statusError = err;
                      _pullDraftIntoControllers();
                    });
                  }
                },
                style: OutlinedButton.styleFrom(
                  padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
                  minimumSize: Size.zero,
                  tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                ),
                child: Text('M${i + 1}', style: const TextStyle(fontSize: 10)),
              ),
          ],
        ),
      ],
    );
  }

  Widget _buildCampaignPublisher(BuildContext context) {
    final camp = c.campaignDraft;
    return ListView(
      padding: const EdgeInsets.all(12),
      children: [
        const SectionHeader('Campaign Package'),
        const SizedBox(height: 6),
        _input(
          'Campaign Title',
          _campTitle,
          onChanged: (_) => _commitCampaignTextFields(),
        ),
        Row(
          children: [
            Expanded(
              child: _input(
                'Author',
                _campAuthor,
                onChanged: (_) => _commitCampaignTextFields(),
              ),
            ),
            const SizedBox(width: 6),
            SizedBox(
              width: 80,
              child: _input(
                'Version',
                _campVersion,
                onChanged: (_) => _commitCampaignTextFields(),
              ),
            ),
          ],
        ),
        _input(
          'Campaign Description',
          _campDesc,
          maxLines: 2,
          onChanged: (_) => _commitCampaignTextFields(),
        ),
        const SizedBox(height: 8),
        Row(
          children: [
            Expanded(
              child: ElevatedButton.icon(
                onPressed: () async {
                  _commitMissionTextFields();
                  _commitCampaignTextFields();
                  final err = await c.playtestCustomCampaign();
                  if (mounted) setState(() => _statusError = err);
                },
                icon: const Icon(Icons.play_circle, size: 15),
                label: const Text('Play Campaign', style: TextStyle(fontSize: 10.5)),
                style: ElevatedButton.styleFrom(
                  backgroundColor: StudioColors.emerald,
                  foregroundColor: Colors.white,
                  padding: const EdgeInsets.symmetric(vertical: 8),
                ),
              ),
            ),
            const SizedBox(width: 6),
            Expanded(
              child: ElevatedButton.icon(
                onPressed: () => _publishBundle(context),
                icon: const Icon(Icons.rocket_launch, size: 15),
                label: const Text('Release Bundle', style: TextStyle(fontSize: 10.5)),
                style: ElevatedButton.styleFrom(
                  backgroundColor: StudioColors.violet,
                  foregroundColor: Colors.white,
                  padding: const EdgeInsets.symmetric(vertical: 8),
                ),
              ),
            ),
          ],
        ),
        const SizedBox(height: 14),
        SectionHeader('Chapters (${camp.missions.length})'),
        const SizedBox(height: 6),
        if (camp.missions.isEmpty)
          const Text(
            'No chapters added yet. Design your map & story in the Mission tab, '
            'then click "Add to Campaign".',
            style: TextStyle(fontSize: 11, color: StudioColors.textMuted),
          )
        else
          for (var i = 0; i < camp.missions.length; i++)
            _ChapterCard(
              index: i,
              total: camp.missions.length,
              mission: camp.missions[i],
              onEdit: () async {
                final err = await c.loadMissionIntoEditor(camp.missions[i]);
                if (mounted) {
                  setState(() {
                    _statusError = err;
                    _subTab = 0;
                    _pullDraftIntoControllers();
                  });
                }
              },
              onMoveUp: i > 0 ? () => c.moveCampaignMission(i, i - 1) : null,
              onMoveDown: i < camp.missions.length - 1
                  ? () => c.moveCampaignMission(i, i + 1)
                  : null,
              onRemove: () => c.removeMissionFromCampaign(i),
            ),
        const SizedBox(height: 14),
        Row(
          children: [
            const Expanded(child: SectionHeader('Installed Campaigns')),
            IconButton(
              onPressed: c.refreshInstalledCampaigns,
              icon: const Icon(Icons.refresh, size: 14),
              tooltip: 'Scan for .rtscampaign bundles',
              visualDensity: VisualDensity.compact,
            ),
          ],
        ),
        const SizedBox(height: 4),
        Container(
          padding: const EdgeInsets.all(8),
          decoration: BoxDecoration(
            color: StudioColors.surface,
            borderRadius: BorderRadius.circular(5),
            border: Border.all(color: StudioColors.border),
          ),
          child: Row(
            children: [
              Expanded(
                child: Text(
                  'Active: ${c.activeCampaignMeta.title}',
                  style: const TextStyle(fontSize: 10.5, fontWeight: FontWeight.bold),
                ),
              ),
              if (c.activeCampaignMeta.custom)
                TextButton(
                  onPressed: c.resetToBuiltInCampaign,
                  child: const Text('Built-in', style: TextStyle(fontSize: 10)),
                ),
            ],
          ),
        ),
        const SizedBox(height: 6),
        for (final entry in c.installedCampaigns)
          Container(
            margin: const EdgeInsets.only(bottom: 5),
            padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 6),
            decoration: BoxDecoration(
              color: StudioColors.surface,
              borderRadius: BorderRadius.circular(4),
              border: Border.all(color: StudioColors.border),
            ),
            child: Row(
              children: [
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(
                        entry.title,
                        style: const TextStyle(fontSize: 11, fontWeight: FontWeight.bold),
                      ),
                      Text(
                        '${entry.missionCount} mission(s) · v${entry.version}',
                        style: const TextStyle(
                          fontSize: 9.5,
                          color: StudioColors.textMuted,
                        ),
                      ),
                    ],
                  ),
                ),
                TextButton(
                  onPressed: () async {
                    final err = await c.loadInstalledCampaign(entry.path);
                    if (mounted) {
                      setState(() => _statusError = err);
                      if (err == null) c.showBriefing(true);
                    }
                  },
                  child: const Text('Play', style: TextStyle(fontSize: 10.5)),
                ),
              ],
            ),
          ),
      ],
    );
  }

  Future<void> _publishBundle(BuildContext context) async {
    _commitMissionTextFields();
    _commitCampaignTextFields();
    final (path, err) = await c.publishCampaignBundle();
    if (!context.mounted) return;
    setState(() => _statusError = err);
    if (err != null) return;
    showDialog<void>(
      context: context,
      builder: (ctx) => AlertDialog(
        backgroundColor: StudioColors.surface,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(8),
          side: const BorderSide(color: StudioColors.emerald),
        ),
        title: const Text(
          'Campaign Bundle Released',
          style: TextStyle(color: Colors.white, fontSize: 16),
        ),
        content: Text(
          'Exported self-contained campaign package:\n$path\n\n'
          'It includes all chapters, terrain, custom units, production rules, '
          'objectives, and story triggers.\n\n'
          'To package as a standalone playable game build:\n'
          './rts package campaign $path linux',
          style: const TextStyle(
            color: StudioColors.textPrimary,
            fontSize: 12.5,
            height: 1.45,
          ),
        ),
        actions: [
          TextButton(
            onPressed: () {
              Navigator.pop(ctx);
              c.showBriefing(true);
            },
            child: const Text('Play Now'),
          ),
          ElevatedButton(
            onPressed: () => Navigator.pop(ctx),
            style: ElevatedButton.styleFrom(
              backgroundColor: StudioColors.violet,
              foregroundColor: Colors.white,
            ),
            child: const Text('Done'),
          ),
        ],
      ),
    );
  }

  MissionObjectiveDraft _defaultObjective(String type) => switch (type) {
    'hold_zone' => MissionObjectiveDraft(
      type: 'hold_zone',
      label: 'Hold the strategic pass',
      seconds: 60,
    ),
    'survive' => MissionObjectiveDraft(
      type: 'survive',
      label: 'Survive until extraction',
      seconds: 90,
    ),
    'reach' => MissionObjectiveDraft(
      type: 'reach',
      label: 'Reach the extraction beacon',
      x: 0.5,
      y: 0.5,
    ),
    'escort' => MissionObjectiveDraft(
      type: 'escort',
      label: 'Escort the convoy to safety',
      x: 0.5,
      y: 0.5,
    ),
    'spend' => MissionObjectiveDraft(
      type: 'spend',
      label: 'Invest 300 gold in your army',
      gold: 300,
    ),
    _ => MissionObjectiveDraft(
      type: 'eliminate',
      label: 'Defeat all hostile forces',
      alliances: [1, 2],
    ),
  };

  Widget _input(
    String label,
    TextEditingController ctrl, {
    int maxLines = 1,
    ValueChanged<String>? onChanged,
  }) {
    return Padding(
      padding: const EdgeInsets.only(bottom: 6),
      child: TextField(
        controller: ctrl,
        maxLines: maxLines,
        onChanged: onChanged,
        style: const TextStyle(fontSize: 11, color: Colors.white),
        decoration: InputDecoration(
          labelText: label,
          labelStyle: const TextStyle(fontSize: 10, color: StudioColors.textMuted),
          isDense: true,
          filled: true,
          fillColor: StudioColors.surface,
          border: OutlineInputBorder(borderRadius: BorderRadius.circular(4)),
        ),
      ),
    );
  }
}

class _ModeBar extends StatelessWidget {
  const _ModeBar({required this.active, required this.onSelect});
  final int active;
  final ValueChanged<int> onSelect;

  static const _labels = ['MISSION & STORY', 'CAMPAIGN & RELEASE'];

  @override
  Widget build(BuildContext context) {
    return Container(
      height: 30,
      decoration: const BoxDecoration(
        color: Color(0xFF141418),
        border: Border(bottom: BorderSide(color: StudioColors.border)),
      ),
      child: Row(
        children: [
          for (var i = 0; i < _labels.length; i++)
            Expanded(
              child: InkWell(
                onTap: () => onSelect(i),
                child: Container(
                  alignment: Alignment.center,
                  color: active == i ? StudioColors.violetWash : Colors.transparent,
                  child: Text(
                    _labels[i],
                    style: TextStyle(
                      fontSize: 9.5,
                      fontWeight: FontWeight.bold,
                      color: active == i ? Colors.white : StudioColors.textMuted,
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

class _ObjectiveCard extends StatelessWidget {
  const _ObjectiveCard({
    required this.controller,
    required this.objective,
    this.onDelete,
  });

  final StudioController controller;
  final MissionObjectiveDraft objective;
  final VoidCallback? onDelete;

  @override
  Widget build(BuildContext context) {
    return Container(
      margin: const EdgeInsets.only(bottom: 6),
      padding: const EdgeInsets.all(8),
      decoration: BoxDecoration(
        color: StudioColors.surface,
        borderRadius: BorderRadius.circular(5),
        border: Border.all(color: StudioColors.border),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              Container(
                padding: const EdgeInsets.symmetric(horizontal: 5, vertical: 2),
                decoration: BoxDecoration(
                  color: StudioColors.violetWash,
                  borderRadius: BorderRadius.circular(3),
                ),
                child: Text(
                  objective.type.toUpperCase(),
                  style: const TextStyle(fontSize: 9, fontWeight: FontWeight.bold),
                ),
              ),
              const SizedBox(width: 6),
              Expanded(
                child: TextFormField(
                  key: ValueKey('obj_lbl_${objective.hashCode}'),
                  initialValue: objective.label,
                  style: const TextStyle(fontSize: 11),
                  decoration: const InputDecoration(
                    isDense: true,
                    border: InputBorder.none,
                    hintText: 'Objective label',
                  ),
                  onChanged: (v) => objective.label = v,
                ),
              ),
              if (onDelete != null)
                IconButton(
                  onPressed: onDelete,
                  icon: const Icon(Icons.close, size: 14),
                  color: StudioColors.crimson,
                  visualDensity: VisualDensity.compact,
                ),
            ],
          ),
          if (objective.type == 'hold_zone' || objective.type == 'survive')
            _numRow('Duration (s)', objective.seconds, (v) {
              controller.updateMissionDraft(() => objective.seconds = v.clamp(1, 3600));
            }),
          if (objective.type == 'hold_zone' || objective.type == 'reach')
            _numRow('Units required', objective.requiredCount.toDouble(), (v) {
              controller.updateMissionDraft(
                () => objective.requiredCount = v.round().clamp(1, 200),
              );
            }),
          if (objective.type == 'hold_zone')
            Row(
              children: [
                Expanded(
                  child: _numRow('x0', objective.x0, (v) {
                    controller.updateMissionDraft(() => objective.x0 = v.clamp(-1, 1));
                  }),
                ),
                const SizedBox(width: 4),
                Expanded(
                  child: _numRow('y0', objective.y0, (v) {
                    controller.updateMissionDraft(() => objective.y0 = v.clamp(-1, 1));
                  }),
                ),
                const SizedBox(width: 4),
                Expanded(
                  child: _numRow('x1', objective.x1, (v) {
                    controller.updateMissionDraft(() => objective.x1 = v.clamp(-1, 1));
                  }),
                ),
                const SizedBox(width: 4),
                Expanded(
                  child: _numRow('y1', objective.y1, (v) {
                    controller.updateMissionDraft(() => objective.y1 = v.clamp(-1, 1));
                  }),
                ),
              ],
            ),
          if (objective.type == 'reach' || objective.type == 'escort')
            Row(
              children: [
                Expanded(
                  child: _numRow('Target X', objective.x, (v) {
                    controller.updateMissionDraft(
                      () => objective.x = v.clamp(-0.98, 0.98),
                    );
                  }),
                ),
                const SizedBox(width: 6),
                Expanded(
                  child: _numRow('Target Y', objective.y, (v) {
                    controller.updateMissionDraft(
                      () => objective.y = v.clamp(-0.98, 0.98),
                    );
                  }),
                ),
              ],
            ),
          if (objective.type == 'spend')
            _numRow('Gold Target', objective.gold.toDouble(), (v) {
              controller.updateMissionDraft(
                () => objective.gold = v.round().clamp(1, 99999),
              );
            }),
        ],
      ),
    );
  }

  Widget _numRow(String label, double val, ValueChanged<double> onChanged) {
    return Padding(
      padding: const EdgeInsets.only(top: 4),
      child: TextFormField(
        initialValue: val.toStringAsFixed(val == val.roundToDouble() ? 0 : 2),
        style: const TextStyle(fontSize: 10.5),
        decoration: InputDecoration(
          labelText: label,
          labelStyle: const TextStyle(fontSize: 9.5, color: StudioColors.textMuted),
          isDense: true,
          contentPadding: const EdgeInsets.symmetric(horizontal: 6, vertical: 6),
          border: OutlineInputBorder(borderRadius: BorderRadius.circular(3)),
        ),
        onChanged: (s) {
          final parsed = double.tryParse(s);
          if (parsed != null) onChanged(parsed);
        },
      ),
    );
  }
}

class _TriggerCard extends StatelessWidget {
  const _TriggerCard({
    required this.controller,
    required this.trigger,
    required this.onDelete,
  });

  final StudioController controller;
  final MissionTriggerDraft trigger;
  final VoidCallback onDelete;

  @override
  Widget build(BuildContext context) {
    final isWave = trigger.action == 'spawn_wave';
    final defs = controller.unitDefinitions;
    final safeDef = defs.any((d) => d.id == trigger.defId)
        ? trigger.defId
        : (defs.isNotEmpty ? defs.first.id : trigger.defId);

    return Container(
      margin: const EdgeInsets.only(bottom: 6),
      padding: const EdgeInsets.all(8),
      decoration: BoxDecoration(
        color: StudioColors.surface,
        borderRadius: BorderRadius.circular(5),
        border: Border.all(
          color: isWave
              ? StudioColors.crimson.withValues(alpha: 0.5)
              : StudioColors.teal.withValues(alpha: 0.5),
        ),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              Icon(
                isWave ? Icons.waves : Icons.campaign,
                size: 13,
                color: isWave ? StudioColors.crimson : StudioColors.teal,
              ),
              const SizedBox(width: 5),
              Text(
                isWave ? 'WAVE' : 'STORY',
                style: TextStyle(
                  fontSize: 9.5,
                  fontWeight: FontWeight.bold,
                  color: isWave ? StudioColors.crimson : StudioColors.teal,
                ),
              ),
              const SizedBox(width: 8),
              SizedBox(
                width: 64,
                child: TextFormField(
                  initialValue: trigger.atSecond.toStringAsFixed(0),
                  style: const TextStyle(fontSize: 10.5),
                  decoration: const InputDecoration(
                    isDense: true,
                    suffixText: 's',
                    contentPadding: EdgeInsets.symmetric(horizontal: 4, vertical: 4),
                    border: OutlineInputBorder(),
                  ),
                  onChanged: (v) {
                    final parsed = double.tryParse(v);
                    if (parsed != null) trigger.atSecond = parsed.clamp(0, 3600);
                  },
                ),
              ),
              const Spacer(),
              IconButton(
                onPressed: onDelete,
                icon: const Icon(Icons.close, size: 14),
                color: StudioColors.crimson,
                visualDensity: VisualDensity.compact,
              ),
            ],
          ),
          const SizedBox(height: 5),
          if (!isWave)
            TextFormField(
              initialValue: trigger.text,
              maxLines: 2,
              style: const TextStyle(fontSize: 10.5),
              decoration: const InputDecoration(
                isDense: true,
                hintText: 'Story dialogue or tactical transmission...',
                border: OutlineInputBorder(),
              ),
              onChanged: (v) => trigger.text = v,
            )
          else ...[
            TextFormField(
              initialValue: trigger.label,
              style: const TextStyle(fontSize: 10.5),
              decoration: const InputDecoration(
                isDense: true,
                labelText: 'Announcement',
                border: OutlineInputBorder(),
              ),
              onChanged: (v) => trigger.label = v,
            ),
            const SizedBox(height: 5),
            if (defs.isNotEmpty)
              DropdownButtonFormField<String>(
                initialValue: safeDef,
                isDense: true,
                dropdownColor: StudioColors.surface,
                decoration: const InputDecoration(
                  isDense: true,
                  labelText: 'Unit Type',
                  border: OutlineInputBorder(),
                ),
                items: [
                  for (final d in defs)
                    DropdownMenuItem(
                      value: d.id,
                      child: Text(d.name, style: const TextStyle(fontSize: 10.5)),
                    ),
                ],
                onChanged: (v) {
                  if (v != null) controller.updateMissionDraft(() => trigger.defId = v);
                },
              ),
            const SizedBox(height: 5),
            Row(
              children: [
                Expanded(
                  child: TextFormField(
                    initialValue: '${trigger.count}',
                    style: const TextStyle(fontSize: 10.5),
                    decoration: const InputDecoration(
                      isDense: true,
                      labelText: 'Count',
                      border: OutlineInputBorder(),
                    ),
                    onChanged: (v) {
                      final n = int.tryParse(v);
                      if (n != null) trigger.count = n.clamp(1, 50);
                    },
                  ),
                ),
                const SizedBox(width: 4),
                Expanded(
                  child: TextFormField(
                    initialValue: trigger.x.toStringAsFixed(2),
                    style: const TextStyle(fontSize: 10.5),
                    decoration: const InputDecoration(
                      isDense: true,
                      labelText: 'X',
                      border: OutlineInputBorder(),
                    ),
                    onChanged: (v) {
                      final n = double.tryParse(v);
                      if (n != null) {
                        controller.updateMissionDraft(
                          () => trigger.x = n.clamp(-0.98, 0.98),
                        );
                      }
                    },
                  ),
                ),
                const SizedBox(width: 4),
                Expanded(
                  child: TextFormField(
                    initialValue: trigger.y.toStringAsFixed(2),
                    style: const TextStyle(fontSize: 10.5),
                    decoration: const InputDecoration(
                      isDense: true,
                      labelText: 'Y',
                      border: OutlineInputBorder(),
                    ),
                    onChanged: (v) {
                      final n = double.tryParse(v);
                      if (n != null) {
                        controller.updateMissionDraft(
                          () => trigger.y = n.clamp(-0.98, 0.98),
                        );
                      }
                    },
                  ),
                ),
              ],
            ),
          ],
        ],
      ),
    );
  }
}

class _ChapterCard extends StatelessWidget {
  const _ChapterCard({
    required this.index,
    required this.total,
    required this.mission,
    required this.onEdit,
    required this.onRemove,
    this.onMoveUp,
    this.onMoveDown,
  });

  final int index;
  final int total;
  final Map<String, dynamic> mission;
  final VoidCallback onEdit;
  final VoidCallback onRemove;
  final VoidCallback? onMoveUp;
  final VoidCallback? onMoveDown;

  @override
  Widget build(BuildContext context) {
    final name = mission['name'] as String? ?? 'Mission ${index + 1}';
    final id = mission['id'] as String? ?? '';
    return Container(
      margin: const EdgeInsets.only(bottom: 6),
      padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 6),
      decoration: BoxDecoration(
        color: StudioColors.surface,
        borderRadius: BorderRadius.circular(5),
        border: Border.all(color: StudioColors.border),
      ),
      child: Row(
        children: [
          CircleAvatar(
            radius: 10,
            backgroundColor: StudioColors.violetWash,
            child: Text(
              '${index + 1}',
              style: const TextStyle(fontSize: 10, color: Colors.white),
            ),
          ),
          const SizedBox(width: 8),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  name,
                  style: const TextStyle(fontSize: 11, fontWeight: FontWeight.bold),
                  overflow: TextOverflow.ellipsis,
                ),
                Text(
                  id,
                  style: const TextStyle(fontSize: 9.5, color: StudioColors.textMuted),
                ),
              ],
            ),
          ),
          if (onMoveUp != null)
            IconButton(
              onPressed: onMoveUp,
              icon: const Icon(Icons.arrow_upward, size: 13),
              visualDensity: VisualDensity.compact,
            ),
          if (onMoveDown != null)
            IconButton(
              onPressed: onMoveDown,
              icon: const Icon(Icons.arrow_downward, size: 13),
              visualDensity: VisualDensity.compact,
            ),
          IconButton(
            onPressed: onEdit,
            icon: const Icon(Icons.edit, size: 14),
            tooltip: 'Edit chapter in Studio',
            color: StudioColors.teal,
            visualDensity: VisualDensity.compact,
          ),
          IconButton(
            onPressed: onRemove,
            icon: const Icon(Icons.close, size: 14),
            tooltip: 'Remove from campaign',
            color: StudioColors.crimson,
            visualDensity: VisualDensity.compact,
          ),
        ],
      ),
    );
  }
}
