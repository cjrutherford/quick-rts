import 'package:flutter/material.dart';

import '../../engine/game_engine.dart';
import '../../state/radio.dart';
import '../../state/studio_controller.dart';
import '../shared.dart';
import 'portraits.dart';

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
        return Stack(
          fit: StackFit.expand,
          children: [
            Positioned(
              top: compact ? 12 : 20,
              left: compact ? 12 : 20,
              child: ObjectiveTracker(
                key: ValueKey(c.missionId),
                controller: c,
                availableHeight: box.maxHeight - (call == null ? 60 : 190),
              ),
            ),
            if (moment != null &&
                (beside || box.maxHeight >= 590) &&
                (!c.tutorial.active || box.maxWidth >= 1040))
              Positioned(
                top: beside ? 12 : 300,
                left: beside ? 280 : 8,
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
              left: 10,
              right: 10,
              bottom: 10,
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                mainAxisSize: MainAxisSize.min,
                children: [
                  if (reply != null) IgnorePointer(child: _ReplyChip(reply)),
                  if (call != null)
                    _Arrive(
                      key: ObjectKey(call),
                      child: RadioCard(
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
  const RadioCard({required this.call, required this.uniform, this.onDismiss, super.key});

  final RadioCall call;
  final Color uniform;
  final VoidCallback? onDismiss;

  @override
  Widget build(BuildContext context) {
    final edge = speakerColour(call);
    final card = Container(
      width: 370,
      padding: const EdgeInsets.all(8),
      decoration: BoxDecoration(
        color: const Color(0xe6081019),
        borderRadius: BorderRadius.circular(6),
        border: Border.all(color: edge.withValues(alpha: .55)),
        boxShadow: const [BoxShadow(blurRadius: 14, color: Colors.black54)],
      ),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Portrait(speaker: call.speaker, uniform: uniform),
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
                      call.speaker,
                      style: TextStyle(
                        fontFamily: 'PlexCondensed',
                        fontSize: 15,
                        color: edge,
                      ),
                    ),
                    Text(
                      call.role,
                      style: const TextStyle(fontSize: 11, color: StudioColors.textMuted),
                    ),
                  ],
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
