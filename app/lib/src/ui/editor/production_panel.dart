import 'package:flutter/material.dart';

import '../../rust/bridge.dart/api.dart';
import '../../state/studio_controller.dart';
import '../insignia.dart';
import '../shared.dart';

/// Type scale for the economy panel, matching the density of the other panels.
abstract final class _S {
  static const label = TextStyle(
    fontSize: 10,
    fontWeight: FontWeight.bold,
    letterSpacing: 0.8,
    color: StudioColors.teal,
  );
  static const value = TextStyle(fontSize: 13, color: StudioColors.textPrimary);
  static const caption = TextStyle(fontSize: 11, color: StudioColors.textMuted);
}

/// Economy panel: supply, production queues, and structure placement.
///
/// Reads everything the controller already polls at 5 Hz. Nothing here calls the
/// engine directly, so a paused idle studio still costs no round trips.
class ProductionPanel extends StatelessWidget {
  const ProductionPanel({required this.controller, super.key});

  final StudioController controller;

  @override
  Widget build(BuildContext context) {
    final selected = controller.selectedUnits.map((u) => u.id).toSet();
    final trainers = <BuildingState>[];
    final others = <BuildingState>[];
    BuildingState? focus;
    for (final building in controller.buildings) {
      if (controller.productionOptionsForDef(building.defId).isEmpty) {
        others.add(building);
      } else if (focus == null && selected.contains(building.entityBits)) {
        focus = building;
      } else {
        trainers.add(building);
      }
    }
    if (controller.isGameMode) {
      return _GameProduction(
        key: ValueKey(focus?.entityBits),
        controller: controller,
        buildings: [?focus, ...trainers, ...others],
      );
    }
    return ListView(
      // Bring a newly selected producer into view even after scrolling to Build.
      key: ValueKey(focus?.entityBits),
      padding: const EdgeInsets.all(10),
      children: [
        ProductionSupply(controller: controller),
        for (final option in controller.buildableStructures)
          if (_economyShortcut(option))
            _StructureButton(controller: controller, option: option),
        if (controller.isPlacingStructure)
          Text(
            controller.pendingStructure!.defId == 'vanguard_refinery'
                ? 'Click a free Aether Rift to extract automatically. Right-click cancels.'
                : 'Click open ground to build. Right-click cancels.',
            style: _S.caption,
          ),
        const SizedBox(height: 10),
        if (controller.selectedUnits.any((u) => u.defId == 'vanguard_worker'))
          const Padding(
            padding: EdgeInsets.only(bottom: 10),
            child: Text(
              'Right-click a gold deposit to keep hauling gold to a Refinery.',
              style: _S.caption,
            ),
          ),
        Text('RECRUIT UNITS', style: _S.label),
        const SizedBox(height: 6),
        if (focus == null && trainers.isEmpty)
          Text('Build a production structure to train units.', style: _S.caption),
        if (focus != null)
          _BuildingCard(controller: controller, building: focus, selected: true),
        for (final b in trainers)
          Padding(
            padding: const EdgeInsets.only(top: 6),
            child: _BuildingCard(controller: controller, building: b),
          ),
        const SizedBox(height: 10),
        _BuildSection(controller: controller),
        if (others.isNotEmpty) ...[
          const SizedBox(height: 10),
          Text('STRUCTURES', style: _S.label),
          for (final b in others)
            Padding(
              padding: const EdgeInsets.only(top: 6),
              child: _BuildingCard(controller: controller, building: b),
            ),
        ],
      ],
    );
  }
}

class _GameProduction extends StatefulWidget {
  const _GameProduction({super.key, required this.controller, required this.buildings});
  final StudioController controller;
  final List<BuildingState> buildings;

  @override
  State<_GameProduction> createState() => _GameProductionState();
}

class _GameProductionState extends State<_GameProduction> {
  BigInt? active;

