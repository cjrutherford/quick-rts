import 'dart:io' show File;

import 'package:flutter/foundation.dart' show kIsWeb;
import 'package:flutter/material.dart';

import '../../rust/bridge.dart/api.dart';
import '../../state/studio_controller.dart';
import '../shared.dart';
import 'production_panel.dart';

/// Properties inspector for the current selection.
///
/// Note the speed slider spans 0.5..6.0 while immobile units (towers, mines,
/// rifts) have speed 0.0. The previous code fed that straight into `Slider`,
/// whose constructor asserts the value is within range — so selecting a mine or
/// an Obsidian tower crashed in debug and profile builds. Immobile units now get
/// the control disabled instead.
class Inspector extends StatelessWidget {
  const Inspector({required this.controller, super.key});

  final StudioController controller;

  @override
  Widget build(BuildContext context) {
    final selected = controller.selectedUnits;
    final asset = controller.project.selectedAsset;

    return Container(
      width: 280,
      decoration: const BoxDecoration(
        color: StudioColors.panel,
        border: Border(left: BorderSide(color: StudioColors.border)),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Container(
            padding: const EdgeInsets.all(16),
            decoration: const BoxDecoration(
              border: Border(bottom: BorderSide(color: StudioColors.border)),
            ),
            child: const Text(
              'PROPERTIES INSPECTOR',
              style: TextStyle(
                fontSize: 13,
                fontWeight: FontWeight.bold,
                letterSpacing: 0.8,
              ),
            ),
          ),
          _PanelTabs(controller: controller),
          Expanded(
            child: controller.rightPanelTabIndex == 1
                ? ProductionPanel(controller: controller)
                : selected.isNotEmpty
                ? _UnitInspector(controller: controller, units: selected)
                : asset != null
                ? _AssetInspector(controller: controller)
                : const _EmptyInspector(),
          ),
        ],
      ),
    );
  }
}

/// Two views share the right rail: what something *is*, and what the economy
/// can *do*. Splitting them keeps the inspector from growing a second job.
class _PanelTabs extends StatelessWidget {
  const _PanelTabs({required this.controller});

  final StudioController controller;

  static const _labels = ['INSPECTOR', 'PRODUCTION'];

  @override
  Widget build(BuildContext context) {
    return Row(
      children: [
        for (var i = 0; i < _labels.length; i++)
          Expanded(
            child: Semantics(
              button: true,
              selected: controller.rightPanelTabIndex == i,
              label: _labels[i],
              child: InkWell(
                onTap: () => controller.setRightPanelTab(i),
                child: Container(
                  padding: const EdgeInsets.symmetric(vertical: 8),
                  alignment: Alignment.center,
                  decoration: BoxDecoration(
                    color: controller.rightPanelTabIndex == i
                        ? StudioColors.violetWash
                        : StudioColors.panel,
                    border: Border(
                      bottom: BorderSide(
                        color: controller.rightPanelTabIndex == i
                            ? StudioColors.violet
                            : StudioColors.border,
                      ),
                      right: BorderSide(color: StudioColors.border),
                    ),
                  ),
                  child: Text(
                    _labels[i],
                    style: TextStyle(
                      fontSize: 10,
                      fontWeight: FontWeight.bold,
                      letterSpacing: 0.6,
                      color: controller.rightPanelTabIndex == i
                          ? StudioColors.textPrimary
                          : StudioColors.textMuted,
                    ),
                  ),
                ),
              ),
            ),
          ),
      ],
    );
  }
}

class _EmptyInspector extends StatelessWidget {
  const _EmptyInspector();

  @override
  Widget build(BuildContext context) {
    return const Center(
      child: Padding(
        padding: EdgeInsets.all(32),
        child: Text(
          'Select one or more units inside the view space to inspect their '
          'properties, or select an asset in the Asset Library.',
          textAlign: TextAlign.center,
          style: TextStyle(color: StudioColors.textMuted),
        ),
      ),
    );
  }
}

class _UnitInspector extends StatelessWidget {
  const _UnitInspector({required this.controller, required this.units});

  final StudioController controller;
  final List<UnitBridge> units;

  bool get _allImmobile => units.every((u) => u.speed <= 0.0);

