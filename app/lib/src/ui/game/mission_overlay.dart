import 'package:flutter/material.dart';

import '../../engine/game_engine.dart';
import '../../state/radio.dart';
import '../../state/studio_controller.dart';
import '../shared.dart';
import 'portraits.dart';
import 'iron_pass.dart';

/// Everything the mission says while it is being played.
///
/// The map is the game, so each piece keeps to an edge, stays see-through to
/// clicks where it can, and leaves once it has been read.
class MissionOverlay extends StatelessWidget {
  const MissionOverlay({required this.controller, super.key});

  final StudioController controller;

  @override
  Widget build(BuildContext context) {
    final c = controller;
    if (c.gameStatus != 'PLAYING') return const SizedBox.shrink();
    final moment = c.radio.moment;
    final call = c.radio.current;
    final reply = c.unitReply;
    return LayoutBuilder(
      builder: (_, box) {
        // Keep a separate column for the title beside the orders. On a phone
        // the tracker and radio already tell the story on very short fields.
        final beside = box.maxWidth >= 640;
        final compact = box.maxHeight < 410 || box.maxWidth < 640;
        final pilot = c.ironPassPilot && c.objectives.length == 4;
        final short = box.maxHeight < 360 || box.maxWidth < 530;
        final dispatch =
            c.storyChapter > 1 &&
            c.objectives.isNotEmpty &&
            (call == null || box.maxHeight > 370 || beside);
        return Stack(
          fit: StackFit.expand,
          children: [
            Positioned(
              top: compact ? 10 : 16,
              left: compact ? 12 : 20,
              child: Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  if (pilot) ...[
                    SizedBox(
                      width: short ? 235 : 264,
                      child: GateBoard(c, compact: short),
                    ),
                    const SizedBox(height: 6),
                  ],
                  if (dispatch) _FieldOrder(c, compact: short),
                  ObjectiveTracker(
                    key: ValueKey(c.missionId),
                    controller: c,
                    availableHeight:
                        box.maxHeight -
                        (pilot
                            ? 100
                            : dispatch
                            ? 82
                            : 0) -
                        (call == null ? 60 : 190),
                  ),
                ],
              ),
            ),
            if (moment != null &&
                (beside || box.maxHeight >= 590) &&
                (!c.tutorial.active || box.maxWidth >= 1040))
              Positioned(
                top: beside ? 12 : 300,
                left: beside ? 295 : 8,
                right: c.tutorial.active
                    ? 350
                    : box.maxWidth >= 1060
                    ? 280
                    : 8,
                child: IgnorePointer(
                  child: Align(
                    alignment: Alignment.topCenter,
                    child: _Arrive(
                      key: ObjectKey(moment),
                      child: MomentCard(moment, compact: compact),
                    ),
                  ),
                ),
              ),
            Positioned(
              left: (pilot || dispatch) && short && beside ? 286 : 10,
              right: 10,
              bottom: 10,
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                mainAxisSize: MainAxisSize.min,
                children: [
                  if (reply != null && (c.storyChapter == 0 || call == null))
                    IgnorePointer(child: _ReplyChip(reply)),
                  if (call != null)
                    _Arrive(
                      key: ObjectKey(call),
                      child: RadioCard(
                        pilot: c.storyChapter > 0,
                        call: call,
                        uniform: c.liveries.colour(0, StudioColors.cyan),
                        onDismiss: c.dismissRadio,
                      ),
                    ),
                ],
              ),
            ),
          ],
        );
      },
    );
  }
}

/// Keep the current actionable destination visible when the tracker is collapsed.
class _FieldOrder extends StatelessWidget {
  const _FieldOrder(this.controller, {required this.compact});
  final StudioController controller;
  final bool compact;

