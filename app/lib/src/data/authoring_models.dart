import 'dart:convert';

/// Data models for authoring custom units, missions, stories, and campaigns.
///
/// Serializes 1:1 with the Rust engine schemas (`UnitDefinition`,
/// `ProductionRule`, `RTSMISSION1`, and `RTSCAMP1`) so anything designed in the
/// Studio runs natively through the deterministic Rust simulation.

class UnitDefModel {
  UnitDefModel({
    required this.id,
    required this.name,
    required this.kind,
    required this.faction,
    required this.role,
    required this.hp,
    required this.armor,
    required this.speed,
    required this.damage,
    required this.attackRange,
    required this.attackCooldown,
    required this.sight,
    required this.costGold,
    required this.costAether,
    required this.supply,
    required this.supplyProvided,
    required this.buildTime,
    required this.color,
    required this.radius,
    required this.immobile,
    this.maxCollectors,
    this.collectorDef,
    this.barks = const {},
  });

  final String id;
  final String name;
  final String kind;
  final String faction;
  final String role;
  final double hp;
  final double armor;
  final double speed;
  final double damage;
  final double attackRange;
  final double attackCooldown;
  final double sight;
  final int costGold;
  final int costAether;
  final int supply;
  final int supplyProvided;
  final double buildTime;
  final List<double> color;
  final double radius;
  final bool immobile;
  final int? maxCollectors;
  final String? collectorDef;

  /// Optional text barks per order kind (`move`, `attack`, `gather`, `stop`,
  /// `hold`, `select`). Presentation only; absent in older saves.
  final Map<String, List<String>> barks;

  bool get isStructure => immobile && role == 'structure';
  bool get isResource => kind == 'mine' || kind == 'aether_rift';

  factory UnitDefModel.fromJson(Map<String, dynamic> m) {
    final rawColor = (m['color'] as List<dynamic>? ?? const [0.3, 0.8, 0.4]);
    return UnitDefModel(
      id: m['id'] as String? ?? '',
      name: m['name'] as String? ?? '',
      kind: m['kind'] as String? ?? 'infantry',
      faction: m['faction'] as String? ?? 'vanguard',
      role: m['role'] as String? ?? 'infantry',
      hp: (m['hp'] as num?)?.toDouble() ?? 100,
      armor: (m['armor'] as num?)?.toDouble() ?? 0,
      speed: (m['speed'] as num?)?.toDouble() ?? 2.0,
      damage: (m['damage'] as num?)?.toDouble() ?? 10,
      attackRange: (m['attack_range'] as num?)?.toDouble() ?? 0.35,
      attackCooldown: (m['attack_cooldown'] as num?)?.toDouble() ?? 1.0,
      sight: (m['sight'] as num?)?.toDouble() ?? 0.5,
      costGold: (m['cost_gold'] as num?)?.toInt() ?? 0,
      costAether: (m['cost_aether'] as num?)?.toInt() ?? 0,
      supply: (m['supply'] as num?)?.toInt() ?? 0,
      supplyProvided: (m['supply_provided'] as num?)?.toInt() ?? 0,
      buildTime: (m['build_time'] as num?)?.toDouble() ?? 0,
      color: [
        (rawColor.isNotEmpty ? (rawColor[0] as num).toDouble() : 0.3),
        (rawColor.length > 1 ? (rawColor[1] as num).toDouble() : 0.8),
        (rawColor.length > 2 ? (rawColor[2] as num).toDouble() : 0.4),
      ],
      radius: (m['radius'] as num?)?.toDouble() ?? 0.05,
      immobile: m['immobile'] as bool? ?? false,
      maxCollectors: (m['max_collectors'] as num?)?.toInt(),
      collectorDef: m['collector_def'] as String?,
      barks: parseBarks(m['barks']),
    );
  }