  @override
  Widget build(BuildContext context) {
    final c = widget.controller;
    final buildings = widget.buildings;
    final b =
        buildings.where((item) => item.entityBits == active).firstOrNull ??
        buildings.firstOrNull;
    final options = b == null
        ? const <ProductionOption>[]
        : c.productionOptionsForDef(b.defId);
    final placing = c.pendingStructure;
    return Row(
      children: [
        Expanded(
          flex: 6,
          child: Padding(
            padding: const EdgeInsets.fromLTRB(10, 4, 10, 4),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                if (b != null)
                  Row(
                    children: [
                      Expanded(
                        child: DropdownButtonHideUnderline(
                          child: DropdownButton<BigInt>(
                            isExpanded: true,
                            isDense: true,
                            value: b.entityBits,
                            dropdownColor: StudioColors.panel,
                            style: _S.value,
                            iconEnabledColor: StudioColors.teal,
                            items: [
                              for (final (index, item) in buildings.indexed)
                                DropdownMenuItem(
                                  value: item.entityBits,
                                  child: Insignia.label(
                                    item.defId,
                                    Text(
                                      '${index + 1}   ${item.name}${item.queued.isEmpty ? "" : "  •  ${item.queued.length} queued"}',
                                      maxLines: 1,
                                      overflow: TextOverflow.ellipsis,
                                    ),
                                  ),
                                ),
                            ],
                            onChanged: (id) => setState(() => active = id),
                          ),
                        ),
                      ),
                      Text('${b.hp.round()}/${b.maxHp.round()}', style: _S.caption),
                      IconButton(
                        visualDensity: VisualDensity.compact,
                        tooltip: 'Demolish ${b.name}',
                        onPressed: () => c.demolish(b),
                        icon: const Icon(
                          Icons.delete_outline,
                          size: 16,
                          color: StudioColors.textMuted,
                        ),
                      ),
                    ],
                  ),
                Expanded(
                  child: b == null || options.isEmpty
                      ? Center(
                          child: Text(
                            b == null
                                ? 'Build a production structure to train units.'
                                : 'No recruitment at this structure.',
                            style: _S.caption,
                          ),
                        )
                      : _OptionGrid(options: options, producer: b, controller: c),
                ),
                SizedBox(
                  height: 40,
                  child: b != null && b.queued.isNotEmpty
                      ? Row(
                          children: [
                            Tooltip(
                              message: b.queued.map((item) => item.name).join(' → '),
                              child: Text('×${b.queued.length}  ', style: _S.label),
                            ),
                            Expanded(
                              child: _QueueRow(
                                controller: c,
                                building: b,
                                item: b.queued.first,
                              ),
                            ),
                          ],
                        )
                      : Align(
                          alignment: Alignment.centerLeft,
                          child: Text(
                            options.isEmpty
                                ? ''
                                : c.selectedUnits.any((u) => u.id == b?.entityBits)
                                ? 'Right-click terrain to set a rally point'
                                : 'Queue empty  ·  Select the building on the map to set a rally point',
                            maxLines: 2,
                            overflow: TextOverflow.ellipsis,
                            style: _S.caption,
                          ),
                        ),
                ),
              ],
            ),
          ),
        ),
        const VerticalDivider(width: 1),
        Expanded(
          flex: 5,
          child: Padding(
            padding: const EdgeInsets.fromLTRB(10, 10, 10, 6),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                const SectionHeader('Build structures'),
                const SizedBox(height: 6),
                Expanded(
                  child: _OptionGrid(options: c.buildableStructures, controller: c),
                ),
                Text(
                  placing != null
                      ? placing.defId == 'vanguard_refinery'
                            ? 'Place on a cyan rift to extract Aether · Esc cancels'
                            : 'Choose open ground · Esc cancels'
                      : c.selectedUnits.any((u) => u.defId == 'vanguard_worker')
                      ? 'Right-click gold · Repairs nearby allies automatically'
                      : 'Aether · Build a Refinery on a cyan rift',
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: _S.caption,
                ),
              ],
            ),
          ),
        ),
      ],
    );
  }
}

class _OptionGrid extends StatelessWidget {
  const _OptionGrid({required this.options, required this.controller, this.producer});
  final List<ProductionOption> options;
  final StudioController controller;
  final BuildingState? producer;