  @override
  Widget build(BuildContext context) {
    final c = controller;
    final markers = {
      for (final m in c.pendingMarkers)
        if (!m.optional) m.label: m,
    };
    final active = c.objectives.where((o) => !o.complete && o.detail != 'waiting');
    final destinations = active.where((o) => markers.containsKey(o.label));
    // An engineer has to lay both decks before the convoy can cross.
    final order =
        destinations.where((o) => o.fraction > 0).firstOrNull ??
        destinations.where((o) => o.label.startsWith('Harvester')).firstOrNull ??
        destinations.firstOrNull ??
        active.where((o) => !o.label.startsWith('Optional')).firstOrNull;
    if (order == null) return const SizedBox.shrink();
    final marker = markers[order.label];
    final speaker = RadioCall(order.reaction).speaker;
    return SizedBox(
      width: compact ? 235 : 264,
      child: Padding(
        padding: const EdgeInsets.only(bottom: 5),
        child: Material(
          color: const Color(0xf2081621),
          borderRadius: BorderRadius.circular(6),
          child: InkWell(
            canRequestFocus: false,
            onTap: marker == null ? null : () => c.locateObjective(marker),
            child: Padding(
              padding: const EdgeInsets.all(8),
              child: Row(
                children: [
                  if (!compact) ...[
                    Portrait(
                      speaker: speaker,
                      uniform: StudioColors.cyan,
                      size: 44,
                      illustrated: true,
                    ),
                    const SizedBox(width: 9),
                  ],
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        Text(
                          order.label,
                          maxLines: 2,
                          overflow: TextOverflow.ellipsis,
                          style: const TextStyle(
                            fontSize: 13,
                            height: 1.15,
                            fontWeight: FontWeight.bold,
                            color: Colors.white,
                          ),
                        ),
                        if (order.detail.isNotEmpty)
                          Text(
                            order.detail,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: const TextStyle(
                              fontSize: 11,
                              color: StudioColors.amber,
                            ),
                          ),
                        const SizedBox(height: 4),
                        LinearProgressIndicator(
                          value: order.fraction.clamp(0, 1),
                          minHeight: 3,
                          color: StudioColors.teal,
                        ),
                      ],
                    ),
                  ),
                  if (marker != null)
                    const Icon(Icons.my_location, size: 18, color: StudioColors.amber),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// Slides a card in once. Nothing loops, so an idle HUD costs no frames.
class _Arrive extends StatelessWidget {
  const _Arrive({required this.child, super.key});
  final Widget child;

  @override
  Widget build(BuildContext context) => TweenAnimationBuilder<double>(
    tween: Tween(begin: 0, end: 1),
    duration: const Duration(milliseconds: 260),
    curve: Curves.easeOutCubic,
    builder: (_, t, child) => Opacity(
      opacity: t,
      child: Transform.translate(offset: Offset(0, 12 * (1 - t)), child: child),
    ),
    child: child,
  );
}

const _glass = Color(0xb3081019);
const _shade = [Shadow(blurRadius: 4), Shadow(blurRadius: 2)];

/// Orders at a glance. The header steps through three sizes; the rows let
/// clicks through to the battlefield.
class ObjectiveTracker extends StatefulWidget {
  const ObjectiveTracker({
    required this.controller,
    this.availableHeight = 400,
    super.key,
  });
  final double availableHeight;
  @override
  State<ObjectiveTracker> createState() => _ObjectiveTrackerState();

  final StudioController controller;
}

class _ObjectiveTrackerState extends State<ObjectiveTracker> {
  int _page = 0;

  @override
  Widget build(BuildContext context) {
    final controller = widget.controller;
    final all = controller.objectives;
    if (all.isEmpty) return const SizedBox.shrink();
    final open = all.where((o) => !o.complete && o.detail != 'waiting');
    final detail = controller.objectiveDetail;
    final markers = {for (final m in controller.pendingMarkers) m.label: m};
    final reasons = detail == ObjectiveDetail.reasons;
    final capacity = ((widget.availableHeight - 45) / (reasons ? 115 : 55)).floor().clamp(
      1,
      reasons ? 2 : 3,
    );
    final pages = (open.length / capacity).ceil();
    final page = _page < pages ? _page : 0;
    final done = all.where((o) => o.complete).length;
    return ConstrainedBox(
      constraints: const BoxConstraints(maxWidth: 264),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        mainAxisSize: MainAxisSize.min,
        children: [
          Wrap(
            spacing: 4,
            runSpacing: 4,
            children: [
              Tooltip(
                message: switch (detail) {
                  ObjectiveDetail.chip => 'Show objectives (O)',
                  ObjectiveDetail.list => 'Show why they matter (O)',
                  ObjectiveDetail.reasons => 'Hide objectives (O)',
                },
                child: Material(
                  color: _glass,
                  borderRadius: BorderRadius.circular(4),
                  child: InkWell(
                    canRequestFocus: false,
                    borderRadius: BorderRadius.circular(4),
                    onTap: () {
                      _page = 0;
                      controller.cycleObjectives();
                    },
                    child: Padding(
                      padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
                      child: Row(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          const Icon(Icons.flag, size: 13, color: StudioColors.teal),
                          const SizedBox(width: 5),
                          Text(
                            'Objectives $done/${all.length}',
                            style: const TextStyle(
                              fontSize: 11.5,
                              fontWeight: FontWeight.w600,
                              color: StudioColors.textPrimary,
                            ),
                          ),
                          const SizedBox(width: 4),
                          Icon(
                            detail == ObjectiveDetail.reasons
                                ? Icons.expand_less
                                : Icons.expand_more,
                            size: 14,
                            color: StudioColors.textMuted,
                          ),
                        ],
                      ),
                    ),
                  ),
                ),
              ),
              if (detail != ObjectiveDetail.chip && pages > 1) ...[
                Tooltip(
                  message: 'Next objectives',
                  child: Material(
                    color: _glass,
                    borderRadius: BorderRadius.circular(4),
                    child: InkWell(
                      canRequestFocus: false,
                      onTap: () => setState(() => _page = (page + 1) % pages),
                      child: Padding(
                        padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 4),
                        child: Row(
                          mainAxisSize: MainAxisSize.min,
                          children: [
                            Text(
                              '${page + 1} / $pages',
                              style: const TextStyle(
                                color: StudioColors.textPrimary,
                                fontSize: 12,
                              ),
                            ),
                            const Icon(
                              Icons.chevron_right,
                              size: 15,
                              color: StudioColors.teal,
                            ),
                          ],
                        ),
                      ),
                    ),
                  ),
                ),
              ],
            ],
          ),
          if (detail != ObjectiveDetail.chip && open.isNotEmpty)
            Padding(
              padding: const EdgeInsets.only(top: 4),
              child: Stack(
                children: [
                  Positioned.fill(
                    child: IgnorePointer(
                      child: DecoratedBox(
                        decoration: BoxDecoration(
                          gradient: const LinearGradient(
                            colors: [_glass, Color(0x59081019)],
                          ),
                          borderRadius: BorderRadius.circular(4),
                        ),
                      ),
                    ),
                  ),
                  Padding(
                    padding: const EdgeInsets.fromLTRB(6, 5, 8, 6),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        for (final o in open.skip(page * capacity).take(capacity))
                          Row(
                            children: [
                              if (markers[o.label] case final marker?)
                                Tooltip(
                                  message: 'Locate ${o.label}',
                                  child: GestureDetector(
                                    behavior: HitTestBehavior.opaque,
                                    onTap: () => controller.locateObjective(marker),
                                    child: SizedBox.square(
                                      dimension: 24,
                                      child: Icon(
                                        Icons.my_location,
                                        size: 15,
                                        color: marker.optional
                                            ? StudioColors.teal
                                            : StudioColors.amber,
                                      ),
                                    ),
                                  ),
                                ),
                              Expanded(
                                child: IgnorePointer(
                                  child: _ObjectiveRow(
                                    o,
                                    reasons: detail == ObjectiveDetail.reasons,
                                  ),
                                ),
                              ),
                            ],
                          ),
                      ],
                    ),
                  ),
                ],
              ),
            ),
        ],
      ),
    );
  }
}

class _ObjectiveRow extends StatelessWidget {
  const _ObjectiveRow(this.objective, {required this.reasons});