  /// Tolerant parse: anything that is not a map of string lists is dropped.
  static Map<String, List<String>> parseBarks(Object? raw) {
    if (raw is! Map) return const {};
    final out = <String, List<String>>{};
    raw.forEach((k, v) {
      if (v is! List) return;
      final lines = v
          .whereType<String>()
          .map((l) => l.trim())
          .where((l) => l.isNotEmpty)
          .toList(growable: false);
      if (lines.isNotEmpty) out['$k'] = lines;
    });
    return out;
  }

  Map<String, dynamic> toJson() => {
    'id': id,
    'name': name,
    'kind': kind,
    'faction': faction,
    'role': role,
    'hp': hp,
    'armor': armor,
    'speed': speed,
    'damage': damage,
    'attack_range': attackRange,
    'attack_cooldown': attackCooldown,
    'sight': sight,
    'cost_gold': costGold,
    'cost_aether': costAether,
    'supply': supply,
    'supply_provided': supplyProvided,
    'build_time': buildTime,
    'color': color,
    'radius': radius,
    'immobile': immobile,
    if (maxCollectors != null) 'max_collectors': maxCollectors,
    if (collectorDef != null) 'collector_def': collectorDef,
    if (barks.isNotEmpty) 'barks': barks,
  };

  UnitDefModel copyWith({
    String? id,
    String? name,
    String? kind,
    String? faction,
    String? role,
    double? hp,
    double? armor,
    double? speed,
    double? damage,
    double? attackRange,
    double? attackCooldown,
    double? sight,
    int? costGold,
    int? costAether,
    int? supply,
    int? supplyProvided,
    double? buildTime,
    List<double>? color,
    double? radius,
    bool? immobile,
    Map<String, List<String>>? barks,
  }) {
    return UnitDefModel(
      id: id ?? this.id,
      name: name ?? this.name,
      kind: kind ?? this.kind,
      faction: faction ?? this.faction,
      role: role ?? this.role,
      hp: hp ?? this.hp,
      armor: armor ?? this.armor,
      speed: speed ?? this.speed,
      damage: damage ?? this.damage,
      attackRange: attackRange ?? this.attackRange,
      attackCooldown: attackCooldown ?? this.attackCooldown,
      sight: sight ?? this.sight,
      costGold: costGold ?? this.costGold,
      costAether: costAether ?? this.costAether,
      supply: supply ?? this.supply,
      supplyProvided: supplyProvided ?? this.supplyProvided,
      buildTime: buildTime ?? this.buildTime,
      color: color ?? List<double>.from(this.color),
      radius: radius ?? this.radius,
      immobile: immobile ?? this.immobile,
      maxCollectors: maxCollectors,
      collectorDef: collectorDef,
      barks: barks ?? this.barks,
    );
  }

  static const List<String> allKinds = [
    'commander',
    'infantry',
    'worker',
    'swarm_infantry',
    'obsidian_sentinel',
    'head_quarters',
    'barracks',
    'supply_depot',
    'refinery',
    'tower',
    'obsidian_tower',
    'mine',
    'aether_rift',
  ];

  static const List<String> allFactions = [
    'vanguard',
    'crimson_swarm',
    'obsidian_order',
    'neutral',
  ];

  static const List<String> allRoles = [
    'hero',
    'infantry',
    'worker',
    'support',
    'structure',
  ];
}

class ProductionRuleModel {
  const ProductionRuleModel({required this.building, required this.produces});

  final String building;
  final String produces;

  factory ProductionRuleModel.fromJson(Map<String, dynamic> m) => ProductionRuleModel(
    building: m['building'] as String? ?? '',
    produces: m['produces'] as String? ?? '',
  );

  Map<String, dynamic> toJson() => {'building': building, 'produces': produces};
}