  @override
  Widget build(BuildContext context) => LayoutBuilder(
    builder: (context, bounds) {
      final c = controller;
      final b = producer;
      final columns = options.length <= 4
          ? (bounds.maxWidth >= 232 ? 2 : 1)
          : (bounds.maxWidth / 128).floor().clamp(1, 3);
      return GridView.count(
        key: ValueKey(b?.entityBits),
        padding: EdgeInsets.zero,
        crossAxisCount: columns,
        mainAxisExtent: b == null ? 43 : 51,
        mainAxisSpacing: 4,
        crossAxisSpacing: 4,
        children: [
          for (final o in options)
            Builder(
              builder: (_) {
                final active = b == null && c.pendingStructure?.defId == o.defId;
                final funds =
                    c.playerGold >= o.costGold && c.playerAether >= o.costAether;
                final supply =
                    b == null || o.supply <= c.supply.remaining || o.supply == 0;
                final enabled = b == null || (funds && supply);
                final action = b?.defId == 'vanguard_lab' ? 'Research' : 'Train';
                final name = o.defId == 'vanguard_refinery'
                    ? 'Refinery · Aether'
                    : o.name.replaceFirst('Vanguard ', '');
                final cost =
                    '${o.costGold}g${o.costAether > 0 ? "  ·  ${o.costAether}a" : ""}${o.supply > 0 ? "  ·  ${b == null ? "+" : ""}${o.supply} supply" : ""}';
                return Tooltip(
                  message:
                      '${b == null ? "Build" : action} $name  ·  $cost  ·  ${o.buildTime.round()}s${!funds
                          ? "  ·  Insufficient resources"
                          : !supply
                          ? "  ·  Supply cap"
                          : ""}',
                  child: Material(
                    color: active ? StudioColors.violetWash : StudioColors.surface,
                    shape: RoundedRectangleBorder(
                      borderRadius: BorderRadius.circular(5),
                      side: BorderSide(
                        color: active ? StudioColors.teal : StudioColors.border,
                      ),
                    ),
                    child: InkWell(
                      onTap: !enabled
                          ? null
                          : () {
                              if (b != null) {
                                c.queueUnit(b, o);
                              } else if (active) {
                                c.cancelPlacingStructure();
                              } else {
                                c.beginPlacingStructure(o);
                              }
                            },
                      child: Padding(
                        padding: const EdgeInsets.symmetric(horizontal: 6),
                        child: Align(
                          alignment: Alignment.centerLeft,
                          child: Insignia.label(
                            o.defId,
                            Column(
                              mainAxisSize: MainAxisSize.min,
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: [
                                Text(
                                  b == null ? name : '$action $name',
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                  style: TextStyle(
                                    fontSize: 11,
                                    fontWeight: FontWeight.w600,
                                    color: enabled
                                        ? Colors.white
                                        : StudioColors.textMuted,
                                  ),
                                ),
                                Text(
                                  cost,
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                  style: TextStyle(
                                    fontSize: 10,
                                    color: funds && supply
                                        ? StudioColors.teal
                                        : StudioColors.amber,
                                  ),
                                ),
                              ],
                            ),
                            enabled: enabled,
                          ),
                        ),
                      ),
                    ),
                  ),
                );
              },
            ),
        ],
      );
    },
  );
}

class ProductionSupply extends StatelessWidget {
  const ProductionSupply({required this.controller, super.key});

  final StudioController controller;

  @override
  Widget build(BuildContext context) {
    final s = controller.supply;
    final blocked = s.remaining <= 0;

    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 8),
      decoration: BoxDecoration(
        color: StudioColors.panel,
        borderRadius: BorderRadius.circular(6),
        border: Border.all(color: blocked ? StudioColors.amber : StudioColors.border),
      ),
      child: Wrap(
        alignment: WrapAlignment.spaceBetween,
        crossAxisAlignment: WrapCrossAlignment.center,
        spacing: 6,
        children: [
          Text('Supply', style: _S.label),
          Text(
            '${s.used} / ${s.cap}',
            style: _S.value.copyWith(
              color: blocked ? StudioColors.amber : StudioColors.textPrimary,
            ),
          ),
          if (blocked)
            Text('at cap', style: _S.caption)
          else
            Text('${s.remaining} free', style: _S.caption),
        ],
      ),
    );
  }
}

