import 'package:flutter/foundation.dart' show kIsWeb;
import 'package:flutter/material.dart';

import '../../state/studio_controller.dart';
import '../shared.dart';

/// Registered project assets.
///
/// These are bookkeeping records only: registering an asset does not bind it to
/// a unit and does not reach the renderer. `Mesh::from_gltf` in the Rust crate is
/// dead code today. See platform roadmap P0/P5 for the asset pipeline.
class AssetLibraryTab extends StatelessWidget {
  const AssetLibraryTab({required this.controller, super.key});

  final StudioController controller;

  @override
  Widget build(BuildContext context) {
    final project = controller.project;
    return SingleChildScrollView(
      padding: const EdgeInsets.all(12),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          const SectionHeader('Project Assets'),
          const SizedBox(height: 8),
          if (kIsWeb)
            const Padding(
              padding: EdgeInsets.symmetric(vertical: 16),
              child: Text(
                'The browser build has no filesystem, so assets must be bundled '
                'at build time. Run on desktop to manage a project library.',
                textAlign: TextAlign.center,
                style: TextStyle(fontSize: 11, color: StudioColors.textMuted),
              ),
            )
          else if (project.assets.isEmpty)
            const Padding(
              padding: EdgeInsets.symmetric(vertical: 24),
              child: Text(
                'No assets registered. Copy files into the project assets/ '
                "directory, then use 'Register New Asset'.",
                textAlign: TextAlign.center,
                style: TextStyle(fontSize: 11, color: StudioColors.textMuted),
              ),
            )
          else
            for (final asset in project.assets)
              _AssetCard(
                asset: asset,
                selected: identical(project.selectedAsset, asset),
                onTap: () => project.selectAsset(asset),
              ),
          const SizedBox(height: 12),
          ElevatedButton.icon(
            onPressed: kIsWeb
                ? null
                : () => showDialog<void>(
                    context: context,
                    builder: (ctx) => _RegisterDialog(controller: controller),
                  ),
            icon: const Icon(Icons.add, size: 14),
            label: const Text('Register New Asset', style: TextStyle(fontSize: 11)),
            style: ElevatedButton.styleFrom(
              backgroundColor: StudioColors.surfaceAlt,
              foregroundColor: Colors.white,
              padding: const EdgeInsets.symmetric(vertical: 10),
            ),
          ),
        ],
      ),
    );
  }
}

class _AssetCard extends StatelessWidget {
  const _AssetCard({required this.asset, required this.selected, required this.onTap});

  final Map<String, dynamic> asset;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.only(bottom: 6),
      child: Card(
        color: selected ? StudioColors.violetWash : const Color(0xFF141416),
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(6),
          side: BorderSide(color: selected ? StudioColors.violet : StudioColors.border),
        ),
        child: InkWell(
          onTap: onTap,
          child: Padding(
            padding: const EdgeInsets.all(8),
            child: Row(
              children: [
                Container(
                  width: 36,
                  height: 36,
                  decoration: BoxDecoration(
                    color: StudioColors.surfaceAlt,
                    borderRadius: BorderRadius.circular(4),
                    border: Border.all(color: StudioColors.border),
                  ),
                  child: const Icon(
                    Icons.insert_drive_file,
                    size: 16,
                    color: StudioColors.textMuted,
                  ),
                ),
                const SizedBox(width: 10),
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(
                        asset['name'] ?? 'Unnamed Asset',
                        style: const TextStyle(
                          fontSize: 11,
                          fontWeight: FontWeight.bold,
                          color: Colors.white,
                        ),
                        overflow: TextOverflow.ellipsis,
                      ),
                      const SizedBox(height: 2),
                      Text(
                        'Type: ${asset['type'] ?? 'Icon'}',
                        style: const TextStyle(
                          fontSize: 9,
                          color: StudioColors.textMuted,
                        ),
                      ),
                    ],
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

class _RegisterDialog extends StatefulWidget {
  const _RegisterDialog({required this.controller});
  final StudioController controller;

  @override
  State<_RegisterDialog> createState() => _RegisterDialogState();
}

class _RegisterDialogState extends State<_RegisterDialog> {
  final _name = TextEditingController();
  final _path = TextEditingController(text: 'assets/');
  final _description = TextEditingController();
  String _type = 'Icon';

  @override
  void dispose() {
    _name.dispose();
    _path.dispose();
    _description.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      title: const Text('Register Visual Asset'),
      backgroundColor: StudioColors.surface,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(8),
        side: const BorderSide(color: StudioColors.border),
      ),
      content: SingleChildScrollView(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            TextField(
              controller: _name,
              decoration: const InputDecoration(labelText: 'Asset Name'),
            ),
            const SizedBox(height: 8),
            TextField(
              controller: _path,
              decoration: const InputDecoration(
                labelText: 'Relative path from project root',
              ),
            ),
            const SizedBox(height: 8),
            TextField(
              controller: _description,
              decoration: const InputDecoration(labelText: 'Description'),
            ),
            const SizedBox(height: 12),
            Row(
              children: [
                const Text('Type: '),
                DropdownButton<String>(
                  value: _type,
                  dropdownColor: StudioColors.surface,
                  items: [
                    'Icon',
                    'Texture',
                    'Model',
                  ].map((t) => DropdownMenuItem(value: t, child: Text(t))).toList(),
                  onChanged: (v) => setState(() => _type = v ?? _type),
                ),
              ],
            ),
          ],
        ),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.pop(context), child: const Text('Cancel')),
        ElevatedButton(
          onPressed: () async {
            await widget.controller.project.registerAsset(
              name: _name.text.trim(),
              path: _path.text.trim(),
              type: _type,
              description: _description.text.trim(),
            );
            if (context.mounted) Navigator.pop(context);
          },
          style: ElevatedButton.styleFrom(
            backgroundColor: StudioColors.violet,
            foregroundColor: Colors.white,
          ),
          child: const Text('Register'),
        ),
      ],
    );
  }
}
