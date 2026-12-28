/// One line of story, as somebody said it.
class RadioCall {
  RadioCall(String raw) : this._(_tag.firstMatch(raw), raw);

  RadioCall._(RegExpMatch? tag, String raw)
    : speaker = tag?.group(1) ?? headquarters,
      text = (tag == null ? raw : raw.substring(tag.end)).trim();

  static final _tag = RegExp(r'^\[([^\]]+)\]\s*');
  static const headquarters = 'Field Command';

  final String speaker;
  final String text;

  /// Long enough to read while also running a battle.
  Duration get readingTime =>
      Duration(milliseconds: (2500 + text.length * 65).clamp(5000, 14000));

  String get role => switch (speaker) {
    'Scout Lyric' => 'Recon, Greycrest',
    'Commander Vance' => 'Vanguard Command',
    'Chief Rowan' => 'Combat Engineers',
    'Archon Kael' => 'Obsidian Citadel',
    'Brood-Seer' => 'Voice of the Swarm',
    'Convoy Lead' => 'Relief Column',
    headquarters => 'Battle alert',
    _ => 'Open channel',
  };

  bool get hostile => speaker == 'Archon Kael' || speaker == 'Brood-Seer';
  bool get alert => speaker == headquarters;
}

/// A title card: the mission opening, or an objective falling.
class StoryMoment {
  const StoryMoment({
    required this.kicker,
    required this.title,
    this.body = '',
    this.won = false,
  });

  final String kicker;
  final String title;
  final String body;
  final bool won;

  Duration get readingTime => Duration(
    milliseconds: (3000 + (title.length + body.length) * 45).clamp(4500, 9000),
  );
}

/// Shows story one line at a time so that two events in the same second do not
/// overwrite each other, and keeps what was said for the log.
class RadioDesk {
  RadioDesk({DateTime Function()? clock}) : _clock = clock ?? DateTime.now;

  final DateTime Function() _clock;
  final List<RadioCall> log = [];
  final List<RadioCall> _waiting = [];
  final List<StoryMoment> _moments = [];
  RadioCall? current;
  RadioCall? _speaking;
  final _pending = <RadioCall>{};

  // Log arrivals immediately, but let the sound device choose when a voiced
  // caption appears. Silent calls still use the normal reading timer.
  RadioCall reserve(String raw) {
    final call = RadioCall(raw);
    log.add(call);
    _pending.add(call);
    return call;
  }

  void started(RadioCall call) {
    if (!_pending.remove(call)) return;
    current = _speaking = call;
    _callSince = _clock();
  }

  void finished(RadioCall call) {
    if (_pending.remove(call)) _waiting.add(call); // Both audio paths failed.
    if (_speaking == call) {
      _speaking = null;
      if (current == call) current = null;
    }
    tick();
  }

  void cancelPlayback({bool muted = false}) {
    _speaking = null;
    _spokenOrder = null;
    if (muted) {
      _waiting.addAll(_pending);
      _moments.addAll(pendingOrders);
    }
    pendingOrders.clear();
    _pending.clear();
    tick();
  }

  final pendingOrders = <StoryMoment>{};
  StoryMoment? _spokenOrder;
  StoryMoment? moment;
  DateTime _callSince = DateTime(0);
  DateTime _momentSince = DateTime(0);

  /// With somebody else waiting, a line gives way after this long.
  static const _busy = Duration(milliseconds: 4500);

  void receive(String raw) {
    if (raw.trim().isEmpty) return;
    final call = RadioCall(raw);
    log.add(call);
    _waiting.add(call);
    tick();
  }

  void showOrder(StoryMoment order) {
    if (!pendingOrders.remove(order)) return;
    moment = _spokenOrder = order;
    _momentSince = _clock();
  }

  void finishOrder(StoryMoment order) {
    if (pendingOrders.remove(order)) announce(order);
    if (_spokenOrder == order) _spokenOrder = null;
    tick();
  }

  void announce(StoryMoment next) {
    _moments.add(next);
    tick();
  }

  void tick() {
    final now = _clock();
    final call = current;
    if (call != null && call != _speaking) {
      final limit = _waiting.isEmpty || call.readingTime < _busy
          ? call.readingTime
          : _busy;
      if (now.difference(_callSince) >= limit) current = null;
    }
    if (current == null && _waiting.isNotEmpty) {
      current = _waiting.removeAt(0);
      _callSince = now;
    }
    if (moment != null &&
        moment != _spokenOrder &&
        now.difference(_momentSince) >= moment!.readingTime) {
      moment = null;
    }
    if (moment == null && _moments.isNotEmpty) {
      moment = _moments.removeAt(0);
      _momentSince = now;
    }
  }

  void dismiss() {
    current = null;
    tick();
  }

  void clear() {
    current = null;
    moment = null;
    _speaking = null;
    _pending.clear();
    pendingOrders.clear();
    _spokenOrder = null;
    log.clear();
    _waiting.clear();
    _moments.clear();
  }
}