bool _economyShortcut(ProductionOption option) =>
    option.defId == 'vanguard_supply_depot' || option.defId == 'vanguard_refinery';

/// Structures the player can place, with live affordability.
class _BuildSection extends StatelessWidget {
  const _BuildSection({required this.controller});

  final StudioController controller;

  @override
  Widget build(BuildContext context) {
    final options = controller.buildableStructures.where((o) => !_economyShortcut(o));
    if (options.isEmpty) {
      return const SizedBox.shrink();
    }

    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text('BUILD', style: _S.label),
        const SizedBox(height: 6),
        Wrap(
          spacing: 6,
          runSpacing: 6,
          children: [
            for (final option in options)
              _StructureButton(controller: controller, option: option),
          ],
        ),
      ],
    );
  }
}

class _StructureButton extends StatelessWidget {
  const _StructureButton({required this.controller, required this.option});

  final StudioController controller;
  final ProductionOption option;

  @override
  Widget build(BuildContext context) {
    final active = controller.pendingStructure?.defId == option.defId;
    // Affordable is a UI hint; the engine has the final say and reports the
    // exact reason on refusal, so this only decides whether to warn early.
    final affordable =
        controller.playerGold >= option.costGold &&
        controller.playerAether >= option.costAether;

    return Semantics(
      button: true,
      selected: active,
      label: 'Build ${option.name}',
      child: Tooltip(
        message: affordable
            ? '${option.costGold}g'
                  '${option.costAether > 0 ? ' + ${option.costAether} aether' : ''}'
                  '${option.supply > 0 ? ' · +${option.supply} supply' : ''}'
            : 'Needs ${option.costGold}g'
                  '${option.costAether > 0 ? ' + ${option.costAether} aether' : ''}',
        child: OutlinedButton(
          onPressed: () => active
              ? controller.cancelPlacingStructure()
              : controller.beginPlacingStructure(option),
          style: OutlinedButton.styleFrom(
            padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
            foregroundColor: active ? StudioColors.violet : StudioColors.textPrimary,
            side: BorderSide(
              color: active
                  ? StudioColors.violet
                  : affordable
                  ? StudioColors.border
                  : StudioColors.amber.withValues(alpha: 0.6),
            ),
          ),
          child: Insignia.label(
            option.defId,
            Text(
              "${active ? 'Placing' : 'Build'} ${option.name.replaceFirst('Vanguard ', '')}"
              "${option.supply > 0 ? ' +${option.supply} supply' : ''}"
              ' · ${option.costGold}g'
              "${option.costAether > 0 ? ' + ${option.costAether}a' : ''}",
              style: TextStyle(
                fontSize: 11,
                color: active ? StudioColors.teal : StudioColors.textPrimary,
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _BuildingCard extends StatelessWidget {
  const _BuildingCard({
    required this.controller,
    required this.building,
    this.selected = false,
  });

  final bool selected;

  final StudioController controller;
  final BuildingState building;

  @override
  Widget build(BuildContext context) {
    final options = controller.productionOptionsForDef(building.defId);
    final queue = building.queued;

    return Container(
      decoration: BoxDecoration(
        color: StudioColors.panel,
        borderRadius: BorderRadius.circular(6),
        border: Border.all(color: selected ? StudioColors.teal : StudioColors.border),
      ),
      padding: const EdgeInsets.all(8),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              Expanded(
                child: Insignia.label(
                  building.defId,
                  Text(building.name, style: _S.value, overflow: TextOverflow.ellipsis),
                ),
              ),
              if (building.maxHp > 0)
                Text(
                  '${building.hp.round()}/${building.maxHp.round()}',
                  style: _S.caption,
                ),
            ],
          ),
          if (options.isNotEmpty)
            Padding(
              padding: const EdgeInsets.symmetric(vertical: 6),
              child: Text(
                selected && controller.selectedProducers.isNotEmpty
                    ? building.rallyX == null
                          ? 'Recruits exit here. Right-click open ground to set a rally flag.'
                          : 'Recruits walk to the flag. Right-click to move it.'
                    : 'Select this building on the map to set its rally point.',
                style: _S.caption.copyWith(
                  color: selected ? StudioColors.amber : StudioColors.textMuted,
                ),
              ),
            ),
          if (queue.isNotEmpty) ...[
            const SizedBox(height: 6),
            for (final item in queue)
              _QueueRow(controller: controller, building: building, item: item),
            const SizedBox(height: 4),
          ],
          if (options.isNotEmpty)
            Wrap(
              spacing: 6,
              runSpacing: 6,
              children: [
                for (final option in options)
                  _TrainButton(
                    controller: controller,
                    building: building,
                    option: option,
                  ),
              ],
            ),
          Align(
            alignment: Alignment.centerRight,
            child: IconButton(
              onPressed: () => controller.demolish(building),
              icon: const Icon(Icons.delete_outline, size: 16),
              color: StudioColors.amber,
              tooltip: 'Demolish ${building.name}',
            ),
          ),
        ],
      ),
    );
  }
}

class _QueueRow extends StatelessWidget {
  const _QueueRow({required this.controller, required this.building, required this.item});

  final StudioController controller;
  final BuildingState building;
  final QueueEntry item;

  @override
  Widget build(BuildContext context) {
    // The head of the queue is the one being built, so its bar reads as
    // progress toward completion rather than time remaining.
    final isHead = item == building.queued.first;
    final fraction = item.buildTime <= 0
        ? 0.0
        : (1.0 - item.remaining / item.buildTime).clamp(0.0, 1.0);

    return Padding(
      padding: const EdgeInsets.only(bottom: 4),
      child: Row(
        children: [
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(item.name, style: _S.caption),
                const SizedBox(height: 2),
                ClipRRect(
                  borderRadius: BorderRadius.circular(2),
                  child: LinearProgressIndicator(
                    value: isHead ? fraction : 0.0,
                    minHeight: 3,
                    backgroundColor: StudioColors.border,
                    valueColor: const AlwaysStoppedAnimation(StudioColors.violet),
                  ),
                ),
              ],
            ),
          ),
          IconButton(
            onPressed: () => controller.cancelQueuedUnit(building),
            icon: const Icon(Icons.close, size: 14),
            tooltip: 'Cancel ${item.name}',
            visualDensity: VisualDensity.compact,
          ),
        ],
      ),
    );
  }
}

class _TrainButton extends StatelessWidget {
  const _TrainButton({
    required this.controller,
    required this.building,
    required this.option,
  });