  final ObjectiveView objective;
  final bool reasons;

  @override
  Widget build(BuildContext context) {
    final o = objective;
    // A truck in trouble needs a line of its own; a count fits beside the name.
    final urgent = o.detail.length > 16;
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 2.5),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        mainAxisSize: MainAxisSize.min,
        children: [
          Row(
            children: [
              Expanded(
                child: Text(
                  o.label,
                  maxLines: 2,
                  overflow: TextOverflow.ellipsis,
                  style: const TextStyle(
                    fontSize: 12,
                    fontWeight: FontWeight.w600,
                    color: StudioColors.textPrimary,
                    shadows: _shade,
                  ),
                ),
              ),
              if (o.detail.isNotEmpty && !urgent)
                Padding(
                  padding: const EdgeInsets.only(left: 6),
                  child: Text(
                    o.detail,
                    style: const TextStyle(
                      fontSize: 11,
                      color: StudioColors.textMuted,
                      fontFeatures: [FontFeature.tabularFigures()],
                      shadows: _shade,
                    ),
                  ),
                ),
            ],
          ),
          if (urgent)
            Text(
              o.detail,
              style: const TextStyle(
                fontSize: 11,
                fontWeight: FontWeight.w600,
                color: StudioColors.amber,
                shadows: _shade,
              ),
            ),
          if (reasons && o.stakes.isNotEmpty)
            Text(
              o.stakes,
              style: const TextStyle(
                fontSize: 11.5,
                height: 1.3,
                color: Color(0xffc5d2dc),
                shadows: _shade,
              ),
            ),
          if (o.fraction > 0)
            Padding(
              padding: const EdgeInsets.only(top: 2),
              child: LinearProgressIndicator(
                value: o.fraction.clamp(0.0, 1.0),
                minHeight: 2,
                backgroundColor: const Color(0x55385264),
                color: StudioColors.teal,
              ),
            ),
        ],
      ),
    );
  }
}

