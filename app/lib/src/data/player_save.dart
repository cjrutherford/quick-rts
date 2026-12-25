import 'dart:convert';
import 'dart:math';

/// Platform-neutral, versioned player save document.
///
/// Deliberately knows nothing about where it is stored: the same JSON works in
/// browser localStorage, a desktop file, an exported download or (later) a
/// cloud sync endpoint. Parsing is tolerant -- bad data yields a fresh save.
class PlayerSave {
  PlayerSave({
    String? profileId,
    DateTime? updatedAt,
    Map<String, List<String>>? campaigns,
    this.tutorialDone = false,
    Map<String, dynamic>? settings,
    Map<String, dynamic>? extra,
  }) : profileId = profileId ?? newProfileId(),
       updatedAt = updatedAt ?? DateTime.now().toUtc(),
       campaigns = campaigns ?? {},
       settings = settings ?? {},
       extra = extra ?? {};

  static const String formatTag = 'RTSSAVE1';
  static const int currentVersion = 1;

  /// Random per-install id; lets a future sync tell devices' saves apart.
  final String profileId;
  DateTime updatedAt;

  /// Completed mission ids, keyed by campaign id so custom campaigns never
  /// collide with the built-in one.
  final Map<String, List<String>> campaigns;
  bool tutorialDone;
  final Map<String, dynamic> settings;

  /// Unknown top-level fields, preserved so a newer client's data survives a
  /// round trip through an older one.
  final Map<String, dynamic> extra;

  static String newProfileId() {
    final r = Random.secure();
    return List.generate(
      16,
      (_) => r.nextInt(256).toRadixString(16).padLeft(2, '0'),
    ).join();
  }

  List<String> completed(String campaignId) =>
      List.unmodifiable(campaigns[campaignId] ?? const <String>[]);

  Set<String> veteranFlags(String campaignId) {
    if (completed(campaignId).isEmpty) return {};
    final flags = extra['veterans'];
    final list = flags is Map ? flags[campaignId] : null;
    return list is List ? list.whereType<String>().toSet() : {};
  }

  void rememberCrews(String campaignId, Iterable<String> earned) {
    final merged = {...veteranFlags(campaignId), ...earned}..remove('');
    if (merged.isEmpty) return;
    final previous = extra['veterans'];
    extra['veterans'] = {if (previous is Map) ...previous, campaignId: merged.toList()};
  }

  void setCompleted(String campaignId, Iterable<String> ids) {
    final list = ids.toSet().toList();
    if (list.isEmpty) {
      campaigns.remove(campaignId);
      final flags = extra['veterans'];
      if (flags is Map) flags.remove(campaignId);
    } else {
      campaigns[campaignId] = list;
    }
  }

  void touch() => updatedAt = DateTime.now().toUtc();

  /// Union [completed] mission ids into [campaignId]. Returns true on change.
  bool mergeCompleted(String campaignId, Iterable<String> ids) {
    final cur = campaigns[campaignId] ?? <String>[];
    final merged = {...cur, ...ids}.toList();
    if (merged.length == cur.length) return false;
    campaigns[campaignId] = merged;
    return true;
  }

  Map<String, dynamic> toJson() => {
    ...extra,
    'format': formatTag,
    'version': currentVersion,
    'profileId': profileId,
    'updatedAt': updatedAt.toIso8601String(),
    'campaigns': {
      for (final e in campaigns.entries) e.key: {'completed': e.value},
    },
    'tutorialDone': tutorialDone,
    'settings': settings,
  };

  String encode({bool pretty = false}) => pretty
      ? const JsonEncoder.withIndent('  ').convert(toJson())
      : jsonEncode(toJson());

  /// Strict parse used for imports: null (with [onError]) unless the document
  /// is a recognisable save of a version this build understands.
  static PlayerSave? parseStrict(String raw, {void Function(String)? onError}) {
    Object? decoded;
    try {
      decoded = jsonDecode(raw);
    } catch (_) {
      onError?.call('Not valid JSON.');
      return null;
    }
    if (decoded is! Map) {
      onError?.call('Not a save document.');
      return null;
    }
    final m = Map<String, dynamic>.from(decoded);
    if (m['format'] != formatTag) {
      onError?.call('Wrong format (expected $formatTag).');
      return null;
    }
    final v = m['version'];
    if (v is! int || v < 1) {
      onError?.call('Missing or invalid save version.');
      return null;
    }
    if (v > currentVersion) {
      onError?.call('Save is from a newer game version ($v > $currentVersion).');
      return null;
    }
    return _fromMap(_migrate(m, v));
  }

  /// Tolerant parse used for stored data: anything unusable becomes a fresh save.
  static PlayerSave tryParse(String? raw) {
    if (raw == null || raw.trim().isEmpty) return PlayerSave();
    return parseStrict(raw) ?? PlayerSave();
  }

  /// Migration hook: upgrade [m] from [fromVersion] to [currentVersion].
  /// Add `if (fromVersion < 2) { ... }` steps here when the schema changes.
  static Map<String, dynamic> _migrate(Map<String, dynamic> m, int fromVersion) => m;

  static PlayerSave _fromMap(Map<String, dynamic> m) {
    final campaigns = <String, List<String>>{};
    final rawCampaigns = m['campaigns'];
    if (rawCampaigns is Map) {
      for (final e in rawCampaigns.entries) {
        final c = e.value;
        if (e.key is String && c is Map && c['completed'] is List) {
          final ids = (c['completed'] as List).whereType<String>().toSet().toList();
          if (ids.isNotEmpty) campaigns[e.key as String] = ids;
        }
      }
    }
    const known = {
      'format',
      'version',
      'profileId',
      'updatedAt',
      'campaigns',
      'tutorialDone',
      'settings',
    };
    final pid = m['profileId'];
    return PlayerSave(
      profileId: pid is String && pid.isNotEmpty ? pid : null,
      updatedAt: DateTime.tryParse('${m['updatedAt']}')?.toUtc(),
      campaigns: campaigns,
      tutorialDone: m['tutorialDone'] == true,
      settings: m['settings'] is Map
          ? Map<String, dynamic>.from(m['settings'] as Map)
          : null,
      extra: {
        for (final e in m.entries)
          if (!known.contains(e.key)) e.key: e.value,
      },
    );
  }

  /// Replace this save's contents with [other] (import-as-replace). The
  /// profile id is kept: it identifies this install, not the progress.
  void replaceWith(PlayerSave other) {
    campaigns
      ..clear()
      ..addAll(other.campaigns);
    tutorialDone = other.tutorialDone;
    settings
      ..clear()
      ..addAll(other.settings);
    extra
      ..clear()
      ..addAll(other.extra);
    touch();
  }
}
