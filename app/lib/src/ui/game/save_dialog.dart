import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../../data/save_store.dart';
import '../../state/studio_controller.dart';
import '../shared.dart';

/// Export / import of the portable player save (JSON, paste-based so it works
/// on every platform).
Future<void> showSaveDialog(
  BuildContext context,
  StudioController controller,
) async {
  final exported = await controller.project.exportSave();
  if (!context.mounted) return;
  await showDialog<void>(
    context: context,
    builder: (_) => _SaveDialog(controller: controller, exported: exported),
  );
}

class _SaveDialog extends StatefulWidget {
  const _SaveDialog({required this.controller, required this.exported});
  final StudioController controller;
  final String exported;

  @override
  State<_SaveDialog> createState() => _SaveDialogState();
}

class _SaveDialogState extends State<_SaveDialog> {
  final _import = TextEditingController();
  late String _exported = widget.exported;
  String? _status;

  @override
  void dispose() {
    _import.dispose();
    super.dispose();
  }

  Future<void> _download() async {
    final where = await exportSaveFile(_exported);
    if (!mounted) return;
    setState(
      () => _status = where == null
          ? 'Could not write a file; use Copy instead.'
          : 'Saved to $where',
    );
  }

  Future<void> _copy() async {
    await Clipboard.setData(ClipboardData(text: _exported));
    if (mounted) setState(() => _status = 'Copied save JSON to the clipboard.');
  }

  Future<void> _doImport() async {
    if (!await _confirm(
      'Replace player save?',
      'Importing replaces all current campaign progress and settings.',
    )) {
      return;
    }
    if (!mounted) return;
    final err = await widget.controller.project.importSave(_import.text);
    if (!mounted) return;
    final exported = err == null
        ? await widget.controller.project.exportSave()
        : _exported;
    if (!mounted) return;
    setState(() {
      _exported = exported;
      _status = err != null
          ? 'Import rejected: $err'
          : widget.controller.project.lastSavePersisted
          ? 'Save imported.'
          : 'Imported for this session; storage is unavailable.';
    });
    if (err == null) widget.controller.notifyStateChanged();
  }

  Future<bool> _confirm(String title, String message) async =>
      await showDialog<bool>(
        context: context,
        builder: (context) => AlertDialog(
          title: Text(title),
          content: Text(message),
          actions: [
            TextButton(
              onPressed: () => Navigator.pop(context, false),
              child: const Text('Cancel'),
            ),
            FilledButton(
              onPressed: () => Navigator.pop(context, true),
              child: const Text('Confirm'),
            ),
          ],
        ),
      ) ??
      false;

  Future<void> _resetCampaign() async {
    final project = widget.controller.project;
    final campaignId = project.activeCampaignId;
    final title = widget.controller.activeCampaignMeta.title;
    if (!await _confirm(
      'Reset $title?',
      'Mission completion and returning crews for this campaign will be erased. Other campaigns and settings are kept.',
    )) {
      return;
    }
    if (!mounted) return;
    final saved = await project.resetCampaignProgress(campaignId);
    widget.controller.demoUnlockAll = false;
    final exported = await project.exportSave();
    if (!mounted) return;
    setState(() {
      _exported = exported;
      _status = saved
          ? 'Campaign progress reset.'
          : 'Reset for this session; storage is unavailable.';
    });
    widget.controller.notifyStateChanged();
  }

  @override
  Widget build(BuildContext context) {
    const label = TextStyle(
      color: StudioColors.violetSoft,
      fontSize: 11,
      fontWeight: FontWeight.bold,
      letterSpacing: 0.8,
    );
    return Dialog(
      backgroundColor: StudioColors.panel,
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 560, maxHeight: 560),
        child: Padding(
          padding: const EdgeInsets.all(16),
          child: SingleChildScrollView(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                const Text(
                  'Save data',
                  style: TextStyle(
                    color: Colors.white,
                    fontSize: 18,
                    fontWeight: FontWeight.bold,
                  ),
                ),
                const SizedBox(height: 4),
                Text(
                  'Stored in ${widget.controller.project.saveStore.description}',
                  style: const TextStyle(
                    color: StudioColors.textMuted,
                    fontSize: 11,
                  ),
                ),
                const SizedBox(height: 12),
                const Text('EXPORT SAVE', style: label),
                const SizedBox(height: 6),
                Container(
                  height: 100,
                  width: double.infinity,
                  padding: const EdgeInsets.all(8),
                  color: StudioColors.sunken,
                  child: SingleChildScrollView(
                    child: SelectableText(
                      _exported,
                      style: const TextStyle(
                        color: StudioColors.textPrimary,
                        fontSize: 11,
                        fontFamily: 'monospace',
                      ),
                    ),
                  ),
                ),
                const SizedBox(height: 6),
                Row(
                  children: [
                    OutlinedButton.icon(
                      onPressed: _download,
                      icon: const Icon(Icons.download, size: 16),
                      label: const Text('Export save'),
                    ),
                    const SizedBox(width: 8),
                    OutlinedButton.icon(
                      onPressed: _copy,
                      icon: const Icon(Icons.copy, size: 16),
                      label: const Text('Copy'),
                    ),
                  ],
                ),
                const SizedBox(height: 14),
                const Text(
                  'IMPORT SAVE (REPLACES CURRENT PROGRESS)',
                  style: label,
                ),
                const SizedBox(height: 6),
                TextField(
                  controller: _import,
                  maxLines: 4,
                  style: const TextStyle(
                    color: StudioColors.textPrimary,
                    fontSize: 11,
                  ),
                  decoration: const InputDecoration(
                    hintText: 'Paste save JSON here',
                    filled: true,
                    fillColor: StudioColors.sunken,
                    border: OutlineInputBorder(),
                  ),
                ),
                const SizedBox(height: 6),
                OutlinedButton.icon(
                  onPressed: _doImport,
                  icon: const Icon(Icons.upload, size: 16),
                  label: const Text('Import save'),
                ),
                const SizedBox(height: 16),
                const Text('CAMPAIGN PROGRESS', style: label),
                const SizedBox(height: 6),
                OutlinedButton.icon(
                  onPressed: _resetCampaign,
                  icon: const Icon(Icons.restart_alt, size: 16),
                  label: Text(
                    'Reset ${widget.controller.activeCampaignMeta.title}',
                  ),
                ),
                if (_status != null) ...[
                  const SizedBox(height: 10),
                  Text(
                    _status!,
                    style: const TextStyle(
                      color: StudioColors.amber,
                      fontSize: 12,
                    ),
                  ),
                ],
                const SizedBox(height: 8),
                Align(
                  alignment: Alignment.centerRight,
                  child: FilledButton(
                    onPressed: () => Navigator.of(context).pop(),
                    child: const Text('Close'),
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