/// Somebody on the radio. Click it to send them away early.
class RadioCard extends StatelessWidget {
  const RadioCard({
    required this.call,
    required this.uniform,
    this.onDismiss,
    this.pilot = false,
    super.key,
  });
  final bool pilot;

  final RadioCall call;
  final Color uniform;
  final VoidCallback? onDismiss;

  @override
  Widget build(BuildContext context) {
    final kael = pilot && call.speaker == 'Archon Kael';
    final six = pilot && call.speaker == 'Convoy Lead';
    final edge = kael ? const Color(0xffdda9ff) : speakerColour(call);
    final card = Container(
      width: 370,
      padding: const EdgeInsets.all(8),
      decoration: BoxDecoration(
        color: kael ? const Color(0xf52c163f) : const Color(0xe6081019),
        borderRadius: BorderRadius.circular(6),
        border: Border.all(color: edge.withValues(alpha: .55)),
        boxShadow: const [BoxShadow(blurRadius: 14, color: Colors.black54)],
      ),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Portrait(
            speaker: call.speaker,
            uniform: uniform,
            illustrated: pilot,
            size: pilot ? 76 : 64,
          ),
          const SizedBox(width: 10),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Wrap(
                  spacing: 7,
                  crossAxisAlignment: WrapCrossAlignment.end,
                  children: [
                    Text(
                      six ? 'Driver Six' : call.speaker,
                      style: TextStyle(
                        fontFamily: 'PlexCondensed',
                        fontSize: 15,
                        color: edge,
                      ),
                    ),
                    Text(
                      kael
                          ? 'Ruler of the Glass City'
                          : six
                          ? 'Mobile hospital'
                          : call.role,
                      style: const TextStyle(fontSize: 11, color: StudioColors.textMuted),
                    ),
                  ],
                ),
                if (kael)
                  const Padding(
                    padding: EdgeInsets.symmetric(vertical: 4),
                    child: FittedBox(
                      fit: BoxFit.scaleDown,
                      child: Row(
                        children: [
                          Icon(Icons.castle, size: 15, color: Color(0xffdaaaff)),
                          Text(
                            '  CAPITAL   ',
                            style: TextStyle(
                              fontSize: 11,
                              color: Color(0xffdaaaff),
                              fontWeight: FontWeight.bold,
                            ),
                          ),
                          Icon(Icons.east, size: 18, color: StudioColors.amber),
                          Icon(
                            Icons.notifications_active,
                            size: 16,
                            color: StudioColors.amber,
                          ),
                          Text(
                            '  IRON PASS',
                            style: TextStyle(
                              fontSize: 11,
                              color: StudioColors.amber,
                              fontWeight: FontWeight.bold,
                            ),
                          ),
                        ],
                      ),
                    ),
                  ),
                const SizedBox(height: 2),
                Text(
                  call.text,
                  style: const TextStyle(
                    fontSize: 13.5,
                    height: 1.35,
                    color: StudioColors.textPrimary,
                  ),
                ),
              ],
            ),
          ),
        ],
      ),
    );
    if (onDismiss == null) return card;
    return Tooltip(
      message: 'Dismiss',
      child: GestureDetector(onTap: onDismiss, child: card),
    );
  }
}