class MissionObjectiveDraft {
  MissionObjectiveDraft({
    required this.type,
    required this.label,
    this.alliances = const [1, 2],
    this.x0 = -0.35,
    this.y0 = -0.25,
    this.x1 = 0.35,
    this.y1 = 0.25,
    this.x = 0.4,
    this.y = 0.4,
    this.seconds = 60,
    Map<String, dynamic>? operation,
    this.landmark = '',
    this.after = '',
    this.requiredCount = 1,
    this.captureSeconds,
    this.escortDef = 'vanguard_infantry',
    this.gold = 300,
  }) : operation = operation ?? {};

  final Map<String, dynamic> operation;

  String type; // eliminate, hold_zone, survive, reach, escort, spend
  String label;
  String? pendingLabel;
  String? labelError;
  List<int> alliances;
  double x0;
  double y0;
  double x1;
  double y1;
  double x;
  double y;
  double seconds;
  String after;
  String landmark;
  int requiredCount;
  double? captureSeconds;
  String escortDef;
  int gold;

  Map<String, dynamic> toJson() {
    switch (type) {
      case 'hold_zone':
        return {
          'type': 'hold_zone',
          if (landmark.isNotEmpty) 'landmark': landmark,
          'required': requiredCount,
          'label': label,
          'zone': {'x0': x0, 'y0': y0, 'x1': x1, 'y1': y1},
          'seconds': seconds,
        };
      case 'survive':
        return {
          'type': 'survive',
          'label': label,
          'seconds': seconds,
          if (after.trim().isNotEmpty) 'after': after.trim(),
        };
      case 'reach':
        return {
          'type': 'reach',
          if (landmark.isNotEmpty) 'landmark': landmark,
          if (operation.isNotEmpty) 'operation': operation,
          if (after.trim().isNotEmpty) 'after': after.trim(),
          'label': label,
          'x': x,
          'y': y,
          'required': requiredCount,
          if (captureSeconds != null && captureSeconds! > 0)
            'capture_seconds': captureSeconds,
        };
      case 'escort':
        return {
          'type': 'escort',
          if (landmark.isNotEmpty) 'landmark': landmark,
          'label': label,
          'x': x,
          'y': y,
          'escort_def': escortDef,
          'required': requiredCount,
          if (captureSeconds != null && captureSeconds! > 0)
            'capture_seconds': captureSeconds,
        };
      case 'spend':
        return {'type': 'spend', 'label': label, 'gold': gold};
      case 'eliminate':
      default:
        return {
          'type': 'eliminate',
          'label': label,
          'alliances': alliances.isEmpty ? [1, 2] : alliances,
        };
    }
  }

  factory MissionObjectiveDraft.fromJson(Map<String, dynamic> m) {
    final type = m['type'] as String? ?? 'eliminate';
    final zone = m['zone'] as Map<String, dynamic>?;
    return MissionObjectiveDraft(
      type: type,
      label: m['label'] as String? ?? 'Objective',
      alliances: (m['alliances'] as List<dynamic>? ?? const [1, 2])
          .map((e) => (e as num).toInt())
          .toList(),
      x0: (zone?['x0'] as num?)?.toDouble() ?? -0.35,
      y0: (zone?['y0'] as num?)?.toDouble() ?? -0.25,
      x1: (zone?['x1'] as num?)?.toDouble() ?? 0.35,
      y1: (zone?['y1'] as num?)?.toDouble() ?? 0.25,
      x: (m['x'] as num?)?.toDouble() ?? 0.4,
      y: (m['y'] as num?)?.toDouble() ?? 0.4,
      seconds: (m['seconds'] as num?)?.toDouble() ?? 60,
      operation: m['operation'] as Map<String, dynamic>?,
      landmark: m['landmark'] as String? ?? '',
      after: m['after'] as String? ?? '',
      requiredCount: (m['required'] as num?)?.toInt() ?? 1,
      captureSeconds: (m['capture_seconds'] as num?)?.toDouble(),
      escortDef: m['escort_def'] as String? ?? 'vanguard_infantry',
      gold: (m['gold'] as num?)?.toInt() ?? 300,
    );
  }
}

