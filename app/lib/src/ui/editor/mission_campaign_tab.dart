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

  late MissionDraft _syncedDraft;
  String? _statusError;
  bool _copying = false;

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
    _syncedDraft = d;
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
    if (!identical(c.missionDraft, _syncedDraft)) {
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
    final editing = c.campaignDraft.missions.any((m) => m['id'] == draft.id);
    return ListView(
      key: ObjectKey(draft),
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
                label: Text(
                  editing ? 'Update chapter' : 'Add to Campaign',
                  style: const TextStyle(fontSize: 10.5),
                ),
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
        OutlinedButton.icon(
          icon: const Icon(Icons.library_books_outlined, size: 16),
          label: const Text('Remix existing mission'),
          onPressed: () async {
            await c.refreshCampaign();
            if (!context.mounted) return;
            final index = await showDialog<int>(
              context: context,
              builder: (dialog) => SimpleDialog(
                title: Text(c.activeCampaignMeta.title),
                children: [
                  for (final m in c.campaignMissions)
                    SimpleDialogOption(
                      onPressed: () => Navigator.pop(dialog, m.index),
                      child: ListTile(
                        contentPadding: EdgeInsets.zero,
                        title: Text(m.name),
                        subtitle: Text(m.summary),
                      ),
                    ),
                ],
              ),
            );
            if (index == null || !mounted) return;
            final error = await c.remixCatalogueMission(index);
            if (!mounted) return;
            setState(() {
              _statusError = error;
              if (error == null) _pullDraftIntoControllers();
            });
          },
        ),
        const SizedBox(height: 8),
        if (draft.objectives.any(
          (o) => (o.operation['veteran'] as String? ?? '').isNotEmpty,
        ))
          SwitchListTile(
            title: const Text('Playtest with returning crews'),
            value: c.previewVeterans,
            onChanged: (value) => c.updateMissionDraft(() => c.previewVeterans = value),
          ),
        const SectionHeader('Story & Chapter Briefing'),
        const SizedBox(height: 6),
        _input(
          'Mission ID',
          _missionId,
          onChanged: (_) => setState(_commitMissionTextFields),
        ),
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
        Text('Battlefield scale  ${draft.fieldScale.toStringAsFixed(2)}×'),
        Slider(
          min: 1,
          max: 6,
          divisions: 100,
          value: draft.fieldScale.clamp(1, 6),
          onChanged: (value) => c.updateMissionDraft(() => draft.fieldScale = value),
        ),
        _WorldEditor(c, draft.world),
        _input(
          'Briefing • blank line before field orders',
          _missionBriefing,
          maxLines: 4,
          onChanged: (_) => _commitMissionTextFields(),
        ),
        TextFormField(
          key: ObjectKey(draft.world),
          initialValue: draft.world['recon'] as String? ?? '',
          maxLines: 3,
          style: const TextStyle(fontSize: 11),
          decoration: const InputDecoration(
            labelText: 'Recon • field notes',
            hintText: 'Routes, resources or a tactical tip',
            isDense: true,
            border: OutlineInputBorder(),
          ),
          onChanged: (v) => draft.world['recon'] = v.trim(),
        ),
        const SizedBox(height: 8),
        TextFormField(
          key: ObjectKey(draft),
          initialValue: draft.debriefing,
          maxLines: 3,
          style: const TextStyle(fontSize: 11),
          decoration: const InputDecoration(
            labelText: 'Victory dispatch',
            isDense: true,
            border: OutlineInputBorder(),
          ),
          onChanged: (v) => draft.debriefing = v,
        ),
        const SizedBox(height: 8),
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
        if (c.campaignDraft.missions.isNotEmpty || draft.requires.isNotEmpty) ...[
          const SizedBox(height: 6),
          const Text(
            'Complete these chapters first',
            style: TextStyle(fontSize: 10, color: StudioColors.textMuted),
          ),
          const SizedBox(height: 4),
          Wrap(
            spacing: 4,
            runSpacing: 4,
            children: [
              for (final id in draft.requires)
                if (!c.campaignDraft.missions.any((m) => m['id'] == id))
                  InputChip(
                    label: Text('Missing chapter • $id', overflow: TextOverflow.ellipsis),
                    deleteButtonTooltipMessage: 'Remove prerequisite',
                    onDeleted: () =>
                        c.updateMissionDraft(() => draft.requires.remove(id)),
                  ),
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
                          if (!draft.requires.contains(id)) {
                            draft.requires.add(id);
                          }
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
                  final added = _defaultObjective(type);
                  final base = added.label;
                  var number = 2;
                  while (draft.objectives.any((o) => o.label == added.label)) {
                    added.label = '$base ${number++}';
                  }
                  draft.objectives.add(added);
                  if (type == 'escort') draft.escortEnabled = true;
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
            key: ObjectKey(draft.objectives[i]),
            controller: c,
            objective: draft.objectives[i],
            onDelete: draft.objectives.length > 1
                ? () => c.updateMissionDraft(() {
                    final removed = draft.objectives.removeAt(i);
                    draft.world['stakes']?.remove(removed.label);
                    draft.world['reactions']?.remove(removed.label);
                    if (removed.type == 'escort' &&
                        !draft.objectives.any((o) => o.type == 'escort')) {
                      draft.escortEnabled = false;
                    }
                    for (final o in draft.objectives) {
                      if (o.after == removed.label) o.after = '';
                    }
                  })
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
                        groups: [WaveGroup(x: 0.65, y: 0.65, count: 5)],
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
            key: ObjectKey(draft.triggers[i]),
            controller: c,
            trigger: draft.triggers[i],
            onDelete: () => c.updateMissionDraft(() => draft.triggers.removeAt(i)),
          ),
        const SizedBox(height: 12),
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
        if (camp.missions.isEmpty) ...[
          OutlinedButton.icon(
            onPressed: _copying
                ? null
                : () async {
                    setState(() => _copying = true);
                    try {
                      final error = await c.copyCampaignChapters();
                      if (mounted) setState(() => _statusError = error);
                    } finally {
                      if (mounted) setState(() => _copying = false);
                    }
                  },
            icon: const Icon(Icons.library_add_outlined, size: 16),
            label: Text(
              _copying
                  ? 'Copying…'
                  : 'Copy ${c.activeCampaignMeta.missionCount} chapters from ${c.activeCampaignMeta.title}',
            ),
          ),
          const SizedBox(height: 6),
          const Text(
            'Or design your map and story in the Mission tab, '
            'then click "Add to Campaign".',
            style: TextStyle(fontSize: 11, color: StudioColors.textMuted),
          ),
        ] else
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
    super.key,
    required this.controller,
    required this.objective,
    this.onDelete,
  });

  final StudioController controller;
  final MissionObjectiveDraft objective;
  final VoidCallback? onDelete;

  /// One line of story kept in `world[key]`, by objective label.
  Widget _storyLine(String key, {required String label, required String hint}) {
    final world = controller.missionDraft.world;
    return TextFormField(
      key: ValueKey('${key}_${objective.hashCode}'),
      initialValue: world[key]?[objective.label] as String? ?? '',
      minLines: 1,
      maxLines: 3,
      style: const TextStyle(fontSize: 12),
      decoration: InputDecoration(labelText: label, hintText: hint),
      onChanged: (v) => controller.updateMissionDraft(() {
        final lines =
            controller.missionDraft.world.putIfAbsent(key, () => <String, dynamic>{})
                as Map;
        if (v.trim().isEmpty) {
          lines.remove(objective.label);
        } else {
          lines[objective.label] = v.trim();
        }
      }),
    );
  }

  @override
  Widget build(BuildContext context) {
    final draft = controller.missionDraft;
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
                  initialValue: objective.pendingLabel ?? objective.label,
                  style: const TextStyle(fontSize: 11),
                  decoration: InputDecoration(
                    isDense: true,
                    border: InputBorder.none,
                    hintText: 'Objective label',
                    errorText: objective.labelError,
                  ),
                  onChanged: (v) => controller.updateMissionDraft(
                    () => draft.renameObjective(objective, v),
                  ),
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
          _storyLine(
            'stakes',
            label: 'Why this order matters',
            hint: 'Who is counting on us?',
          ),
          _storyLine(
            'reactions',
            label: 'Who speaks when it is done',
            hint: '[Scout Lyric] They made it across.',
          ),
          if (objective.type == 'hold_zone' || objective.type == 'survive')
            _numRow('Duration (s)', objective.seconds, (v) {
              controller.updateMissionDraft(() => objective.seconds = v.clamp(1, 3600));
            }),
          if (objective.type == 'hold_zone' ||
              objective.type == 'reach' ||
              objective.type == 'escort')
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
          if (objective.type == 'reach' || objective.type == 'escort')
            _numRow(
              'Capture time (s, 0 for instant)',
              objective.captureSeconds ?? 0,
              (v) => objective.captureSeconds = v.clamp(0, 3600),
            ),
          if (const {'reach', 'hold_zone', 'escort'}.contains(objective.type))
            DropdownButtonFormField<String>(
              decoration: const InputDecoration(labelText: 'Battlefield landmark'),
              initialValue: objective.landmark,
              isExpanded: true,
              items: [
                const DropdownMenuItem(value: '', child: Text('None')),
                for (final site in {
                  objective.landmark,
                  'archive',
                  'armor',
                  'artillery',
                  'banner',
                  'barricade',
                  'basin',
                  'battery',
                  'beacon',
                  'breach',
                  'bridge',
                  'bridgehead',
                  'clinic',
                  'coupler',
                  'crown',
                  'dock',
                  'farm',
                  'gate',
                  'generator',
                  'landing',
                  'lift',
                  'lighthouse',
                  'nexus',
                  'outpost',
                  'patrol',
                  'pilots',
                  'pool',
                  'pylons',
                  'rail',
                  'reactor',
                  'receiver',
                  'reeds',
                  'relay',
                  'road',
                  'signals',
                  'station',
                  'throne',
                  'truck',
                  'tunnel',
                }..remove(''))
                  DropdownMenuItem(
                    value: site,
                    child: Text(site[0].toUpperCase() + site.substring(1)),
                  ),
              ],
              onChanged: (v) =>
                  controller.updateMissionDraft(() => objective.landmark = v ?? ''),
            ),
          if (objective.type == 'reach')
            _OperationEditor(controller: controller, objective: objective),
          if (objective.type == 'escort') ...[
            _definitionField(
              controller,
              'Required escort unit',
              objective.escortDef,
              (v) => objective.escortDef = v,
            ),
            _definitionField(
              controller,
              'Convoy stats',
              draft.escortDefId,
              (v) => draft.escortDefId = v,
            ),
            TextFormField(
              initialValue: draft.escortLabel,
              decoration: const InputDecoration(labelText: 'Convoy name'),
              onChanged: (v) => draft.escortLabel = v,
            ),
            _numRow(
              'Convoy start X',
              draft.escortX,
              (v) => draft.escortX = v.clamp(-1, 1),
            ),
            _numRow(
              'Convoy start Y',
              draft.escortY,
              (v) => draft.escortY = v.clamp(-1, 1),
            ),
            _numRow(
              'Speed multiplier (0.1–1)',
              draft.escortSpeed,
              (v) => draft.escortSpeed = v.clamp(0.1, 1),
            ),
          ],
          if (objective.type == 'survive' || objective.type == 'reach')
            DropdownButtonFormField<String>(
              key: ValueKey(objective.after),
              isExpanded: true,
              initialValue: objective.after,
              decoration: const InputDecoration(labelText: 'Start timer after'),
              items: [
                const DropdownMenuItem(value: '', child: Text('Mission start')),
                for (final label in {
                  objective.after,
                  for (final o in draft.objectives)
                    if (o != objective) o.label,
                }..remove(''))
                  DropdownMenuItem(
                    value: label,
                    child: Text(label, overflow: TextOverflow.ellipsis),
                  ),
              ],
              onChanged: (v) =>
                  controller.updateMissionDraft(() => objective.after = v ?? ''),
            ),
          if (objective.type == 'eliminate')
            Wrap(
              spacing: 6,
              children: [
                for (final entry in const {1: 'Swarm', 2: 'Obsidian'}.entries)
                  FilterChip(
                    label: Text(entry.value),
                    selected: objective.alliances.contains(entry.key),
                    onSelected: (selected) => controller.updateMissionDraft(() {
                      final targets = objective.alliances.toSet();
                      selected ? targets.add(entry.key) : targets.remove(entry.key);
                      if (targets.isNotEmpty) {
                        objective.alliances = targets.toList()..sort();
                      }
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
        if (parsed != null && parsed.isFinite) onChanged(parsed);
      },
    ),
  );
}

/// Configure the conditions and one-time effects of a location in the same
/// objective card used for both new missions and catalogue remixes.
class _OperationEditor extends StatelessWidget {
  const _OperationEditor({required this.controller, required this.objective});

  final StudioController controller;
  final MissionObjectiveDraft objective;

  @override
  Widget build(BuildContext context) {
    final data = objective.operation;
    void set(String key, Object? value) {
      controller.updateMissionDraft(() {
        if (value == null || value == '' || value == false) {
          data.remove(key);
        } else {
          data[key] = value;
        }
      });
    }

    Widget toggle(String key, String label) => FilterChip(
      label: Text(label),
      selected: data[key] == true,
      onSelected: (value) => set(key, value),
    );

    Widget text(String key, String label) => TextFormField(
      initialValue: data[key] as String? ?? '',
      decoration: InputDecoration(labelText: label, isDense: true),
      onChanged: (s) => set(key, s.trim()),
    );

    Widget unit(String key, String label) => _definitionField(
      controller,
      '$label (optional)',
      data[key] as String? ?? '',
      (id) {
        set(key, id);
        if (key == 'raid') set('interval', id.isEmpty ? null : 35);
        if (key == 'squad') set('count', id.isEmpty ? null : 2);
      },
    );

    final destination = data['evacuation'] as List?;
    return ExpansionTile(
      tilePadding: EdgeInsets.zero,
      title: const Text('Conditions & rewards', style: TextStyle(fontSize: 12)),
      subtitle: data.isEmpty
          ? null
          : Text(
              [
                if (data['optional'] == true) 'Optional',
                if (data['worker'] == true) 'Harvester',
                if (data['passage'] == true) 'Open route',
                if (data['raid']?.toString().isNotEmpty == true) 'Raids',
                if (data['award']?.toString().isNotEmpty == true) 'Campaign reward',
              ].join(' · '),
              style: const TextStyle(fontSize: 10),
            ),
      children: [
        Wrap(
          spacing: 4,
          children: [
            toggle('optional', 'Optional'),
            toggle('worker', 'Harvester only'),
            toggle('passage', 'Open route'),
            FilterChip(
              label: const Text('Evacuate'),
              selected: destination != null,
              onSelected: (v) => set('evacuation', v ? [0.0, 0.0] : null),
            ),
          ],
        ),
        if (destination != null)
          for (var i = 0; i < 2; i++)
            _numRow(
              'Evacuation destination ${i == 0 ? 'X' : 'Y'}',
              (destination[i] as num).toDouble(),
              (value) => destination[i] = value.clamp(-.98, .98),
            ),
        if (data['passage'] == true)
          const Text('Clears water and obstacles within 0.22 of the target.'),
        unit('destroy', 'Destroy target'),
        if (data['destroy']?.toString().isNotEmpty == true)
          const Text(
            'Replaces arrival. Targets nearby buildings or all mobile units of this type.',
          ),
        unit('raid', 'Send raiders until complete'),
        if (data['raid']?.toString().isNotEmpty == true)
          _numRow(
            'Raid interval (seconds)',
            (data['interval'] as num).toDouble(),
            (v) => set('interval', v.round().clamp(10, 900)),
          ),
        const Divider(),
        _numRow(
          'Gold on completion',
          (data['gold'] as num? ?? 0).toDouble(),
          (v) => set('gold', v.round().clamp(0, 99999)),
        ),
        unit('squad', 'Spawn on completion'),
        if (data['squad']?.toString().isNotEmpty == true)
          _numRow(
            'Squad size',
            (data['count'] as num? ?? 1).toDouble(),
            (v) => set('count', v.round().clamp(1, 24)),
          ),
        text('radio', 'Radio on completion'),
        const Divider(),
        text('award', 'Campaign flag earned on victory'),
        text('veteran', 'Returning crew flag from earlier chapter'),
        unit('veteran_unit', 'Returning crew'),
        text('veteran_radio', 'Returning crew radio'),
      ],
    );
  }
}

class _TriggerCard extends StatelessWidget {
  const _TriggerCard({
    super.key,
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
                    if (parsed != null) {
                      controller.updateMissionDraft(
                        () => trigger.atSecond = parsed.clamp(0, 3600),
                      );
                    }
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
              onChanged: (v) => controller.updateMissionDraft(() => trigger.label = v),
            ),
            const SizedBox(height: 5),
            for (final group in trigger.groups)
              Column(
                key: ObjectKey(group),
                children: [
                  Row(
                    children: [
                      Expanded(
                        child: _definitionField(
                          controller,
                          'Unit type',
                          group.defId,
                          (v) => group.defId = v,
                        ),
                      ),
                      if (trigger.groups.length > 1)
                        IconButton(
                          tooltip: 'Remove group',
                          icon: const Icon(Icons.remove_circle_outline, size: 16),
                          onPressed: () => controller.updateMissionDraft(
                            () => trigger.groups.remove(group),
                          ),
                        ),
                    ],
                  ),
                  Row(
                    children: [
                      Expanded(
                        child: _numRow(
                          'Count',
                          group.count.toDouble(),
                          (v) => group.count = v.round().clamp(1, 200),
                        ),
                      ),
                      Expanded(
                        child: _numRow(
                          'Spread',
                          group.spread,
                          (v) => group.spread = v.clamp(0, 2),
                        ),
                      ),
                      Expanded(
                        child: _numRow(
                          'X',
                          group.x,
                          (v) => controller.updateMissionDraft(
                            () => group.x = v.clamp(-1, 1),
                          ),
                        ),
                      ),
                      Expanded(
                        child: _numRow(
                          'Y',
                          group.y,
                          (v) => controller.updateMissionDraft(
                            () => group.y = v.clamp(-1, 1),
                          ),
                        ),
                      ),
                    ],
                  ),
                ],
              ),
            TextButton.icon(
              onPressed: () =>
                  controller.updateMissionDraft(() => trigger.groups.add(WaveGroup())),
              icon: const Icon(Icons.add, size: 14),
              label: const Text('Add group to wave'),
            ),
          ],
        ],
      ),
    );
  }
}

