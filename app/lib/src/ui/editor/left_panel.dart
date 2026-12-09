import 'package:flutter/material.dart';

import '../../state/studio_controller.dart';
import '../shared.dart';
import 'map_operations_tab.dart';
import 'mission_campaign_tab.dart';
import 'unit_forge_tab.dart';

/// Editor side panel: map & unit palette, story/campaign designer, unit forge,
/// and the system log.
class LeftPanel extends StatelessWidget {
  const LeftPanel({required this.controller, super.key});

  final StudioController controller;

  @override
  Widget build(BuildContext context) {
    return Container(
      width: 304,
      decoration: const BoxDecoration(
        color: StudioColors.panel,
        border: Border(right: BorderSide(color: StudioColors.border)),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          const _Header(),
          _Tabs(controller: controller),
          Expanded(
            child: switch (controller.leftPanelTabIndex) {
              0 => MapOperationsTab(controller: controller),
              1 => MissionCampaignTab(controller: controller),
              _ => UnitForgeTab(controller: controller),
            },
          ),
          _LogPanel(controller: controller),
        ],
      ),
    );
  }
}

class _Header extends StatelessWidget {
  const _Header();

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.all(16),
      decoration: const BoxDecoration(
        border: Border(bottom: BorderSide(color: StudioColors.border)),
        gradient: LinearGradient(
          colors: [StudioColors.violetWash, StudioColors.panel],
          begin: Alignment.topLeft,
          end: Alignment.bottomRight,
        ),
      ),
      child: Row(
        children: [
          Container(
            padding: const EdgeInsets.all(6),
            decoration: BoxDecoration(
              color: const Color(0x338B5CF6),
              borderRadius: BorderRadius.circular(6),
            ),
            child: const Icon(Icons.rocket_launch, color: StudioColors.violet, size: 20),
          ),
          const SizedBox(width: 10),
          const Expanded(
            child: Text(
              'QUICK-RTS STUDIO',
              overflow: TextOverflow.ellipsis,
              style: TextStyle(
                fontSize: 15,
                fontWeight: FontWeight.bold,
                letterSpacing: 1.0,
                color: Colors.white,
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class _Tabs extends StatelessWidget {
  const _Tabs({required this.controller});
  final StudioController controller;

  static const _tabs = ['MAP & UNITS', 'STORY', 'UNITS & ASSETS'];

  @override
  Widget build(BuildContext context) {
    return Container(
      height: 36,
      decoration: const BoxDecoration(
        border: Border(bottom: BorderSide(color: StudioColors.border)),
        color: Color(0xFF111113),
      ),
      child: Row(
        children: [
          for (var i = 0; i < _tabs.length; i++)
            Expanded(
              child: InkWell(
                onTap: () => controller.setLeftPanelTab(i),
                child: Container(
                  alignment: Alignment.center,
                  decoration: BoxDecoration(
                    border: Border(
                      bottom: BorderSide(
                        color: controller.leftPanelTabIndex == i
                            ? StudioColors.violet
                            : Colors.transparent,
                        width: 2,
                      ),
                    ),
                  ),
                  child: Text(
                    _tabs[i],
                    style: TextStyle(
                      fontSize: 10,
                      fontWeight: FontWeight.bold,
                      color: controller.leftPanelTabIndex == i
                          ? Colors.white
                          : StudioColors.textMuted,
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

class _LogPanel extends StatelessWidget {
  const _LogPanel({required this.controller});
  final StudioController controller;

  @override
  Widget build(BuildContext context) {
    return Container(
      height: 160,
      decoration: const BoxDecoration(
        color: Color(0xFF0F0F11),
        border: Border(top: BorderSide(color: StudioColors.border)),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
            color: StudioColors.surface,
            child: const Text(
              'SYSTEM LOGS',
              style: TextStyle(
                fontSize: 10,
                fontWeight: FontWeight.bold,
                letterSpacing: 0.8,
              ),
            ),
          ),
          Expanded(
            child: ListView.builder(
              padding: const EdgeInsets.all(8),
              itemCount: controller.logs.length,
              itemBuilder: (_, i) => Text(
                controller.logs[i],
                style: const TextStyle(
                  fontFamily: 'monospace',
                  fontSize: 10,
                  color: Color(0xFF10B981),
                ),
              ),
            ),
          ),
        ],
      ),
    );
  }
}
