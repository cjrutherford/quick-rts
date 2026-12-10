import 'package:flutter/material.dart';

import '../../data/authoring_models.dart';
import '../../state/barks.dart';
import '../../state/studio_controller.dart';
import '../shared.dart';
import 'asset_library_tab.dart';

/// Unit Forge (Object & Faction Database) + Asset Library switcher.
///
/// Lets creators define brand-new custom heroes, units, and buildings, tune
/// balance stats live without recompiling Rust, and wire which structures train
/// which units.
class UnitForgeTab extends StatefulWidget {
  const UnitForgeTab({required this.controller, super.key});

  final StudioController controller;

  @override
  State<UnitForgeTab> createState() => _UnitForgeTabState();
}

class _UnitForgeTabState extends State<UnitForgeTab> {
  int _subTab = 0; // 0 = Unit Forge, 1 = Production Rules, 2 = Assets
  String? _editingId;

  StudioController get c => widget.controller;

  @override
  Widget build(BuildContext context) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        _SubTabBar(active: _subTab, onSelect: (i) => setState(() => _subTab = i)),
        Expanded(
          child: switch (_subTab) {
            0 => _buildUnitList(context),
            1 => _ProductionRulesEditor(controller: c),
            _ => AssetLibraryTab(controller: c),
          },
        ),
      ],
    );
  }

  Widget _buildUnitList(BuildContext context) {
    final defs = c.unitDefinitions;
    final selected = _editingId == null
        ? null
        : defs.where((u) => u.id == _editingId).firstOrNull;

    if (selected != null) {
      return _UnitEditorForm(
        controller: c,
        initial: selected,
        isNew: false,
        onDone: () => setState(() => _editingId = null),
      );
    }

    return ListView(
      padding: const EdgeInsets.all(12),
      children: [
        Row(
          children: [
            Expanded(
              child: ElevatedButton.icon(
                onPressed: () => _openCreateDialog(context),
                icon: const Icon(Icons.add, size: 15),
                label: const Text('New Custom Unit', style: TextStyle(fontSize: 11)),
                style: ElevatedButton.styleFrom(
                  backgroundColor: StudioColors.violet,
                  foregroundColor: Colors.white,
                  padding: const EdgeInsets.symmetric(vertical: 8),
                ),
              ),
            ),
            const SizedBox(width: 6),
            Tooltip(
              message: 'Restore default unit stats & production rules',
              child: IconButton(
                onPressed: c.resetContentToDefaults,
                icon: const Icon(Icons.restore, size: 16),
                color: StudioColors.textMuted,
              ),
            ),
          ],
        ),
        const SizedBox(height: 10),
        SectionHeader('Unit & Building Catalog (${defs.length})'),
        const SizedBox(height: 6),
        for (final def in defs)
          _UnitCatalogCard(
            def: def,
            onPlace: () => c.selectUnitToPlace(def.id),
            onEdit: () => setState(() => _editingId = def.id),
          ),
      ],
    );
  }

  Future<void> _openCreateDialog(BuildContext context) async {
    final customNumber = c.unitDefinitions.length + 1;
    final draft = UnitDefModel(
      id: 'custom_hero_$customNumber',
      name: 'Custom Hero $customNumber',
      kind: 'commander',
      faction: 'vanguard',
      role: 'hero',
      hp: 240,
      armor: 3,
      speed: 2.2,
      damage: 22,
      attackRange: 0.42,
      attackCooldown: 0.9,
      sight: 0.7,
      costGold: 200,
      costAether: 50,
      supply: 3,
      supplyProvided: 0,
      buildTime: 14,
      color: [0.95, 0.78, 0.2],
      radius: 0.06,
      immobile: false,
    );
    await showDialog<void>(
      context: context,
      builder: (ctx) => Dialog(
        backgroundColor: StudioColors.panel,
        child: SizedBox(
          width: 440,
          height: 560,
          child: _UnitEditorForm(
            controller: c,
            initial: draft,
            isNew: true,
            onDone: () => Navigator.of(ctx).pop(),
          ),
        ),
      ),
    );
  }
}

class _SubTabBar extends StatelessWidget {
  const _SubTabBar({required this.active, required this.onSelect});
  final int active;
  final ValueChanged<int> onSelect;

  static const _labels = ['UNIT FORGE', 'TECH / BUILD', 'ASSETS'];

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

class _UnitCatalogCard extends StatelessWidget {
  const _UnitCatalogCard({
    required this.def,
    required this.onPlace,
    required this.onEdit,
  });