class WaveGroup {
  WaveGroup({
    this.defId = 'swarm_spawnling',
    this.x = 0.6,
    this.y = 0.6,
    this.count = 4,
    this.spread = 0.14,
    this.alliance,
  });

  String defId;
  double x;
  double y;
  int count;
  double spread;
  int? alliance;

  factory WaveGroup.fromJson(Map<String, dynamic> m) => WaveGroup(
    defId: m['def_id'] as String,
    x: (m['x'] as num).toDouble(),
    y: (m['y'] as num).toDouble(),
    count: m['count'] as int? ?? 1,
    spread: (m['spread'] as num?)?.toDouble() ?? 0,
    alliance: m['alliance'] as int?,
  );

  Map<String, dynamic> toJson() => {
    'def_id': defId,
    'x': x,
    'y': y,
    'count': count,
    'spread': spread,
    if (alliance != null) 'alliance': alliance,
  };
}

class MissionTriggerDraft {
  MissionTriggerDraft({
    required this.action,
    required this.atSecond,
    this.text = '',
    this.label = '',
    List<WaveGroup>? groups,
  }) : groups = groups ?? [WaveGroup()];

  String action;
  double atSecond;
  String text;
  String label;
  final List<WaveGroup> groups;

  Map<String, dynamic> toJson() => {
    'action': action,
    'at_second': atSecond,
    if (action == 'spawn_wave') ...{
      'label': label,
      'wave': {'spawns': groups.map((g) => g.toJson()).toList()},
    } else
      'text': text.isEmpty ? 'Transmission received.' : text,
  };

  factory MissionTriggerDraft.fromJson(Map<String, dynamic> m) {
    final spawns = m['wave']?['spawns'] as List?;
    return MissionTriggerDraft(
      action: m['action'] as String? ?? 'message',
      atSecond: (m['at_second'] as num?)?.toDouble() ?? 10,
      text: m['text'] as String? ?? '',
      label: m['label'] as String? ?? '',
      groups: spawns?.cast<Map<String, dynamic>>().map(WaveGroup.fromJson).toList(),
    );
  }
}

class MissionDraft {
  MissionDraft({
    this.id = 'custom_mission_1',
    this.fieldScale = 1.0,
    Map<String, dynamic>? world,
    this.name = 'Chapter 1: Frontier Outpost',
    this.summary = 'Establish a foothold and repel the raiders.',
    this.debriefing = '',
    this.briefing =
        'Commander,\n\nSensors have picked up hostile movement across the ridge. '
        'Hold the valley, secure the local resources, and drive them back.',
    List<MissionObjectiveDraft>? objectives,
    List<MissionTriggerDraft>? triggers,
    List<String>? requires,
    this.escortEnabled = false,
    this.escortSpeed = 0.7,
    this.escortDefId = 'vanguard_worker',
    this.escortLabel = 'Supply Convoy',
    this.escortX = -0.6,
    this.escortY = -0.6,
  }) : world = world ?? {},
       objectives =
           objectives ??
           [
             MissionObjectiveDraft(
               type: 'eliminate',
               label: 'Defeat all hostile forces',
               alliances: [1, 2],
             ),
           ],
       triggers =
           triggers ??
           [
             MissionTriggerDraft(
               action: 'message',
               atSecond: 2,
               text: 'Commander on deck. All squads report ready.',
             ),
           ],
       requires = requires ?? [];

  String id;
  String name;
  String summary;
  String briefing;
  String debriefing;
  double fieldScale;
  final Map<String, dynamic> world;
  List<MissionObjectiveDraft> objectives;
  List<MissionTriggerDraft> triggers;
  List<String> requires;
  bool escortEnabled;
  double escortSpeed;
  String escortDefId;
  String escortLabel;
  double escortX;
  double escortY;