  @override
  Widget build(BuildContext context) {
    return SingleChildScrollView(
      padding: const EdgeInsets.all(16),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Container(
            padding: const EdgeInsets.all(12),
            decoration: BoxDecoration(
              color: StudioColors.violetWash,
              borderRadius: BorderRadius.circular(6),
              border: Border.all(color: StudioColors.violet),
            ),
            child: Text(
              '${units.length} Unit(s) Selected',
              textAlign: TextAlign.center,
              style: const TextStyle(
                fontWeight: FontWeight.bold,
                color: Colors.white,
                fontSize: 14,
              ),
            ),
          ),
          if (units.length == 1) ...[
            const SizedBox(height: 20),
            const SectionHeader('Combat & Stats'),
            const SizedBox(height: 10),
            if (units.first.defId.isNotEmpty) ...[
              Text(
                controller.unitDefById(units.first.defId)?.name ?? units.first.defId,
                style: const TextStyle(
                  fontSize: 13,
                  fontWeight: FontWeight.bold,
                  color: Colors.white,
                ),
              ),
              Text(
                'ID: ${units.first.defId}',
                style: const TextStyle(fontSize: 10, color: StudioColors.textMuted),
              ),
              const SizedBox(height: 6),
            ],
            Text(
              'Faction: ${_factionName(units.first.alliance)}',
              style: TextStyle(
                fontWeight: FontWeight.bold,
                color: _factionColor(units.first.alliance),
              ),
            ),
            const SizedBox(height: 8),
            _Vitals(unit: units.first),
            if (controller.unitDefById(units.first.defId) != null) ...[
              const SizedBox(height: 8),
              Builder(
                builder: (_) {
                  final def = controller.unitDefById(units.first.defId)!;
                  return Text(
                    'Role: ${def.role} · Armor: ${def.armor.toStringAsFixed(0)} · '
                    'DMG: ${def.damage.toStringAsFixed(0)} · Range: ${def.attackRange.toStringAsFixed(2)}',
                    style: const TextStyle(fontSize: 10.5, color: StudioColors.textMuted),
                  );
                },
              ),
            ],
            const SizedBox(height: 20),
          ],
          const SectionHeader('Movement Properties'),
          const SizedBox(height: 10),
          Text(
            _allImmobile
                ? 'Speed: 0.0 (immobile)'
                : 'Speed: ${controller.inspectorSpeed.toStringAsFixed(1)}',
          ),
          Slider(
            value: _allImmobile ? 0.5 : controller.inspectorSpeed.clamp(0.5, 6.0),
            min: 0.5,
            max: 6.0,
            divisions: 11,
            activeColor: StudioColors.violet,
            onChanged: _allImmobile
                ? null
                : (value) {
                    controller.setInspectorSpeed(value);
                    controller.applyInspectorProperties();
                  },
          ),
          if (_allImmobile)
            const Padding(
              padding: EdgeInsets.only(bottom: 8),
              child: Text(
                'This unit cannot move, so its speed is not editable.',
                style: TextStyle(fontSize: 11, color: StudioColors.textMuted),
              ),
            ),
          const SizedBox(height: 20),
          const SectionHeader('Aesthetic Customization'),
          const SizedBox(height: 10),
          _ColorSlider(
            label: 'Red',
            value: controller.inspectorR,
            activeColor: Colors.red,
            onChanged: (v) {
              controller.setInspectorColor(r: v);
              controller.applyInspectorProperties();
            },
          ),
          _ColorSlider(
            label: 'Green',
            value: controller.inspectorG,
            activeColor: Colors.green,
            onChanged: (v) {
              controller.setInspectorColor(g: v);
              controller.applyInspectorProperties();
            },
          ),
          _ColorSlider(
            label: 'Blue',
            value: controller.inspectorB,
            activeColor: Colors.blue,
            onChanged: (v) {
              controller.setInspectorColor(b: v);
              controller.applyInspectorProperties();
            },
          ),
          const SizedBox(height: 30),
          ElevatedButton.icon(
            onPressed: controller.despawnSelected,
            icon: const Icon(Icons.delete_forever),
            label: const Text('Despawn Selected'),
            style: ElevatedButton.styleFrom(
              backgroundColor: Colors.redAccent,
              foregroundColor: Colors.white,
              padding: const EdgeInsets.symmetric(vertical: 12),
            ),
          ),
        ],
      ),
    );
  }

  static String _factionName(int alliance) => switch (alliance) {
    0 => 'Iron Vanguard (Player)',
    1 => 'Crimson Swarm (Enemy)',
    2 => 'Obsidian Order (Enemy)',
    4 => 'Neutral Aether Rift',
    _ => 'Neutral Gold Mine',
  };

  static Color _factionColor(int alliance) => switch (alliance) {
    0 => StudioColors.emerald,
    1 => StudioColors.crimson,
    2 => StudioColors.purple,
    4 => StudioColors.cyan,
    _ => StudioColors.amber,
  };
}

class _Vitals extends StatelessWidget {
  const _Vitals({required this.unit});
  final UnitBridge unit;