/// A unit's own answer: small, brief, and never in the story's way.
class _ReplyChip extends StatelessWidget {
  const _ReplyChip(this.text);
  final String text;

  @override
  Widget build(BuildContext context) => Container(
    margin: const EdgeInsets.only(bottom: 6),
    padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
    decoration: BoxDecoration(color: _glass, borderRadius: BorderRadius.circular(4)),
    child: Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        const Icon(Icons.graphic_eq, size: 14, color: StudioColors.teal),
        const SizedBox(width: 6),
        Flexible(
          child: Text(
            text,
            maxLines: 2,
            overflow: TextOverflow.ellipsis,
            style: const TextStyle(fontSize: 12, color: StudioColors.textPrimary),
          ),
        ),
      ],
    ),
  );
}

class MomentCard extends StatelessWidget {
  const MomentCard(this.moment, {this.compact = false, super.key});
  final bool compact;
  final StoryMoment moment;

  @override
  Widget build(BuildContext context) {
    final accent = moment.won ? StudioColors.emerald : StudioColors.teal;
    return Container(
      constraints: const BoxConstraints(maxWidth: 500),
      padding: EdgeInsets.symmetric(horizontal: compact ? 20 : 48, vertical: 9),
      decoration: const BoxDecoration(
        gradient: LinearGradient(
          colors: [
            Color(0x00081019),
            Color(0xcc081019),
            Color(0xcc081019),
            Color(0x00081019),
          ],
          stops: [0, .2, .8, 1],
        ),
      ),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          Text(
            moment.kicker,
            style: TextStyle(
              fontSize: 11,
              fontWeight: FontWeight.bold,
              letterSpacing: 1.6,
              color: accent,
              shadows: _shade,
            ),
          ),
          Text(
            moment.title,
            maxLines: 2,
            overflow: TextOverflow.ellipsis,
            textAlign: TextAlign.center,
            style: const TextStyle(
              fontFamily: 'PlexCondensed',
              fontSize: 24,
              height: 1.15,
              color: Colors.white,
              shadows: _shade,
            ),
          ),
          Container(
            width: 56,
            height: 2,
            margin: const EdgeInsets.symmetric(vertical: 5),
            color: accent,
          ),
          if (!compact && moment.body.isNotEmpty)
            Text(
              moment.body,
              textAlign: TextAlign.center,
              style: const TextStyle(
                fontSize: 13,
                height: 1.35,
                color: StudioColors.textPrimary,
                shadows: _shade,
              ),
            ),
        ],
      ),
    );
  }
}

/// Everything said so far, for whoever was busy at the time.
Future<void> showRadioLog(BuildContext context, StudioController controller) =>
    showDialog<void>(
      context: context,
      builder: (context) => AlertDialog(
        backgroundColor: StudioColors.panel,
        title: const Text('Radio log'),
        content: SizedBox(
          width: 420,
          child: controller.radio.log.isEmpty
              ? const Text('Nobody has called yet.')
              : ListView(
                  shrinkWrap: true,
                  children: [
                    for (final call in controller.radio.log.reversed)
                      Padding(
                        padding: const EdgeInsets.only(bottom: 8),
                        child: RadioCard(
                          pilot: controller.storyChapter > 0,
                          call: call,
                          uniform: controller.liveries.colour(0, StudioColors.cyan),
                        ),
                      ),
                  ],
                ),
        ),
        actions: [
          TextButton(onPressed: () => Navigator.pop(context), child: const Text('Close')),
        ],
      ),
    );
