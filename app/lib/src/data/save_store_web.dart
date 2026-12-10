import 'dart:js_interop';

import 'package:web/web.dart' as web;

import 'player_save.dart';
import 'save_store_base.dart';

const String _storageKey = 'quick_rts.save.v1';

SaveStore createPlatformSaveStore() => WebSaveStore();

/// localStorage-backed store. Private browsing / quota / disabled storage
/// degrades to an in-memory copy rather than throwing.
class WebSaveStore implements SaveStore {
  PlayerSave? _fallback;

  @override
  String get description => 'browser localStorage "$_storageKey"';

  @override
  Future<PlayerSave> load() async {
    try {
      return PlayerSave.tryParse(web.window.localStorage.getItem(_storageKey));
    } catch (_) {
      return _fallback ?? PlayerSave();
    }
  }

  @override
  Future<bool> save(PlayerSave save) async {
    _fallback = save;
    try {
      web.window.localStorage.setItem(_storageKey, save.encode());
      return true;
    } catch (_) {
      return false;
    }
  }
}

Future<String?> exportSaveFile(String json) async {
  try {
    final blob = web.Blob(
      [json.toJS].toJS,
      web.BlobPropertyBag(type: 'application/json'),
    );
    final url = web.URL.createObjectURL(blob);
    final a = web.document.createElement('a') as web.HTMLAnchorElement
      ..href = url
      ..download = 'quick-rts-save.json';
    web.document.body?.append(a);
    a.click();
    a.remove();
    web.URL.revokeObjectURL(url);
    return 'quick-rts-save.json (browser download)';
  } catch (_) {
    return null;
  }
}
