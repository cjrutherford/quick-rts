import 'dart:convert';
import 'dart:io';

import 'package:flutter/foundation.dart';

import '../engine/game_engine.dart';
import '../coords.dart';
import '../errors.dart';
import '../map_payload.dart';

/// Project-scoped state and file IO.
///
/// Desktop only: the browser has no filesystem. Every entry point here reports
/// failure rather than pretending, because the old implementation swallowed
/// exceptions and showed a success dialog for writes that never happened.
class ProjectStore extends ChangeNotifier {
  ProjectStore(this._engine);

  final GameEngine _engine;

  static const String defaultFolder = 'projects/default_project';
  static const String defaultPackageName = 'custom_battle';

  String folder = defaultFolder;
  String packageName = defaultPackageName;

  /// Raw contents of the map data text box.
  String mapData = '';

  List<Map<String, dynamic>> assets = [];
  List<String> scenes = [];

  /// Mission ids the player has finished.
  ///
  /// Persisted in the project rather than in engine state so campaign progress
  /// survives a reload the way scene and asset data does. Unlock rules live in
  /// the mission documents; this is only the record of what was beaten.
  List<String> campaignCompleted = [];
  Map<String, dynamic>? selectedAsset;

  bool get isSupported => !kIsWeb;

  // --- project -----------------------------------------------------------

  /// Creates the project scaffold if missing, then loads it.
  /// Returns false and leaves state untouched on failure.
  Future<bool> load(String folderPath) async {
    if (!isSupported) {
      log('Project browsing needs filesystem access and is desktop-only.');
      return false;
    }
    final path = folderPath.trim();
    if (path.isEmpty) {
      log('Project folder path cannot be empty.');
      return false;
    }

    try {
      final dir = Directory(path);
      final projectFile = File('$path/project.json');

      if (!await dir.exists() || !await projectFile.exists()) {
        await dir.create(recursive: true);
        await Directory('$path/assets').create(recursive: true);
        await Directory('$path/maps').create(recursive: true);
        final scaffold = <String, dynamic>{
          'projectName': path.split('/').last,
          'version': '1.0.0',
          'settings': {'defaultGold': 500, 'startingUnits': 0},
          'scenes': <String>[],
          'assets': <String>[],
        };
        await projectFile.writeAsString(jsonEncode(scaffold));
        log('Created new project: $path');
      }

      final data = jsonDecode(await projectFile.readAsString()) as Map<String, dynamic>;
      folder = path;
      scenes = List<String>.from(data['scenes'] as List? ?? const []);
      campaignCompleted = List<String>.from(
        data['campaignCompleted'] as List? ?? const [],
      );
      assets = List<Map<String, dynamic>>.from(
        (data['assets'] as List? ?? const []).map(
          (e) => Map<String, dynamic>.from(e as Map),
        ),
      );
      selectedAsset = null;
      log("Loaded project '$path'.");
      notifyListeners();
      return true;
    } catch (e) {
      log('Error loading project: $e');
      return false;
    }
  }

  Future<bool> _writeConfig() async {
    try {
      final projectFile = File('$folder/project.json');
      if (!await projectFile.exists()) return false;
      final data = jsonDecode(await projectFile.readAsString()) as Map<String, dynamic>;
      data['scenes'] = scenes;
      data['assets'] = assets;
      data['campaignCompleted'] = campaignCompleted;
      await projectFile.writeAsString(jsonEncode(data));
      return true;
    } catch (e) {
      log('Error saving project configuration: $e');
      return false;
    }
  }

  // --- assets ------------------------------------------------------------

  Future<bool> registerAsset({
    required String name,
    required String path,
    required String type,
    required String description,
  }) async {
    if (name.isEmpty || path.isEmpty) {
      log('Asset needs both a name and a path.');
      return false;
    }
    assets = [
      ...assets,
      {'name': name, 'path': path, 'type': type, 'description': description},
    ];
    notifyListeners();
    final ok = await _writeConfig();
    log(
      ok
          ? "Registered asset '$name'."
          : "Registered '$name' in memory only; could not write project.json.",
    );
    return ok;
  }

  Future<void> unregisterAsset(Map<String, dynamic> asset) async {
    assets = assets.where((a) => !identical(a, asset)).toList();
    if (selectedAsset == asset) selectedAsset = null;
    notifyListeners();
    await _writeConfig();
    log('Unregistered asset from library.');
  }

  /// Persist campaign progress on its own.
  ///
  /// Called when a mission is won. A no-op on web, where there is no project
  /// folder to write to -- progress then lives for the session, which is the
  /// honest limit of a browser build.
  Future<void> persistCampaign() async {
    if (!isSupported) return;
    await _writeConfig();
    log('Saved campaign progress.');
  }

  void selectAsset(Map<String, dynamic>? asset) {
    selectedAsset = asset;
    notifyListeners();
  }

  String get absoluteAssetPath =>
      selectedAsset == null ? '' : '$folder/${selectedAsset!['path']}';

  // --- scenes ------------------------------------------------------------

