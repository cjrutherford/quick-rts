import 'dart:io';

import 'player_save.dart';
import 'save_store_base.dart';

SaveStore createPlatformSaveStore() {
  // Never touch the real user profile from `flutter test`.
  if (Platform.environment.containsKey('FLUTTER_TEST')) return MemorySaveStore();
  return FileSaveStore(defaultSavePath());
}

/// Per-user save location:
/// Linux `$XDG_DATA_HOME` or `~/.local/share`, Windows `%APPDATA%`,
/// macOS `~/Library/Application Support`, under `quick-rts/save.json`.
String defaultSavePath({Map<String, String>? env, String? os}) {
  final e = env ?? Platform.environment;
  final system = os ?? Platform.operatingSystem;
  final home = e['HOME'] ?? e['USERPROFILE'] ?? '.';
  final String base;
  if (system == 'windows') {
    base = e['APPDATA'] ?? '$home\\AppData\\Roaming';
  } else if (system == 'macos') {
    base = '$home/Library/Application Support';
  } else {
    final xdg = e['XDG_DATA_HOME'];
    base = (xdg != null && xdg.isNotEmpty) ? xdg : '$home/.local/share';
  }
  final sep = system == 'windows' ? '\\' : '/';
  return '$base${sep}quick-rts${sep}save.json';
}

/// File-backed store with an atomic write (temp file, then rename).
class FileSaveStore implements SaveStore {
  FileSaveStore(this.path);
  final String path;

  @override
  String get description => path;

  @override
  Future<PlayerSave> load() async {
    try {
      final f = File(path);
      if (!await f.exists()) return PlayerSave();
      return PlayerSave.tryParse(await f.readAsString());
    } catch (_) {
      return PlayerSave();
    }
  }

  @override
  Future<bool> save(PlayerSave save) async {
    try {
      final f = File(path);
      await f.parent.create(recursive: true);
      final tmp = File('$path.tmp');
      await tmp.writeAsString(save.encode(pretty: true), flush: true);
      await tmp.rename(path);
      return true;
    } catch (_) {
      return false;
    }
  }
}

Future<String?> exportSaveFile(String json) async {
  try {
    final e = Platform.environment;
    final home = e['HOME'] ?? e['USERPROFILE'];
    final dir = home != null && await Directory('$home/Downloads').exists()
        ? '$home/Downloads'
        : File(defaultSavePath()).parent.path;
    final f = File('$dir/quick-rts-save.json');
    await f.writeAsString(json);
    return f.path;
  } catch (_) {
    return null;
  }
}