  @override
  Widget build(BuildContext context) {
    final isResource = unit.alliance == 3 || unit.alliance == 4;
    if (isResource) {
      final capacity = unit.alliance == 4 ? 500.0 : 1000.0;
      return Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(
            '${unit.alliance == 4 ? "Aether" : "Gold"} Remaining: '
            '${unit.goldRemaining}',
          ),
          const SizedBox(height: 4),
          LinearProgressIndicator(
            value: (unit.goldRemaining / capacity).clamp(0.0, 1.0),
            color: unit.alliance == 4 ? StudioColors.cyan : StudioColors.amber,
            backgroundColor: Colors.black26,
          ),
        ],
      );
    }
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text('HP: ${unit.hp.toStringAsFixed(0)} / ${unit.maxHp.toStringAsFixed(0)}'),
        const SizedBox(height: 4),
        LinearProgressIndicator(
          value: (unit.maxHp > 0 ? (unit.hp / unit.maxHp) : 1.0).clamp(0.0, 1.0),
          color: const Color(0xFF10B981),
          backgroundColor: Colors.black26,
        ),
      ],
    );
  }
}

class _ColorSlider extends StatelessWidget {
  const _ColorSlider({
    required this.label,
    required this.value,
    required this.activeColor,
    required this.onChanged,
  });

  final String label;
  final double value;
  final Color activeColor;
  final ValueChanged<double> onChanged;

  @override
  Widget build(BuildContext context) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text('Color - $label: ${(value * 255).toInt()}'),
        Slider(
          value: value.clamp(0.0, 1.0),
          activeColor: activeColor,
          onChanged: onChanged,
        ),
      ],
    );
  }
}

class _AssetInspector extends StatelessWidget {
  const _AssetInspector({required this.controller});
  final StudioController controller;

  @override
  Widget build(BuildContext context) {
    final asset = controller.project.selectedAsset!;
    return SingleChildScrollView(
      padding: const EdgeInsets.all(16),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Container(
            padding: const EdgeInsets.all(12),
            decoration: BoxDecoration(
              color: StudioColors.violetWash,
              borderRadius: BorderRadius.circular(6),
              border: Border.all(color: StudioColors.violet),
            ),
            child: Text(
              asset['name'] ?? 'Asset',
              textAlign: TextAlign.center,
              style: const TextStyle(
                fontWeight: FontWeight.bold,
                color: Colors.white,
                fontSize: 14,
              ),
            ),
          ),
          const SizedBox(height: 20),
          const SectionHeader('Asset Details'),
          const SizedBox(height: 10),
          Text(
            'Type: ${asset['type']}',
            style: const TextStyle(fontWeight: FontWeight.bold),
          ),
          const SizedBox(height: 6),
          Text(
            'Path: ${controller.project.absoluteAssetPath}',
            style: const TextStyle(fontSize: 11, color: StudioColors.textMuted),
          ),
          const SizedBox(height: 10),
          Text(
            'Description: ${asset['description'] ?? 'No description.'}',
            style: const TextStyle(fontSize: 11),
          ),
          const SizedBox(height: 20),
          const SectionHeader('Visual Preview'),
          const SizedBox(height: 12),
          Container(
            height: 200,
            decoration: BoxDecoration(
              color: StudioColors.surfaceAlt,
              borderRadius: BorderRadius.circular(6),
              border: Border.all(color: StudioColors.border),
            ),
            child: ClipRRect(
              borderRadius: BorderRadius.circular(5),
              child: _AssetImage(path: controller.project.absoluteAssetPath),
            ),
          ),
          const SizedBox(height: 20),
          ElevatedButton.icon(
            onPressed: () => controller.project.unregisterAsset(asset),
            icon: const Icon(Icons.delete),
            label: const Text('Unregister Asset'),
            style: ElevatedButton.styleFrom(
              backgroundColor: Colors.red.shade700,
              foregroundColor: Colors.white,
            ),
          ),
        ],
      ),
    );
  }
}

class _AssetImage extends StatelessWidget {
  const _AssetImage({required this.path});
  final String path;

  @override
  Widget build(BuildContext context) {
    // dart:io is unavailable in the browser, so the preview is desktop-only
    // rather than throwing inside a build.
    if (kIsWeb || path.isEmpty) {
      return const Center(
        child: Text(
          'Asset preview is desktop-only.',
          style: TextStyle(fontSize: 11, color: StudioColors.textMuted),
        ),
      );
    }
    return Image.file(
      File(path),
      fit: BoxFit.cover,
      errorBuilder: (context, _, _) =>
          const Icon(Icons.broken_image, size: 16, color: StudioColors.textMuted),
    );
  }
}