  // Labels are also keys for dialogue and timed prerequisites. Keep the last
  // valid key while the author clears a field or types through another name.
  void renameObjective(MissionObjectiveDraft target, String input) {
    final name = input.trim();
    final taken = objectives.any((o) => o != target && o.label == name);
    target.labelError = name.isEmpty
        ? 'Enter an objective name'
        : taken
        ? 'Use a unique objective name'
        : null;
    target.pendingLabel = target.labelError == null ? null : input;
    if (target.labelError != null || name == target.label) return;
    for (final o in objectives) {
      if (target.label.isNotEmpty && o.after == target.label) o.after = name;
      if (target.label.isNotEmpty && o.operation['also_after'] == target.label) {
        o.operation['also_after'] = name;
      }
    }
    for (final key in ['stakes', 'reactions']) {
      final lines = world[key] as Map?;
      final line = lines?.remove(target.label);
      if (line != null) lines![name] = line;
    }
    target.label = name;
  }

  String toMetaJson() {
    final map = <String, dynamic>{
      'id': sanitizeId(id),
      'field_scale': fieldScale,
      'world': world,
      'name': name.trim().isEmpty ? 'Untitled Mission' : name.trim(),
      'summary': summary.trim(),
      'briefing': briefing.trim(),
      'debriefing': debriefing.trim(),
      'objectives': objectives.map((o) => o.toJson()).toList(),
      'triggers': triggers.map((t) => t.toJson()).toList(),
      'requires': requires.where((r) => r.trim().isNotEmpty).toList(),
      if (escortEnabled)
        'escort': {
          'def_id': escortDefId,
          'x': escortX,
          'y': escortY,
          'label': escortLabel,
          'speed_scale': escortSpeed,
        },
    };
    return jsonEncode(map);
  }

