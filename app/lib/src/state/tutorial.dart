import 'package:flutter/foundation.dart';

/// Things the player can do that the tutorial watches for.
enum TutorialEvent {
  /// Camera moved by WASD / arrows / screen edge / middle-drag / Space+drag.
  cameraPan,

  /// Mouse-wheel (or Shift+Z) zoom.
  cameraZoom,

  /// Click-select of a unit.
  select,

  /// Left-drag box select.
  boxSelect,

  /// Right-click on open ground with units selected.
  move,

  /// Right-click on an enemy with units selected.
  attackOrder,

  /// Ctrl+1..9.
  assignGroup,

  /// 1..9.
  recallGroup,

  /// F3 then left-click.
  attackMove,

  /// F1.
  stop,

  /// F2.
  hold,

  /// Order a Harvester to gather gold or a Refinery to extract Aether.
  gather,

  /// A structure was placed from the BUILD panel.
  placeStructure,

  /// A unit was queued at a production building.
  trainUnit,

  /// Space (jump to last alert).
  alertJump,

  /// Click on the minimap.
  minimapJump,
}

/// One key or mouse input shown as a keycap on the coach card.
class TutorialChip {
  const TutorialChip(this.label, this.action);

  /// What is printed on the keycap, e.g. `Ctrl + 1` or `Right-click`.
  final String label;

  /// What it does, e.g. `assign control group`.
  final String action;
}

class TutorialStep {
  const TutorialStep({
    required this.id,
    required this.title,
    required this.body,
    this.chips = const [],
    this.completesOn = const {},
  });

  final String id;
  final String title;
  final String body;
  final List<TutorialChip> chips;

  /// Any of these events completes the step. Empty means a manual step that
  /// only the Next button advances.
  final Set<TutorialEvent> completesOn;

  bool get isManual => completesOn.isEmpty;
}

/// The "Basic Training" coach: an ordered list of steps that advance when the
/// player performs the thing the step describes.
///
/// Pure Dart. The game code reports what happened through [observe]; this class
/// never touches the engine.
class TutorialCoach extends ChangeNotifier {
  TutorialCoach({this.onDone, List<TutorialStep>? steps})
    : steps = List.unmodifiable(steps ?? defaultSteps);

  /// Called once when the tutorial ends by finishing or skipping, so the owner
  /// can remember that it need not be offered again.
  final VoidCallback? onDone;

  final List<TutorialStep> steps;

  bool _active = false;
  int _index = 0;
  TutorialStep? _lastCompleted;
  int _completions = 0;

  bool get active => _active;
  int get currentIndex => _index;
  TutorialStep get current => steps[_index];

  /// The step finished most recently by an event or Next, for the checkmark.
  TutorialStep? get lastCompleted => _lastCompleted;

  /// Increments on every completed step so the UI can detect a new one.
  int get completions => _completions;

  /// Begin (or restart) from step one.
  void restart() {
    _active = true;
    _index = 0;
    _lastCompleted = null;
    notifyListeners();
  }

  /// Hide without recording completion (e.g. a different mission started).
  void deactivate() {
    if (!_active) return;
    _active = false;
    notifyListeners();
  }

  /// Report that the player did something.
  void observe(TutorialEvent e) {
    if (!_active) return;
    final step = current;
    if (step.isManual || !step.completesOn.contains(e)) return;
    _advance();
  }

  /// Manual advance: the Next button (also skips an event step).
  void next() {
    if (!_active) return;
    _advance();
  }

  /// Skip the whole tutorial. Counts as done.
  void skip() {
    if (!_active) return;
    _active = false;
    notifyListeners();
    onDone?.call();
  }

  void dismiss() => skip();

  void _advance() {
    _lastCompleted = current;
    _completions++;
    if (_index + 1 >= steps.length) {
      _active = false;
      notifyListeners();
      onDone?.call();
      return;
    }
    _index++;
    notifyListeners();
  }

