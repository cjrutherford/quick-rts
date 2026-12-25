import 'dart:async';

import 'package:flutter/material.dart';

import '../../state/studio_controller.dart';
import '../../state/tutorial.dart';
import '../shared.dart';

/// Styled keycap used by the coach card and the controls reference.
class KeyCap extends StatelessWidget {
  const KeyCap(this.label, {super.key});

  final String label;

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 3),
      decoration: BoxDecoration(
        color: StudioColors.surfaceAlt,
        borderRadius: BorderRadius.circular(4),
        border: Border.all(color: StudioColors.borderStrong),
        boxShadow: const [BoxShadow(color: Colors.black54, offset: Offset(0, 2))],
      ),
      child: Text(
        label,
        style: const TextStyle(
          color: Colors.white,
          fontSize: 11,
          fontWeight: FontWeight.bold,
          fontFamily: 'monospace',
        ),
      ),
    );
  }
}

/// Coach card drawn over the canvas while Basic Training is active.
class TutorialOverlay extends StatefulWidget {
  const TutorialOverlay({required this.controller, super.key});

  final StudioController controller;

  @override
  State<TutorialOverlay> createState() => _TutorialOverlayState();
}

class _TutorialOverlayState extends State<TutorialOverlay> {
  int _seenCompletions = 0;
  TutorialStep? _flash;
  Timer? _flashTimer;

  TutorialCoach get _coach => widget.controller.tutorial;

  @override
  void initState() {
    super.initState();
    _seenCompletions = _coach.completions;
    _coach.addListener(_onCoach);
  }

  @override
  void dispose() {
    _coach.removeListener(_onCoach);
    _flashTimer?.cancel();
    super.dispose();
  }

  void _onCoach() {
    if (_coach.completions != _seenCompletions) {
      _seenCompletions = _coach.completions;
      _flash = _coach.lastCompleted;
      _flashTimer?.cancel();
      _flashTimer = Timer(const Duration(milliseconds: 1600), () {
        if (mounted) setState(() => _flash = null);
      });
    }
    if (mounted) setState(() {});
  }

  @override
  Widget build(BuildContext context) {
    final c = widget.controller;
    if (!_coach.active || c.missionComplete || c.gameStatus != 'PLAYING') {
      return const SizedBox.shrink();
    }
    final step = _coach.current;
    final total = _coach.steps.length;
    return Positioned(
      top: 10,
      right: 12,
      width: 330,
      child: Material(
        color: Colors.transparent,
        child: Container(
          padding: const EdgeInsets.all(12),
          decoration: BoxDecoration(
            color: StudioColors.panel.withValues(alpha: 0.96),
            borderRadius: BorderRadius.circular(8),
            border: Border.all(color: StudioColors.borderStrong),
            boxShadow: const [BoxShadow(color: Colors.black54, blurRadius: 12)],
          ),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Row(
                children: [
                  Expanded(
                    child: Text(
                      'BASIC TRAINING · STEP ${_coach.currentIndex + 1}/$total',
                      style: const TextStyle(
                        color: StudioColors.teal,
                        fontSize: 10,
                        fontWeight: FontWeight.bold,
                        letterSpacing: 0.8,
                      ),
                    ),
                  ),
                  if (_flash != null)
                    Row(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        const Icon(
                          Icons.check_circle,
                          size: 14,
                          color: StudioColors.emerald,
                        ),
                        const SizedBox(width: 4),
                        Text(
                          _flash!.title,
                          style: const TextStyle(
                            color: StudioColors.emerald,
                            fontSize: 10,
                            fontWeight: FontWeight.bold,
                          ),
                        ),
                      ],
                    ),
                ],
              ),
              const SizedBox(height: 9),
              LinearProgressIndicator(
                value: (_coach.currentIndex + 1) / total,
                color: StudioColors.teal,
                backgroundColor: StudioColors.border,
                minHeight: 3,
              ),
              const SizedBox(height: 9),
              Text(
                step.title,
                style: const TextStyle(
                  color: Colors.white,
                  fontSize: 19,
                  fontFamily: 'PlexCondensed',
                  fontWeight: FontWeight.bold,
                ),
              ),
              const SizedBox(height: 6),
              Text(
                step.body,
                style: const TextStyle(
                  color: StudioColors.textPrimary,
                  fontSize: 13,
                  height: 1.45,
                ),
              ),
              if (step.chips.isNotEmpty) ...[
                const SizedBox(height: 10),
                for (final chip in step.chips)
                  Padding(
                    padding: const EdgeInsets.only(bottom: 5),
                    child: Row(
                      children: [
                        KeyCap(chip.label),
                        const SizedBox(width: 8),
                        Expanded(
                          child: Text(
                            chip.action,
                            style: const TextStyle(
                              color: StudioColors.textMuted,
                              fontSize: 11,
                            ),
                          ),
                        ),
                      ],
                    ),
                  ),
              ],
              const SizedBox(height: 6),
              Row(
                children: [
                  TextButton(
                    style: TextButton.styleFrom(foregroundColor: StudioColors.textMuted),
                    onPressed: _coach.skip,
                    child: const Text('Skip tutorial'),
                  ),
                  const Spacer(),
                  FilledButton(
                    onPressed: _coach.next,
                    style: FilledButton.styleFrom(
                      foregroundColor: step.isManual
                          ? StudioColors.sunken
                          : StudioColors.textPrimary,
                      backgroundColor: step.isManual
                          ? StudioColors.teal
                          : StudioColors.surfaceAlt,
                    ),
                    child: Text(
                      step.isManual
                          ? (_coach.currentIndex + 1 == total ? 'Finish' : 'Next')
                          : 'Skip step',
                    ),
                  ),
                ],
              ),
            ],
          ),
        ),
      ),
    );
  }
}