  final UnitDefModel def;
  final VoidCallback onPlace;
  final VoidCallback onEdit;

  @override
  Widget build(BuildContext context) {
    final swatch = Color.fromARGB(
      255,
      (def.color[0] * 255).round().clamp(0, 255),
      (def.color[1] * 255).round().clamp(0, 255),
      (def.color[2] * 255).round().clamp(0, 255),
    );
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
          Container(
            width: 10,
            height: 10,
            decoration: BoxDecoration(
              color: swatch,
              shape: def.isStructure ? BoxShape.rectangle : BoxShape.circle,
            ),
          ),
          const SizedBox(width: 8),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  def.name,
                  style: const TextStyle(fontSize: 11.5, fontWeight: FontWeight.bold),
                  overflow: TextOverflow.ellipsis,
                ),
                Text(
                  '${def.faction} · HP ${def.hp.round()} · DMG ${def.damage.round()} · ${def.costGold}g',
                  style: const TextStyle(fontSize: 9.5, color: StudioColors.textMuted),
                ),
              ],
            ),
          ),
          IconButton(
            onPressed: onPlace,
            icon: const Icon(Icons.add_location_alt_outlined, size: 15),
            tooltip: 'Place on map',
            visualDensity: VisualDensity.compact,
            color: StudioColors.emerald,
          ),
          IconButton(
            onPressed: onEdit,
            icon: const Icon(Icons.tune, size: 15),
            tooltip: 'Edit unit stats',
            visualDensity: VisualDensity.compact,
            color: StudioColors.violetSoft,
          ),
        ],
      ),
    );
  }
}

class _UnitEditorForm extends StatefulWidget {
  const _UnitEditorForm({
    required this.controller,
    required this.initial,
    required this.isNew,
    required this.onDone,
  });

  final StudioController controller;
  final UnitDefModel initial;
  final bool isNew;
  final VoidCallback onDone;

  @override
  State<_UnitEditorForm> createState() => _UnitEditorFormState();
}

class _UnitEditorFormState extends State<_UnitEditorForm> {
  late final TextEditingController _id;
  late final TextEditingController _name;
  late final TextEditingController _hp;
  late final TextEditingController _armor;
  late final TextEditingController _speed;
  late final TextEditingController _damage;
  late final TextEditingController _range;
  late final TextEditingController _cooldown;
  late final TextEditingController _costGold;
  late final TextEditingController _costAether;
  late final TextEditingController _supply;
  late final TextEditingController _supplyProvided;
  late final TextEditingController _buildTime;

  /// One multiline field per order kind; one bark per line.
  late final Map<String, TextEditingController> _barks;

  late String _faction;
  late String _role;
  late String _kind;
  late bool _immobile;
  late double _r;
  late double _g;
  late double _b;
  String? _error;

  @override
  void initState() {
    super.initState();
    final u = widget.initial;
    _id = TextEditingController(text: u.id);
    _name = TextEditingController(text: u.name);
    _hp = TextEditingController(text: u.hp.toStringAsFixed(0));
    _armor = TextEditingController(text: u.armor.toStringAsFixed(1));
    _speed = TextEditingController(text: u.speed.toStringAsFixed(2));
    _damage = TextEditingController(text: u.damage.toStringAsFixed(1));
    _range = TextEditingController(text: u.attackRange.toStringAsFixed(2));
    _cooldown = TextEditingController(text: u.attackCooldown.toStringAsFixed(2));
    _costGold = TextEditingController(text: '${u.costGold}');
    _costAether = TextEditingController(text: '${u.costAether}');
    _supply = TextEditingController(text: '${u.supply}');
    _supplyProvided = TextEditingController(text: '${u.supplyProvided}');
    _buildTime = TextEditingController(text: u.buildTime.toStringAsFixed(1));
    _barks = {
      for (final kind in kBarkKinds)
        kind: TextEditingController(text: (u.barks[kind] ?? const []).join('\n')),
    };
    _faction = UnitDefModel.allFactions.contains(u.faction) ? u.faction : 'vanguard';
    _role = UnitDefModel.allRoles.contains(u.role) ? u.role : 'infantry';
    _kind = UnitDefModel.allKinds.contains(u.kind) ? u.kind : 'infantry';
    _immobile = u.immobile;
    _r = u.color[0].clamp(0.0, 1.0);
    _g = u.color[1].clamp(0.0, 1.0);
    _b = u.color[2].clamp(0.0, 1.0);
  }