  final StudioController controller;
  final BuildingState building;
  final ProductionOption option;

  @override
  Widget build(BuildContext context) {
    final gold = controller.playerGold;
    final aether = controller.playerAether;
    final affordable = gold >= option.costGold && aether >= option.costAether;
    final supplyOk = option.supply == 0 || controller.supply.remaining >= option.supply;

    // Disabled rather than hidden: the player can see the unit exists and learn
    // what is missing instead of wondering where the button went.
    final reason = !affordable
        ? 'needs ${option.costGold}g'
              '${option.costAether > 0 ? ' + ${option.costAether} aether' : ''}'
        : !supplyOk
        ? 'needs ${option.supply} supply'
        : '';

    return Semantics(
      button: true,
      enabled: affordable && supplyOk,
      label: 'Train ${option.name}',
      child: Tooltip(
        message: reason.isEmpty
            ? '${option.costGold}g · ${option.buildTime.round()}s'
                  '${option.supply > 0 ? ' · ${option.supply} supply' : ''}'
            : reason,
        child: TextButton(
          onPressed: affordable && supplyOk
              ? () => controller.queueUnit(building, option)
              : null,
          style: TextButton.styleFrom(
            padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
            minimumSize: Size.zero,
            tapTargetSize: MaterialTapTargetSize.shrinkWrap,
          ),
          child: Insignia.label(
            option.defId,
            Text(
              'Train ${option.name.replaceFirst('Vanguard ', '')} · ${option.costGold}g'
              "${option.costAether > 0 ? ' + ${option.costAether} aether' : ''}"
              "${option.supply > 0 ? ' · ${option.supply} supply' : ''}",
              style: const TextStyle(fontSize: 12),
            ),
            enabled: affordable && supplyOk,
          ),
        ),
      ),
    );
  }
}