Widget _definitionField(
  StudioController controller,
  String label,
  String id,
  ValueChanged<String> change,
) {
  final names = {
    if (id.isNotEmpty) id: id,
    if (id.isEmpty || label.endsWith('(optional)')) '': 'None',
    for (final d in controller.unitDefinitions) d.id: d.name,
  };
  return DropdownButtonFormField<String>(
    initialValue: id,
    isExpanded: true,
    decoration: InputDecoration(labelText: label, isDense: true),
    items: [
      for (final d in names.entries)
        DropdownMenuItem(
          value: d.key,
          child: Text(
            d.value,
            overflow: TextOverflow.ellipsis,
            style: const TextStyle(fontSize: 11),
          ),
        ),
    ],
    onChanged: (v) {
      if (v != null) controller.updateMissionDraft(() => change(v));
    },
  );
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
    final objectives = (mission['objectives'] as List?)?.length ?? 0;
    final events = (mission['triggers'] as List?)?.length ?? 0;
    return Container(
      margin: const EdgeInsets.only(bottom: 6),
      padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 6),
      decoration: BoxDecoration(
        color: StudioColors.surface,
        borderRadius: BorderRadius.circular(5),
        border: Border.all(color: StudioColors.border),
      ),
      child: Column(
        children: [
          ListTile(
            dense: true,
            contentPadding: EdgeInsets.zero,
            onTap: onEdit,
            leading: CircleAvatar(
              radius: 13,
              backgroundColor: StudioColors.violetWash,
              child: Text(
                '${index + 1}',
                style: const TextStyle(fontSize: 12, color: Colors.white),
              ),
            ),
            title: Text(
              name.replaceFirst(RegExp(r'^Mission \d+:\s*'), ''),
              style: const TextStyle(fontSize: 13, fontWeight: FontWeight.bold),
            ),
            subtitle: Text(
              '$objectives objectives  •  $events events',
              style: const TextStyle(fontSize: 10),
            ),
            trailing: const Icon(Icons.edit_outlined, color: StudioColors.teal, size: 17),
          ),
          Row(
            children: [
              IconButton(
                tooltip: 'Move chapter up',
                onPressed: onMoveUp,
                icon: const Icon(Icons.arrow_upward, size: 16),
                visualDensity: VisualDensity.compact,
              ),
              IconButton(
                tooltip: 'Move chapter down',
                onPressed: onMoveDown,
                icon: const Icon(Icons.arrow_downward, size: 16),
                visualDensity: VisualDensity.compact,
              ),
              Text('${index + 1} / $total', style: const TextStyle(fontSize: 11)),
              const Spacer(),
              IconButton(
                tooltip: 'Remove from campaign',
                onPressed: onRemove,
                icon: const Icon(Icons.delete_outline, size: 16),
                color: StudioColors.crimson,
                visualDensity: VisualDensity.compact,
              ),
            ],
          ),
        ],
      ),
    );
  }
}