  static const List<TutorialStep> defaultSteps = [
    TutorialStep(
      id: 'welcome',
      title: 'Welcome, Commander',
      body:
          'The objectives in the top-left say what the mission needs. Press O '
          'to see why each one matters, or to hide them. This short training covers camera, selection, orders and '
          'economy. Press Next to begin.',
    ),
    TutorialStep(
      id: 'pan',
      title: 'Move the camera',
      body:
          'Hold W, A, S, D or the arrow keys to pan. You can also push the '
          'mouse to the edge of the map, or drag with the middle mouse button '
          '(or hold Space and left-drag).',
      chips: [
        TutorialChip('W A S D', 'pan'),
        TutorialChip('Arrow keys', 'pan'),
        TutorialChip('Middle-drag', 'pan'),
      ],
      completesOn: {TutorialEvent.cameraPan},
    ),
    TutorialStep(
      id: 'zoom',
      title: 'Zoom',
      body:
          'Scroll the mouse wheel to zoom in and out at the cursor. Shift+Z '
          'zooms out, F5 toggles the whole-map view, F4 centres the camera.',
      chips: [
        TutorialChip('Mouse wheel', 'zoom at cursor'),
        TutorialChip('Shift + Z', 'zoom out'),
        TutorialChip('F5', 'whole map'),
      ],
      completesOn: {TutorialEvent.cameraZoom},
    ),
    TutorialStep(
      id: 'select',
      title: 'Select a unit',
      body:
          'Left-click one of your units to select it. Double-click a unit to '
          'select every unit of that type on screen.',
      chips: [
        TutorialChip('Left-click', 'select unit'),
        TutorialChip('Double-click', 'select all of type'),
      ],
      completesOn: {TutorialEvent.select},
    ),
    TutorialStep(
      id: 'box',
      title: 'Box select',
      body:
          'Left-click and drag on the ground to draw a box around several '
          'units. Hold Shift to add to your selection, or Ctrl+click a unit '
          'to remove it.',
      chips: [
        TutorialChip('Left-drag', 'box select'),
        TutorialChip('Shift + click/drag', 'add to selection'),
        TutorialChip('Ctrl + click', 'remove from selection'),
      ],
      completesOn: {TutorialEvent.boxSelect},
    ),
    TutorialStep(
      id: 'move',
      title: 'Move units',
      body: 'With units selected, right-click on the ground to send them there.',
      chips: [TutorialChip('Right-click ground', 'move')],
      completesOn: {TutorialEvent.move},
    ),
    TutorialStep(
      id: 'groups',
      title: 'Control groups',
      body:
          'With units selected, press Ctrl+1 to save them as group 1. Then '
          'press 1 to select the group again; double-tap 1 to centre the '
          'camera on it. Groups 1 to 9 work the same way.',
      chips: [
        TutorialChip('Ctrl + 1', 'assign group'),
        TutorialChip('1', 'recall group'),
        TutorialChip('1 1', 'recall and centre'),
      ],
      completesOn: {TutorialEvent.recallGroup},
    ),
    TutorialStep(
      id: 'attack',
      title: 'Attack',
      body:
          'Press F3, then left-click the ground: your units advance there and '
          'fight anything they meet. Or right-click an enemy unit to attack '
          'it directly.',
      chips: [
        TutorialChip('F3 + left-click', 'attack-move'),
        TutorialChip('Right-click enemy', 'attack'),
      ],
      completesOn: {TutorialEvent.attackMove, TutorialEvent.attackOrder},
    ),
    TutorialStep(
      id: 'stop_hold',
      title: 'Stop and hold',
      body:
          'F1 stops selected units. F2 makes them hold position: they stay put '
          'and only fire at what comes in range. Select units and press one.',
      chips: [TutorialChip('F1', 'stop'), TutorialChip('F2', 'hold position')],
      completesOn: {TutorialEvent.stop, TutorialEvent.hold},
    ),
    TutorialStep(
      id: 'gather',
      title: 'Gather resources',
      body:
          'Select a Harvester and right-click a gold deposit. It keeps hauling '
          'gold to a Refinery until the deposit runs out or you give another '
          'order. Harvesters repair nearby allies automatically. Click the Aether counter to find a rift and build a Refinery on it.',
      chips: [TutorialChip('Right-click gold', 'gather')],
      completesOn: {TutorialEvent.gather},
    ),
    TutorialStep(
      id: 'build',
      title: 'Build a structure',
      body:
          'Choose a structure in the bottom panel. A ghost follows the '
          'cursor: left-click to place it, or press Esc to cancel.',
      chips: [
        TutorialChip('BUILD button', 'start placement'),
        TutorialChip('Left-click', 'place'),
        TutorialChip('Esc', 'cancel'),
      ],
      completesOn: {TutorialEvent.placeStructure},
    ),
    TutorialStep(
      id: 'train',
      title: 'Train a unit',
      body:
          'Select Headquarters to train Harvesters or a Barracks for troops. '
          'In the bottom panel, press Train to queue a unit. '
          'Check your gold, Aether and available supply.',
      chips: [
        TutorialChip('Left-click building', 'select'),
        TutorialChip('Train button', 'queue unit'),
      ],
      completesOn: {TutorialEvent.trainUnit},
    ),
    TutorialStep(
      id: 'alerts',
      title: 'Alerts and the minimap',
      body:
          'When something happens, press Space to jump the camera to the last '
          'alert. Left-click the minimap at the lower left to move the '
          'camera anywhere. Do either to continue (Skip step if no alert yet).',
      chips: [
        TutorialChip('Space', 'jump to last alert'),
        TutorialChip('Click minimap', 'move camera'),
      ],
      completesOn: {TutorialEvent.alertJump, TutorialEvent.minimapJump},
    ),
    TutorialStep(
      id: 'finish',
      title: 'Training complete',
      body:
          'You know the basics. Press F10 at any time for the full controls '
          'list, where you can also replay this training. Good luck.',
      chips: [TutorialChip('F10', 'controls list')],
    ),
  ];
}
