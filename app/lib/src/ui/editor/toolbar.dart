import 'package:flutter/material.dart';

import '../../state/studio_controller.dart';
import '../game/controls_reference.dart';
import '../game/livery_picker.dart';
import '../insignia.dart';
import '../shared.dart';

/// Editor toolbar.
///
/// Scene and project IO deliberately lives in the left panel, not here. The
/// previous layout put a scenario dropdown, four action buttons, nine tools and
/// four camera controls in a single unscrolled row: at 1600x857 seven of nine
/// tools and every camera button sat off-screen with no affordance, and
/// `START PLAYTEST` was at x≈2125. A user could issue move orders and watch
/// nothing happen.
class EditorToolbar extends StatelessWidget {
  const EditorToolbar({required this.controller, super.key});

  final StudioController controller;

  static final _tools = <(EditorTool, Widget, String)>[
    (EditorTool.select, const Icon(Icons.select_all), 'Select Box'),
    (EditorTool.placeUnit, const Icon(Icons.add_location_alt), 'Place Selected Unit'),
    (EditorTool.spawnPlayer, Insignia.infantry.image(20), 'Quick Spawn Vanguard'),
    (EditorTool.spawnEnemy, Insignia.swarm.image(20), 'Quick Spawn Swarm'),
    (EditorTool.spawnResource, Insignia.gold.image(20), 'Gold Mine'),
    (EditorTool.spawnAether, Insignia.aether.image(20), 'Aether Rift'),
    (EditorTool.paintObstacle, const Icon(Icons.brush), 'Paint Wall'),
    (EditorTool.eraseObstacle, const Icon(Icons.layers_clear), 'Erase Wall'),
    (EditorTool.raiseElevation, const Icon(Icons.landscape), 'Raise Terrain'),
    (EditorTool.lowerElevation, const Icon(Icons.terrain), 'Lower Terrain'),
    (EditorTool.paintWater, const Icon(Icons.water), 'Paint Water'),
    (EditorTool.eraseWater, const Icon(Icons.water_drop), 'Erase Water'),
  ];

  @override
  Widget build(BuildContext context) {
    return Container(
      height: 48,
      padding: const EdgeInsets.symmetric(horizontal: 12),
      decoration: const BoxDecoration(
        color: StudioColors.panel,
        border: Border(bottom: BorderSide(color: StudioColors.border)),
      ),
      child: Row(
        children: [
          Flexible(
            child: SingleChildScrollView(
              scrollDirection: Axis.horizontal,
              child: Row(
                children: [
                  for (final (tool, icon, label) in _tools)
                    _ToolButton(
                      tool: tool,
                      icon: icon,
                      label: label,
                      controller: controller,
                    ),
                ],
              ),
            ),
          ),
          const SizedBox(width: 8),
          _Divider(),
          const SizedBox(width: 8),
          _IconButton(
            icon: Icons.undo,
            label: 'Undo (Ctrl+Z)',
            onPressed: controller.canUndo ? () => controller.undo() : null,
          ),
          _IconButton(
            icon: Icons.redo,
            label: 'Redo (Ctrl+Y)',
            onPressed: controller.canRedo ? () => controller.redo() : null,
          ),
          const SizedBox(width: 8),
          _Divider(),
          const SizedBox(width: 8),
          ElevatedButton.icon(
            onPressed: controller.togglePlay,
            icon: Icon(
              controller.isPlaying ? Icons.pause : Icons.play_arrow,
              size: 14,
              color: Colors.white,
            ),
            label: Text(
              controller.isPlaying ? 'PAUSE' : 'PLAY',
              style: const TextStyle(
                fontSize: 10,
                fontWeight: FontWeight.bold,
                color: Colors.white,
              ),
            ),
            style: ElevatedButton.styleFrom(
              backgroundColor: controller.isPlaying
                  ? Colors.red.shade700
                  : const Color(0xFF047857),
              padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
              minimumSize: const Size(0, 32),
            ),
          ),
          const SizedBox(width: 10),
          _Divider(),
          const SizedBox(width: 10),
          for (final (icon, dx, dy, label) in _cameraControls)
            _IconButton(
              icon: icon,
              label: label,
              onPressed: () => controller.moveCamera(dx, dy),
            ),
          const SizedBox(width: 6),
          _Divider(),
          const SizedBox(width: 6),
          _IconButton(
            icon: controller.soundEnabled ? Icons.volume_up : Icons.volume_off,
            label: controller.soundEnabled ? 'Mute audio' : 'Unmute audio',
            onPressed: controller.toggleSound,
          ),
          _IconButton(
            icon: Icons.format_paint,
            label: 'Army skins',
            onPressed: () => showLiveryPicker(context, controller),
          ),
          ControlsButton(controller: controller),
        ],
      ),
    );
  }

  static const _cameraControls = <(IconData, double, double, String)>[
    (Icons.arrow_back, -0.4, 0.0, 'Pan left'),
    (Icons.arrow_forward, 0.4, 0.0, 'Pan right'),
    (Icons.arrow_upward, 0.0, 0.4, 'Pan up'),
    (Icons.arrow_downward, 0.0, -0.4, 'Pan down'),
  ];
}

class _Divider extends StatelessWidget {
  const _Divider();
  @override
  Widget build(BuildContext context) =>
      Container(width: 1, height: 24, color: StudioColors.border);
}

/// Icon-only tool button. Compact enough that all nine fit at 1280 wide, and
/// carries both a tooltip and a semantic label so it is reachable without a
/// mouse and exposed to assistive technology.
class _ToolButton extends StatelessWidget {
  const _ToolButton({
    required this.tool,
    required this.icon,
    required this.label,
    required this.controller,
  });

  final EditorTool tool;
  final Widget icon;
  final String label;
  final StudioController controller;

  @override
  Widget build(BuildContext context) {
    final active = controller.activeTool == tool;
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: 2),
      child: Semantics(
        button: true,
        selected: active,
        label: label,
        child: Tooltip(
          message: label,
          child: InkWell(
            onTap: () => controller.setTool(tool),
            child: Container(
              width: 34,
              height: 32,
              decoration: BoxDecoration(
                color: active ? StudioColors.violet : StudioColors.surfaceAlt,
                borderRadius: BorderRadius.circular(4),
                border: Border.all(
                  color: active ? StudioColors.violetSoft : StudioColors.border,
                ),
              ),
              child: IconTheme(
                data: IconThemeData(
                  size: 16,
                  color: active ? Colors.white : StudioColors.textMuted,
                ),
                child: Center(child: icon),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _IconButton extends StatelessWidget {
  const _IconButton({required this.icon, required this.label, required this.onPressed});

  final IconData icon;
  final String label;
  final VoidCallback? onPressed;

  @override
  Widget build(BuildContext context) {
    final enabled = onPressed != null;
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: 2),
      child: Semantics(
        button: true,
        enabled: enabled,
        label: label,
        child: Tooltip(
          message: label,
          child: InkWell(
            onTap: onPressed,
            child: Container(
              width: 32,
              height: 32,
              decoration: BoxDecoration(
                color: StudioColors.surfaceAlt,
                borderRadius: BorderRadius.circular(4),
                border: Border.all(color: StudioColors.border),
              ),
              child: Icon(
                icon,
                size: 14,
                color: enabled ? StudioColors.textMuted : StudioColors.borderStrong,
              ),
            ),
          ),
        ),
      ),
    );
  }
}