class _WorldEditor extends StatelessWidget {
  const _WorldEditor(this.controller, this.world);
  final StudioController controller;
  final Map<String, dynamic> world;
  void change(VoidCallback fn) => controller.updateMissionDraft(fn);
  Widget point(String name, List p) => Column(
    crossAxisAlignment: CrossAxisAlignment.start,
    children: [
      Text(name, style: const TextStyle(fontWeight: FontWeight.w600)),
      for (var axis = 0; axis < 2; axis++)
        Row(
          children: [
            Text('${axis == 0 ? "X" : "Y"} ${(p[axis] as num).toStringAsFixed(2)}'),
            Expanded(
              child: Slider(
                min: -1,
                max: 1,
                divisions: 200,
                value: (p[axis] as num).toDouble(),
                onChanged: (v) => change(() => p[axis] = v),
              ),
            ),
          ],
        ),
    ],
  );
  @override
  Widget build(BuildContext context) {
    final bases = world['bases'] as List? ?? [];
    final paths = world['features'] as List? ?? [];
    final side = (world['size'] as int?) ?? 0;
    return ExpansionTile(
      tilePadding: EdgeInsets.zero,
      title: const Text('Terrain & opponents'),
      subtitle: Text(
        '${side == 0 ? 96 : side} cells per side · ${bases.length} camps · ${paths.length} features',
      ),
      children: [
        DropdownButtonFormField<int>(
          decoration: const InputDecoration(labelText: 'Grid resolution'),
          initialValue: side == 0 ? 96 : side,
          items: [
            for (final n in {96, 128, 192, 256, 320, 384, 512, if (side > 0) side})
              DropdownMenuItem(value: n, child: Text('$n × $n')),
          ],
          onChanged: (v) => change(() => world['size'] = v),
        ),
        const Text(
          'Set patrol points in travel order. Each camp trains from gold its prospectors deliver.',
        ),
        for (final b in bases)
          ExpansionTile(
            key: ObjectKey(b),
            title: Text(
              'Camp ${bases.indexOf(b) + 1} · ${b["alliance"] == 1 ? "Swarm" : "Obsidian"}',
            ),
            children: [
              SwitchListTile(
                title: const Text('Obsidian Order'),
                value: b['alliance'] == 2,
                onChanged: (v) => change(() => b['alliance'] = v ? 2 : 1),
              ),
              point('Depot', b['home']),
              point('Gold seam', b['mine']),
              Text('Patrol training every ${b["interval"]}s'),
              Slider(
                min: 12,
                max: 120,
                divisions: 108,
                value: (b['interval'] as num).toDouble().clamp(12, 120),
                onChanged: (v) => change(() => b['interval'] = v.round()),
              ),
              SwitchListTile(
                title: const Text('Fund an expansion'),
                value: b['expansion'] != null,
                onChanged: (v) => change(() => b['expansion'] = v ? [0.4, 0.4] : null),
              ),
              if (b['expansion'] != null) point('Outpost', b['expansion']),
              for (final p in b['patrol'])
                Row(
                  children: [
                    Expanded(child: point('Stop ${b["patrol"].indexOf(p) + 1}', p)),
                    IconButton(
                      icon: const Icon(Icons.remove_circle_outline),
                      onPressed: () => change(() => b['patrol'].remove(p)),
                    ),
                  ],
                ),
              TextButton(
                onPressed: b['patrol'].length >= 32
                    ? null
                    : () => change(() => b['patrol'].add([0.0, 0.0])),
                child: const Text('Append patrol stop'),
              ),
              TextButton(
                onPressed: () => change(() => bases.remove(b)),
                child: const Text('Remove camp'),
              ),
            ],
          ),
        TextButton.icon(
          icon: const Icon(Icons.add),
          label: const Text('Add enemy camp'),
          onPressed: bases.length >= 12
              ? null
              : () => change(() {
                  world['bases'] = bases;
                  bases.add({
                    'home': [0.65, 0.65],
                    'mine': [0.85, 0.65],
                    'alliance': 1,
                    'interval': 30,
                    'patrol': <dynamic>[
                      [0.0, 0.0],
                    ],
                  });
                }),
        ),
        const Text('Features apply in order. Place crossings after rivers or ridges.'),
        for (final f in paths)
          ExpansionTile(
            key: ObjectKey(f),
            title: Text('${paths.indexOf(f) + 1} · ${f["kind"]}'),
            children: [
              DropdownButton<String>(
                value: f['kind'],
                items: [
                  for (final k in [
                    'road',
                    'river',
                    'ridge',
                    'bridge',
                    'ford',
                    'ramp',
                    'forest',
                    'ruins',
                  ])
                    DropdownMenuItem(value: k, child: Text(k)),
                ],
                onChanged: (v) => change(() => f['kind'] = v),
              ),
              point('Start', f['a']),
              point('End', f['b']),
              if (!['forest', 'ruins'].contains(f['kind'])) ...[
                Text('Radius ${(f["width"] as num).toStringAsFixed(3)}'),
                Slider(
                  min: 0.003,
                  max: 0.25,
                  value: (f['width'] as num).toDouble(),
                  onChanged: (v) => change(() => f['width'] = v),
                ),
              ],
              TextButton(
                onPressed: () => change(() => paths.remove(f)),
                child: const Text('Remove feature'),
              ),
            ],
          ),
        TextButton.icon(
          icon: const Icon(Icons.add_road),
          label: const Text('Add terrain feature'),
          onPressed: paths.length >= 256
              ? null
              : () => change(() {
                  world['features'] = paths;
                  paths.add({
                    'kind': 'road',
                    'a': [-0.4, 0.0],
                    'b': [0.4, 0.0],
                    'width': 0.04,
                  });
                }),
        ),
      ],
    );
  }
}
