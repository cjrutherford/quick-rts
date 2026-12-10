import 'player_save.dart';

/// Where a [PlayerSave] lives. Implementations must never throw: storage that
/// is unavailable degrades to "nothing saved" and a `false` from [save].
abstract class SaveStore {
  Future<PlayerSave> load();

  /// Returns whether the save reached durable storage.
  Future<bool> save(PlayerSave save);

  /// Short human description of the backing location, for logs/UI.
  String get description;
}

/// Session-only store: tests, and the fallback when real storage is blocked.
class MemorySaveStore implements SaveStore {
  MemorySaveStore([this._raw]);
  String? _raw;

  /// Raw stored document (for assertions).
  String? get raw => _raw;

  @override
  String get description => 'memory (not persisted)';

  @override
  Future<PlayerSave> load() async => PlayerSave.tryParse(_raw);

  @override
  Future<bool> save(PlayerSave save) async {
    _raw = save.encode();
    return true;
  }
}