  @override
  void dispose() {
    for (final ctrl in [
      _id,
      _name,
      _hp,
      _armor,
      _speed,
      _damage,
      _range,
      _cooldown,
      _costGold,
      _costAether,
      _supply,
      _supplyProvided,
      _buildTime,
    ]) {
      ctrl.dispose();
    }
    for (final ctrl in _barks.values) {
      ctrl.dispose();
    }
    super.dispose();
  }

  Future<void> _save() async {
    final sanitizedId = MissionDraft.sanitizeId(_id.text);
    final updated = widget.initial.copyWith(
      id: sanitizedId,
      name: _name.text.trim(),
      faction: _faction,
      role: _role,
      kind: _kind,
      hp: double.tryParse(_hp.text) ?? 100,
      armor: double.tryParse(_armor.text) ?? 0,
      speed: _immobile ? 0.0 : (double.tryParse(_speed.text) ?? 2.0),
      damage: double.tryParse(_damage.text) ?? 10,
      attackRange: double.tryParse(_range.text) ?? 0.35,
      attackCooldown: (double.tryParse(_cooldown.text) ?? 1.0).clamp(0.1, 10.0),
      costGold: int.tryParse(_costGold.text) ?? 0,
      costAether: int.tryParse(_costAether.text) ?? 0,
      supply: _immobile ? 0 : (int.tryParse(_supply.text) ?? 0),
      supplyProvided: _immobile ? (int.tryParse(_supplyProvided.text) ?? 0) : 0,
      buildTime: double.tryParse(_buildTime.text) ?? 8.0,
      color: [_r, _g, _b],
      radius: _immobile ? 0.14 : 0.055,
      immobile: _immobile,
      barks: {
        for (final e in _barks.entries)
          if (parseBarkLines(e.value.text).isNotEmpty)
            e.key: parseBarkLines(e.value.text),
      },
    );

    final err = await widget.controller.saveUnitDefinition(updated);
    if (!mounted) return;
    if (err != null) {
      setState(() => _error = err);
      return;
    }
    widget.onDone();
  }

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.all(12),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              IconButton(
                onPressed: widget.onDone,
                icon: const Icon(Icons.arrow_back, size: 16),
                visualDensity: VisualDensity.compact,
              ),
              Expanded(
                child: Text(
                  widget.isNew ? 'Create Custom Unit' : 'Edit ${widget.initial.name}',
                  style: const TextStyle(fontSize: 13, fontWeight: FontWeight.bold),
                ),
              ),
              if (!widget.isNew &&
                  widget.initial.id != 'gold_mine' &&
                  widget.initial.id != 'aether_rift')
                IconButton(
                  onPressed: () async {
                    final err = await widget.controller.deleteUnitDef(widget.initial.id);
                    if (!mounted) return;
                    if (err != null) {
                      setState(() => _error = err);
                    } else {
                      widget.onDone();
                    }
                  },
                  icon: const Icon(Icons.delete_outline, size: 16),
                  color: StudioColors.crimson,
                  tooltip: 'Delete unit definition',
                ),
            ],
          ),
          if (_error != null)
            Padding(
              padding: const EdgeInsets.only(bottom: 6),
              child: Text(
                _error!,
                style: const TextStyle(fontSize: 11, color: StudioColors.crimson),
              ),
            ),
          Expanded(
            child: ListView(
              children: [
                _field('Unit ID (snake_case)', _id, enabled: widget.isNew),
                _field('Display Name', _name),
                Row(
                  children: [
                    Expanded(
                      child: _dropdown(
                        'Faction',
                        _faction,
                        UnitDefModel.allFactions,
                        (v) => setState(() => _faction = v),
                      ),
                    ),
                    const SizedBox(width: 6),
                    Expanded(
                      child: _dropdown(
                        'Role',
                        _role,
                        UnitDefModel.allRoles,
                        (v) => setState(() {
                          _role = v;
                          _immobile = v == 'structure';
                        }),
                      ),
                    ),
                  ],
                ),
                _dropdown(
                  '3D Model / Silhouette',
                  _kind,
                  UnitDefModel.allKinds,
                  (v) => setState(() => _kind = v),
                ),
                CheckboxListTile(
                  value: _immobile,
                  onChanged: (v) => setState(() => _immobile = v ?? false),
                  title: const Text('Immobile Structure', style: TextStyle(fontSize: 11)),
                  dense: true,
                  contentPadding: EdgeInsets.zero,
                ),
                Row(
                  children: [
                    Expanded(child: _field('HP', _hp)),
                    const SizedBox(width: 6),
                    Expanded(child: _field('Armor', _armor)),
                    const SizedBox(width: 6),
                    Expanded(child: _field('Speed', _speed, enabled: !_immobile)),
                  ],
                ),
                Row(
                  children: [
                    Expanded(child: _field('Damage', _damage)),
                    const SizedBox(width: 6),
                    Expanded(child: _field('Range', _range)),
                    const SizedBox(width: 6),
                    Expanded(child: _field('Cooldown', _cooldown)),
                  ],
                ),
                Row(
                  children: [
                    Expanded(child: _field('Gold Cost', _costGold)),
                    const SizedBox(width: 6),
                    Expanded(child: _field('Aether Cost', _costAether)),
                  ],
                ),
                Row(
                  children: [
                    Expanded(child: _field('Supply Used', _supply, enabled: !_immobile)),
                    const SizedBox(width: 6),
                    Expanded(
                      child: _field('Supply Cap +', _supplyProvided, enabled: _immobile),
                    ),
                    const SizedBox(width: 6),
                    Expanded(child: _field('Build (s)', _buildTime)),
                  ],
                ),
                const SizedBox(height: 6),
                Row(
                  children: [
                    const Text('Tint:', style: TextStyle(fontSize: 11)),
                    const SizedBox(width: 8),
                    Container(
                      width: 24,
                      height: 16,
                      decoration: BoxDecoration(
                        color: Color.fromARGB(
                          255,
                          (_r * 255).round(),
                          (_g * 255).round(),
                          (_b * 255).round(),
                        ),
                        borderRadius: BorderRadius.circular(3),
                        border: Border.all(color: Colors.white24),
                      ),
                    ),
                  ],
                ),
                Slider(
                  value: _r,
                  activeColor: Colors.red,
                  onChanged: (v) => setState(() => _r = v),
                ),
                Slider(
                  value: _g,
                  activeColor: Colors.green,
                  onChanged: (v) => setState(() => _g = v),
                ),
                Slider(
                  value: _b,
                  activeColor: Colors.blue,
                  onChanged: (v) => setState(() => _b = v),
                ),
                if (!_immobile) ...[
                  const SizedBox(height: 8),
                  const Text(
                    'Barks (one line each; shown when ordered or selected)',
                    style: TextStyle(fontSize: 11, fontWeight: FontWeight.bold),
                  ),
                  const SizedBox(height: 6),
                  for (final kind in kBarkKinds) _barkField(kind),
                ],
              ],
            ),
          ),
          const SizedBox(height: 8),
          ElevatedButton.icon(
            onPressed: _save,
            icon: const Icon(Icons.check, size: 16),
            label: const Text('Save Unit Definition'),
            style: ElevatedButton.styleFrom(
              backgroundColor: StudioColors.emerald,
              foregroundColor: Colors.white,
            ),
          ),
        ],
      ),
    );
  }

  Widget _barkField(String kind) {
    return Padding(
      padding: const EdgeInsets.only(bottom: 6),
      child: TextField(
        key: ValueKey('bark-$kind'),
        controller: _barks[kind],
        minLines: 2,
        maxLines: 5,
        style: const TextStyle(fontSize: 11, color: Colors.white),
        decoration: InputDecoration(
          labelText: '${kind[0].toUpperCase()}${kind.substring(1)} barks',
          labelStyle: const TextStyle(fontSize: 10, color: StudioColors.textMuted),
          isDense: true,
          filled: true,
          fillColor: StudioColors.surface,
          border: OutlineInputBorder(borderRadius: BorderRadius.circular(4)),
        ),
      ),
    );
  }

  Widget _field(String label, TextEditingController ctrl, {bool enabled = true}) {
    return Padding(
      padding: const EdgeInsets.only(bottom: 6),
      child: TextField(
        controller: ctrl,
        enabled: enabled,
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

  Widget _dropdown(
    String label,
    String value,
    List<String> items,
    ValueChanged<String> onChanged,
  ) {
    return Padding(
      padding: const EdgeInsets.only(bottom: 6),
      child: InputDecorator(
        decoration: InputDecoration(
          labelText: label,
          labelStyle: const TextStyle(fontSize: 10, color: StudioColors.textMuted),
          isDense: true,
          filled: true,
          fillColor: StudioColors.surface,
          contentPadding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
          border: OutlineInputBorder(borderRadius: BorderRadius.circular(4)),
        ),
        child: DropdownButtonHideUnderline(
          child: DropdownButton<String>(
            value: value,
            isDense: true,
            isExpanded: true,
            dropdownColor: StudioColors.surface,
            style: const TextStyle(fontSize: 11, color: Colors.white),
            items: [
              for (final item in items) DropdownMenuItem(value: item, child: Text(item)),
            ],
            onChanged: (v) {
              if (v != null) onChanged(v);
            },
          ),
        ),
      ),
    );
  }
}

class _ProductionRulesEditor extends StatefulWidget {
  const _ProductionRulesEditor({required this.controller});
  final StudioController controller;

  @override
  State<_ProductionRulesEditor> createState() => _ProductionRulesEditorState();
}

class _ProductionRulesEditorState extends State<_ProductionRulesEditor> {
  String? _buildingId;
  String? _unitId;

  @override
  Widget build(BuildContext context) {
    final c = widget.controller;
    final buildings = c.unitDefinitions
        .where((u) => u.isStructure && !u.isResource)
        .toList();
    final units = c.unitDefinitions.where((u) => !u.isStructure).toList();
    final selBuilding = buildings.any((b) => b.id == _buildingId)
        ? _buildingId
        : (buildings.isNotEmpty ? buildings.first.id : null);
    final selUnit = units.any((u) => u.id == _unitId)
        ? _unitId
        : (units.isNotEmpty ? units.first.id : null);

    return ListView(
      padding: const EdgeInsets.all(12),
      children: [
        const SectionHeader('Add Training Link'),
        const SizedBox(height: 6),
        if (selBuilding != null && selUnit != null) ...[
          DropdownButtonFormField<String>(
            initialValue: selBuilding,
            isDense: true,
            dropdownColor: StudioColors.surface,
            decoration: const InputDecoration(
              labelText: 'Building',
              isDense: true,
              filled: true,
              fillColor: StudioColors.surface,
            ),
            items: [
              for (final b in buildings)
                DropdownMenuItem(
                  value: b.id,
                  child: Text(b.name, style: const TextStyle(fontSize: 11)),
                ),
            ],
            onChanged: (v) => setState(() => _buildingId = v),
          ),
          const SizedBox(height: 6),
          DropdownButtonFormField<String>(
            initialValue: selUnit,
            isDense: true,
            dropdownColor: StudioColors.surface,
            decoration: const InputDecoration(
              labelText: 'Trains Unit',
              isDense: true,
              filled: true,
              fillColor: StudioColors.surface,
            ),
            items: [
              for (final u in units)
                DropdownMenuItem(
                  value: u.id,
                  child: Text(u.name, style: const TextStyle(fontSize: 11)),
                ),
            ],
            onChanged: (v) => setState(() => _unitId = v),
          ),
          const SizedBox(height: 8),
          ElevatedButton.icon(
            onPressed: () {
              final exists = c.productionRules.any(
                (r) => r.building == selBuilding && r.produces == selUnit,
              );
              if (exists) return;
              c.saveProductionRules([
                ...c.productionRules,
                ProductionRuleModel(building: selBuilding, produces: selUnit),
              ]);
            },
            icon: const Icon(Icons.link, size: 15),
            label: const Text('Add Production Rule', style: TextStyle(fontSize: 11)),
            style: ElevatedButton.styleFrom(
              backgroundColor: StudioColors.violet,
              foregroundColor: Colors.white,
            ),
          ),
        ],
        const SizedBox(height: 14),
        SectionHeader('Active Rules (${c.productionRules.length})'),
        const SizedBox(height: 6),
        for (var i = 0; i < c.productionRules.length; i++)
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
                  child: Text(
                    '${c.unitDefById(c.productionRules[i].building)?.name ?? c.productionRules[i].building} '
                    '→ ${c.unitDefById(c.productionRules[i].produces)?.name ?? c.productionRules[i].produces}',
                    style: const TextStyle(fontSize: 10.5),
                  ),
                ),
                IconButton(
                  onPressed: () {
                    final next = [...c.productionRules]..removeAt(i);
                    c.saveProductionRules(next);
                  },
                  icon: const Icon(Icons.close, size: 14),
                  color: StudioColors.crimson,
                  visualDensity: VisualDensity.compact,
                ),
              ],
            ),
          ),
      ],
    );
  }
}
