import 'package:flutter/material.dart';

import '../../data/authoring_models.dart';
import '../../state/studio_controller.dart';
import '../shared.dart';

/// Faction-grouped Unit, Structure & Resource Placement Palette.
///
/// Populated live from the Rust engine's content registry so any custom hero,
/// unit, or structure created in the Unit Forge appears here immediately ready
/// to stamp onto the map.
class UnitPalette extends StatefulWidget {
  const UnitPalette({required this.controller, super.key});

  final StudioController controller;

  @override
  State<UnitPalette> createState() => _UnitPaletteState();
}

class _UnitPaletteState extends State<UnitPalette> {
  String _factionFilter = 'all';

  static const _filters = <(String, String, Color)>[
    ('all', 'All', StudioColors.textPrimary),
    ('vanguard', 'Vanguard', StudioColors.emerald),
    ('crimson_swarm', 'Swarm', StudioColors.crimson),
    ('obsidian_order', 'Obsidian', StudioColors.purple),
    ('neutral', 'Neutral', StudioColors.amber),
  ];

  @override
  Widget build(BuildContext context) {
    final c = widget.controller;
    final defs = c.unitDefinitions.where((d) {
      if (_factionFilter == 'all') return true;
      return d.faction == _factionFilter;
    }).toList();

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        const SectionHeader('Unit & Structure Palette'),
        const SizedBox(height: 6),
        Wrap(
          spacing: 4,
          runSpacing: 4,
          children: [
            for (final (key, label, color) in _filters)
              ChoiceChip(
                label: Text(label, style: const TextStyle(fontSize: 10)),
                selected: _factionFilter == key,
                onSelected: (_) => setState(() => _factionFilter = key),
                selectedColor: color.withValues(alpha: 0.25),
                backgroundColor: StudioColors.surface,
                side: BorderSide(
                  color: _factionFilter == key ? color : StudioColors.border,
                ),
                labelStyle: TextStyle(
                  color: _factionFilter == key ? Colors.white : StudioColors.textMuted,
                  fontWeight: FontWeight.bold,
                ),
                visualDensity: VisualDensity.compact,
                padding: const EdgeInsets.symmetric(horizontal: 4),
              ),
          ],
        ),
        const SizedBox(height: 8),
        if (defs.isEmpty)
          const Text(
            'No definitions loaded.',
            style: TextStyle(fontSize: 11, color: StudioColors.textMuted),
          )
        else
          ConstrainedBox(
            constraints: const BoxConstraints(maxHeight: 220),
            child: SingleChildScrollView(
              child: Wrap(
                spacing: 5,
                runSpacing: 5,
                children: [for (final def in defs) _PaletteChip(controller: c, def: def)],
              ),
            ),
          ),
      ],
    );
  }
}

class _PaletteChip extends StatelessWidget {
  const _PaletteChip({required this.controller, required this.def});

  final StudioController controller;
  final UnitDefModel def;

  @override
  Widget build(BuildContext context) {
    final active =
        controller.activeTool == EditorTool.placeUnit &&
        controller.selectedPlaceDefId == def.id;
    final swatch = Color.fromARGB(
      255,
      (def.color[0] * 255).round().clamp(0, 255),
      (def.color[1] * 255).round().clamp(0, 255),
      (def.color[2] * 255).round().clamp(0, 255),
    );

    return Tooltip(
      message:
          '${def.name} (${def.id})\n'
          'HP ${def.hp.round()} · DMG ${def.damage.round()} · SPD ${def.speed.toStringAsFixed(1)}\n'
          'Click to arm placement, then click on the map.',
      child: InkWell(
        onTap: () => controller.selectUnitToPlace(def.id),
        borderRadius: BorderRadius.circular(4),
        child: Container(
          padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 5),
          decoration: BoxDecoration(
            color: active ? StudioColors.violetWash : StudioColors.surface,
            borderRadius: BorderRadius.circular(4),
            border: Border.all(color: active ? StudioColors.violet : StudioColors.border),
          ),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              Container(
                width: 8,
                height: 8,
                decoration: BoxDecoration(
                  color: swatch,
                  shape: def.isStructure ? BoxShape.rectangle : BoxShape.circle,
                  borderRadius: def.isStructure ? BorderRadius.circular(1.5) : null,
                ),
              ),
              const SizedBox(width: 5),
              Text(
                def.name,
                style: TextStyle(
                  fontSize: 10.5,
                  fontWeight: active ? FontWeight.bold : FontWeight.w500,
                  color: active ? Colors.white : StudioColors.textPrimary,
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}