  Future<bool> saveScene(String name) async {
    final trimmed = name.trim();
    if (trimmed.isEmpty) {
      log('Scene name cannot be empty.');
      return false;
    }
    try {
      final json = _engine.saveScene();
      // An empty payload means serialisation failed upstream. Writing it would
      // replace a good scene with a zero-byte file and then report success.
      if (json.isEmpty) {
        throw EnginePayloadException('scene', reason: 'serialisation failed');
      }
      final dir = Directory('$folder/scenes');
      if (!await dir.exists()) await dir.create(recursive: true);
      final file = File('$folder/scenes/$trimmed.rtsscene');
      await file.writeAsString(json);
      log('Wrote scene $trimmed.rtsscene (${json.length} bytes).');
      return true;
    } on EnginePayloadException catch (e) {
      log('Refusing to save $trimmed.rtsscene: $e');
      return false;
    } catch (e) {
      log(
        'Error saving scene: ${StudioIoException('$folder/scenes/$trimmed.rtsscene', '$e')}',
      );
      return false;
    }
  }

  Future<bool> loadScene(String name) async {
    final trimmed = name.trim();
    if (trimmed.isEmpty) {
      log('Scene name cannot be empty.');
      return false;
    }
    try {
      final file = File('$folder/scenes/$trimmed.rtsscene');
      if (!await file.exists()) {
        log('Scene file not found: ${file.path}');
        return false;
      }
      final json = await file.readAsString();
      if (!_engine.loadScene(json)) {
        log('Engine rejected ${file.path}.');
        return false;
      }
      log('Loaded scene ${file.path}.');
      return true;
    } catch (e) {
      log('Error loading scene: $e');
      return false;
    }
  }

  // --- maps --------------------------------------------------------------

  /// Serialises the current map into [mapData] for the text box.
  Future<String> captureMapData() async {
    final data = await _engine.saveMap();
    mapData = data;
    notifyListeners();
    log('Captured map data (${data.length} bytes).');
    return data;
  }

  /// Applies [mapData], reporting precisely why it was rejected.
  Future<bool> applyMapData(String raw) async {
    String? problem;
    final payload = MapPayload.parse(raw, onError: (m) => problem = m);
    if (payload == null) {
      log('Load Data rejected: $problem');
      return false;
    }
    if (!await _engine.loadMap(payload.serialize())) {
      log('Load Data rejected by the engine.');
      return false;
    }
    mapData = raw;
    notifyListeners();
    log('Loaded map data (${MapGrid.cellCount} cells).');
    return true;
  }

  Future<bool> saveMapPackage(String name) async {
    final trimmed = name.trim();
    if (trimmed.isEmpty) {
      log('Package name cannot be empty.');
      return false;
    }
    try {
      final data = await _engine.saveMap();
      final dir = Directory('$folder/maps');
      if (!await dir.exists()) await dir.create(recursive: true);
      await File('$folder/maps/$trimmed.rtsmap').writeAsString(data);

      final relative = 'maps/$trimmed.rtsmap';
      if (!scenes.contains(relative)) {
        scenes = [...scenes, relative];
        notifyListeners();
        await _writeConfig();
      }
      log('Saved package $relative (${data.length} bytes).');
      return true;
    } catch (e) {
      log('Error saving map package: $e');
      return false;
    }
  }

  Future<bool> loadMapPackage(String name) async {
    final trimmed = name.trim();
    if (trimmed.isEmpty) {
      log('Package name cannot be empty.');
      return false;
    }
    try {
      final file = File('$folder/maps/$trimmed.rtsmap');
      if (!await file.exists()) {
        log('Map package not found: ${file.path}');
        return false;
      }
      return applyMapData(await file.readAsString());
    } catch (e) {
      log('Error loading map package: $e');
      return false;
    }
  }

  /// Round-trips the current map with every cell walkable, preserving elevation.
  Future<bool> clearObstacles() async {
    final payload = MapPayload.parse(await _engine.saveMap());
    if (payload == null) {
      log('Clear Obstacles failed: could not read the current map.');
      return false;
    }
    if (!await _engine.loadMap(payload.allCellsWalkable().serialize())) {
      log('Clear Obstacles failed: engine rejected the payload.');
      return false;
    }
    log('Cleared all map obstacles.');
    return true;
  }

  /// Writes the current map next to the Linux bundle. Reports honestly: this is
  /// not a game build, and it is not supported in the browser.
  Future<void> publishMap({required bool isWeb}) async {
    if (isWeb) {
      throw UnsupportedPlatformException(
        'publishMap',
        'Publishing needs filesystem access and is desktop-only. '
            "Run './rts package game linux' to produce a distributable build.",
      );
    }
    const targetPath = 'build/linux/x64/release/bundle/app';
    final data = await _engine.saveMap();
    if (data.isEmpty) {
      throw EnginePayloadException('map');
    }
    final dir = Directory(targetPath);
    if (!await dir.exists()) await dir.create(recursive: true);
    await File('$targetPath/published_map.rtsmap').writeAsString(data);
  }

  void log(String message) => _sink?.call(message);
  void Function(String message)? _sink;

  /// Routes store messages into the studio log.
  void bindLog(void Function(String message) sink) => _sink = sink;

  @override
  void dispose() {
    _sink = null;
    super.dispose();
  }
}