  factory MissionDraft.fromMissionDocument(Map<String, dynamic> doc) {
    final escort = doc['escort'] as Map<String, dynamic>?;
    return MissionDraft(
      id: doc['id'] as String? ?? 'custom_mission',
      name: doc['name'] as String? ?? 'Untitled Mission',
      summary: doc['summary'] as String? ?? '',
      world: doc['world'] as Map<String, dynamic>?,
      fieldScale: (doc['field_scale'] as num?)?.toDouble() ?? 1.0,
      briefing: doc['briefing'] as String? ?? '',
      debriefing: doc['debriefing'] as String? ?? '',
      objectives: (doc['objectives'] as List<dynamic>? ?? const [])
          .map((e) => MissionObjectiveDraft.fromJson(Map<String, dynamic>.from(e as Map)))
          .toList(),
      triggers: (doc['triggers'] as List<dynamic>? ?? const [])
          .map((e) => MissionTriggerDraft.fromJson(Map<String, dynamic>.from(e as Map)))
          .toList(),
      requires: (doc['requires'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(),
      escortEnabled: escort != null,
      escortSpeed: (escort?['speed_scale'] as num?)?.toDouble() ?? 0.7,
      escortDefId: escort?['def_id'] as String? ?? 'vanguard_worker',
      escortLabel: escort?['label'] as String? ?? 'Supply Convoy',
      escortX: (escort?['x'] as num?)?.toDouble() ?? -0.6,
      escortY: (escort?['y'] as num?)?.toDouble() ?? -0.6,
    );
  }

  static String sanitizeId(String raw) {
    final lowered = raw.trim().toLowerCase().replaceAll(RegExp(r'[^a-z0-9_]+'), '_');
    final stripped = lowered.replaceAll(RegExp(r'^_+|_+$'), '');
    return stripped.isEmpty ? 'custom_mission' : stripped;
  }
}

class CampaignDraft {
  CampaignDraft({
    this.id = 'my_rts_campaign',
    this.title = 'My Custom Campaign',
    this.author = 'Creator',
    this.version = '1.0.0',
    this.description =
        'A custom real-time strategy campaign authored in Quick-RTS Studio.',
    List<Map<String, dynamic>>? missions,
  }) : missions = missions ?? [];

  String id;
  String title;
  String author;
  String version;
  String description;
  List<Map<String, dynamic>> missions;

  Map<String, dynamic> toPackageJson({
    required List<UnitDefModel> units,
    required List<ProductionRuleModel> production,
  }) => {
    'format': 'RTSCAMP1',
    'id': MissionDraft.sanitizeId(id),
    'title': title.trim().isEmpty ? 'Untitled Campaign' : title.trim(),
    'author': author.trim(),
    'version': version.trim().isEmpty ? '1.0.0' : version.trim(),
    'description': description.trim(),
    'units': units.map((u) => u.toJson()).toList(),
    'production': production.map((r) => r.toJson()).toList(),
    'missions': missions,
  };

  factory CampaignDraft.fromJson(Map<String, dynamic> m) => CampaignDraft(
    id: m['id'] as String? ?? 'my_rts_campaign',
    title: m['title'] as String? ?? 'My Custom Campaign',
    author: m['author'] as String? ?? 'Creator',
    version: m['version'] as String? ?? '1.0.0',
    description: m['description'] as String? ?? '',
    missions: (m['missions'] as List<dynamic>? ?? const [])
        .map((e) => Map<String, dynamic>.from(e as Map))
        .toList(),
  );
}

class CampaignMeta {
  const CampaignMeta({
    required this.custom,
    required this.id,
    required this.title,
    required this.author,
    required this.version,
    required this.description,
    required this.missionCount,
  });

  final bool custom;
  final String id;
  final String title;
  final String author;
  final String version;
  final String description;
  final int missionCount;

  static const CampaignMeta builtInFallback = CampaignMeta(
    custom: false,
    id: 'vanguard_chronicles',
    title: 'Vanguard Chronicles • Six Notes',
    author: 'Quick-RTS',
    version: '0.1.0',
    description: 'Built-in 10-mission showcase campaign.',
    missionCount: 10,
  );

  factory CampaignMeta.fromJson(Map<String, dynamic> m) => CampaignMeta(
    custom: m['custom'] as bool? ?? false,
    id: m['id'] as String? ?? 'vanguard_chronicles',
    title: m['title'] as String? ?? 'Vanguard Chronicles',
    author: m['author'] as String? ?? '',
    version: m['version'] as String? ?? '1.0.0',
    description: m['description'] as String? ?? '',
    missionCount: (m['missionCount'] as num?)?.toInt() ?? 0,
  );
}

class InstalledCampaignEntry {
  const InstalledCampaignEntry({
    required this.path,
    required this.id,
    required this.title,
    required this.author,
    required this.version,
    required this.missionCount,
    required this.description,
  });

  final String path;
  final String id;
  final String title;
  final String author;
  final String version;
  final int missionCount;
  final String description;
}

class MissionMarker {
  const MissionMarker({
    required this.kind,
    this.optional = false,
    required this.label,
    this.x0 = 0,
    this.y0 = 0,
    this.x1 = 0,
    this.y1 = 0,
    this.x = 0,
    this.y = 0,
  });

  final bool optional;
  final String kind; // hold_zone, reach, escort
  final String label;
  final double x0;
  final double y0;
  final double x1;
  final double y1;
  final double x;
  final double y;

  factory MissionMarker.fromJson(Map<String, dynamic> m) => MissionMarker(
    optional: m['optional'] == true,
    kind: m['kind'] as String? ?? '',
    label: m['label'] as String? ?? '',
    x0: (m['x0'] as num?)?.toDouble() ?? 0,
    y0: (m['y0'] as num?)?.toDouble() ?? 0,
    x1: (m['x1'] as num?)?.toDouble() ?? 0,
    y1: (m['y1'] as num?)?.toDouble() ?? 0,
    x: (m['x'] as num?)?.toDouble() ?? 0,
    y: (m['y'] as num?)?.toDouble() ?? 0,
  );
}
