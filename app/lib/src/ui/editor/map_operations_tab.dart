import 'package:flutter/material.dart';

import '../../coords.dart';
import '../../state/studio_controller.dart';
import '../shared.dart';
import 'controls.dart';
import 'minimap.dart';
import 'unit_palette.dart';

/// Map tools, scenario selection, scene IO and publishing.
///
/// Scene and project actions moved here from the toolbar so the toolbar could
/// fit every tool and camera control at 1280 wide.
class MapOperationsTab extends StatefulWidget {
  const MapOperationsTab({required this.controller, super.key});

  final StudioController controller;

  @override
  State<MapOperationsTab> createState() => _MapOperationsTabState();
}

class _MapOperationsTabState extends State<MapOperationsTab> {
  late final TextEditingController _mapData;
  late final TextEditingController _packageName;
  late final TextEditingController _projectFolder;

  StudioController get c => widget.controller;

  @override
  void initState() {
    super.initState();
    _mapData = TextEditingController();
    _packageName = TextEditingController(text: c.project.packageName);
    _projectFolder = TextEditingController(text: c.project.folder);
  }

  @override
  void dispose() {
    _mapData.dispose();
    _packageName.dispose();
    _projectFolder.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final project = c.project;
    return SingleChildScrollView(
      padding: const EdgeInsets.all(12),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          const SectionHeader('Active Project'),
          const SizedBox(height: 8),
          Row(
            children: [
              Expanded(
                child: SizedBox(
                  height: 32,
                  child: TextField(
                    controller: _projectFolder,
                    style: const TextStyle(fontSize: 11, color: Colors.white),
                    decoration: studioInputDecoration('projects/default_project', 11),
                  ),
                ),
              ),
              const SizedBox(width: 6),
              ElevatedButton(
                onPressed: () async {
                  await project.load(_projectFolder.text);
                  if (mounted) setState(() {});
                },
                style: ElevatedButton.styleFrom(
                  backgroundColor: StudioColors.violet,
                  foregroundColor: Colors.white,
                  minimumSize: const Size(56, 32),
                ),
                child: const Text(
                  'Load',
                  style: TextStyle(fontSize: 10, fontWeight: FontWeight.bold),
                ),
              ),
            ],
          ),

          const SizedBox(height: 16),
          UnitPalette(controller: c),

          const SizedBox(height: 16),
          const SectionHeader('Scenario'),
          const SizedBox(height: 8),
          DropdownButton<String>(
            value: c.selectedScenario,
            isExpanded: true,
            dropdownColor: StudioColors.surface,
            style: const TextStyle(
              fontSize: 11,
              color: Colors.white,
              fontWeight: FontWeight.bold,
            ),
            underline: const SizedBox.shrink(),
            // `scenarios` already lists Skirmish and Mining Camp; appending
            // them again produced duplicate dropdown values, which Flutter
            // rejects at build time.
            items: StudioController.scenarios
                .map(
                  (s) => DropdownMenuItem(
                    value: s,
                    child: Text(s, overflow: TextOverflow.ellipsis),
                  ),
                )
                .toList(),
            onChanged: (value) {
              if (value != null) c.loadScenario(value);
            },
          ),

          const SizedBox(height: 12),
          Row(
            children: [
              Expanded(
                child: ActionButton(
                  icon: Icons.save,
                  label: 'Save Scene',
                  onPressed: () async {
                    await project.saveScene(_packageName.text);
                  },
                ),
              ),
              const SizedBox(width: 6),
              Expanded(
                child: ActionButton(
                  icon: Icons.folder_open,
                  label: 'Load Scene',
                  onPressed: () async {
                    final ok = await project.loadScene(_packageName.text);
                    if (ok) {
                      c.fieldScale = c.missionDraft.fieldScale =
                          c.engine.loadedSceneScale;
                      c.invalidateScene(map: true);
                    }
                  },
                ),
              ),
            ],
          ),
          const SizedBox(height: 6),
          Row(
            children: [
              Expanded(
                child: ActionButton(
                  icon: Icons.play_circle_outline,
                  label: 'Play Campaign',
                  // Goes through the briefing: it is where the objective is
                  // explained, and entering a mission without it means the
                  // player cannot know what they are trying to do.
                  onPressed: () => c.showBriefing(true),
                  color: const Color(0xFF10B981),
                ),
              ),
              const SizedBox(width: 6),
              Expanded(
                child: ActionButton(
                  icon: Icons.publish,
                  label: 'Publish Map',
                  onPressed: () => _publish(context),
                  color: StudioColors.violet,
                ),
              ),
            ],
          ),

          const SizedBox(height: 16),
          const SectionHeader('Map Data'),
          const SizedBox(height: 8),
          Row(
            children: [
              Expanded(
                child: ActionButton(
                  icon: Icons.download,
                  label: 'Capture',
                  onPressed: () async {
                    await project.captureMapData();
                    _mapData.text = project.mapData;
                  },
                  color: StudioColors.surfaceAlt,
                ),
              ),
              const SizedBox(width: 6),
              Expanded(
                child: ActionButton(
                  icon: Icons.upload,
                  label: 'Apply',
                  onPressed: () async {
                    if (await project.applyMapData(_mapData.text)) {
                      c.invalidateScene(map: true);
                    }
                  },
                  color: StudioColors.surfaceAlt,
                ),
              ),
            ],
          ),
          const SizedBox(height: 8),
          TextField(
            controller: _mapData,
            maxLines: 4,
            style: const TextStyle(
              fontFamily: 'monospace',
              fontSize: 10,
              color: Colors.white,
            ),
            decoration: studioInputDecoration(
              'Map payload: RTSMAP2 header, ${MapGrid.cellCount} grid cells, ${MapGrid.cellCount} elevations, ${MapGrid.cellCount} water cells',
              11,
            ),
          ),
          const SizedBox(height: 4),
          Text(
            'Format: "$mapFormatHint" header + ${MapGrid.cellCount} grid cells '
            '+ ${MapGrid.cellCount} elevations + ${MapGrid.cellCount} water cells.',
            style: const TextStyle(fontSize: 10, color: StudioColors.textMuted),
          ),
          const SizedBox(height: 8),
          Minimap(controller: c),

          const SizedBox(height: 16),
          const SectionHeader('Package'),
          const SizedBox(height: 8),
          TextField(
            controller: _packageName,
            style: const TextStyle(fontSize: 11, color: Colors.white),
            decoration: studioInputDecoration('Package name', 11),
          ),
          const SizedBox(height: 8),
          Row(
            children: [
              Expanded(
                child: ActionButton(
                  icon: Icons.save,
                  label: 'Save .rtsmap',
                  onPressed: () => project.saveMapPackage(_packageName.text),
                  color: StudioColors.surfaceAlt,
                ),
              ),
              const SizedBox(width: 6),
              Expanded(
                child: ActionButton(
                  icon: Icons.folder_open,
                  label: 'Load .rtsmap',
                  onPressed: () async {
                    final ok = await project.loadMapPackage(_packageName.text);
                    if (ok) c.invalidateScene(map: true);
                  },
                  color: StudioColors.surfaceAlt,
                ),
              ),
            ],
          ),

          const SizedBox(height: 16),
          const SectionHeader('Brush Controls'),
          const SizedBox(height: 8),
          Text('Brush Size: ${c.brushRadius.toStringAsFixed(2)}'),
          Slider(
            value: c.brushRadius,
            min: 0.05,
            max: 0.5,
            divisions: 9,
            onChanged: c.setBrushRadius,
          ),
          Text('Brush Strength: ${c.brushStrength.toStringAsFixed(2)}'),
          Slider(
            value: c.brushStrength,
            min: 0.02,
            max: 0.4,
            divisions: 19,
            onChanged: c.setBrushStrength,
          ),
          const SizedBox(height: 12),
          Row(
            children: [
              Expanded(
                child: OutlinedButton(
                  onPressed: c.clearUnits,
                  child: const Text(
                    'Clear Units',
                    style: TextStyle(fontSize: 10, color: StudioColors.textMuted),
                  ),
                ),
              ),
              const SizedBox(width: 6),
              Expanded(
                child: OutlinedButton(
                  onPressed: () async {
                    if (await project.clearObstacles()) c.invalidateScene(map: true);
                  },
                  child: const Text('Clear Obstacles', style: TextStyle(fontSize: 11)),
                ),
              ),
            ],
          ),

          const SizedBox(height: 16),
          SectionHeader('Entity Hierarchy (${c.units.length})'),
          const SizedBox(height: 8),
          if (c.units.isEmpty)
            const Padding(
              padding: EdgeInsets.all(12),
              child: Text(
                'No units. Pick the Spawn Player tool and click the map.',
                textAlign: TextAlign.center,
                style: TextStyle(fontSize: 12, color: StudioColors.textMuted),
              ),
            )
          else
            for (final unit in c.units.take(60))
              UnitRow(unit: unit, onTap: () => c.selectAt(unit.x, unit.y)),
        ],
      ),
    );
  }

  Future<void> _publish(BuildContext context) async {
    // Typed failures: the outcome is the absence of an exception, not a
    // string the caller has to remember to check.
    String? error;
    try {
      await c.project.publishMap(isWeb: c.isWeb);
    } on Exception catch (e) {
      error = e.toString();
    }
    if (!context.mounted) return;
    showDialog<void>(
      context: context,
      builder: (ctx) => AlertDialog(
        backgroundColor: StudioColors.surface,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(8),
          side: const BorderSide(color: StudioColors.violet),
        ),
        title: Text(
          error == null ? 'Map Written' : 'Publish Failed',
          style: const TextStyle(color: Colors.white, fontSize: 16),
        ),
        content: Text(
          error ??
              'Wrote build/linux/x64/release/bundle/app/published_map.rtsmap.\n\n'
                  'This writes the map file only. It does not build or ship a '
                  "game; use './rts package game linux' for that.",
          style: const TextStyle(color: StudioColors.textPrimary, fontSize: 13),
        ),
        actions: [
          ElevatedButton(
            onPressed: () => Navigator.pop(ctx),
            style: ElevatedButton.styleFrom(
              backgroundColor: StudioColors.violet,
              foregroundColor: Colors.white,
            ),
            child: const Text('OK'),
          ),
        ],
      ),
    );
  }

  static InputDecoration studioInputDecoration(String hint, double size) {
    return InputDecoration(
      isDense: true,
      hintText: hint,
      hintStyle: TextStyle(fontSize: size, color: StudioColors.textMuted),
      filled: true,
      fillColor: StudioColors.surface,
      contentPadding: const EdgeInsets.symmetric(horizontal: 8, vertical: 8),
      border: OutlineInputBorder(
        borderRadius: BorderRadius.circular(6),
        borderSide: const BorderSide(color: StudioColors.border),
      ),
    );
  }
}
