import 'dart:typed_data';
import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart';
import 'api.dart';
import 'frb_generated.dart';

class WebFallbackRustLibApi implements RustLibApi {
  int _playerGold = 500;
  int _playerAether = 150;
  final String _gameStatus = "PLAYING";
    final List<UnitBridge> _units = [
    UnitBridge(
      id: BigInt.from(1),
      x: -0.4,
      y: -0.3,
      colorR: 0.2,
      colorG: 0.8,
      colorB: 0.2,
      speed: 2.0,
      isSelected: true,
      hp: 100.0,
      maxHp: 100.0,
      alliance: 0,
      goldRemaining: 0,
      resourceType: 0,
      resourceRemaining: 0,
    ),
    UnitBridge(
      id: BigInt.from(2),
      x: 0.3,
      y: 0.3,
      colorR: 0.95,
      colorG: 0.75,
      colorB: 0.15,
      speed: 0.0,
      isSelected: false,
      hp: 1.0,
      maxHp: 1.0,
      alliance: 3,
      goldRemaining: 1500,
      resourceType: 1,
      resourceRemaining: 1500,
    ),
    UnitBridge(
      id: BigInt.from(3),
      x: 0.1,
      y: -0.4,
      colorR: 0.15,
      colorG: 0.85,
      colorB: 0.95,
      speed: 0.0,
      isSelected: false,
      hp: 1.0,
      maxHp: 1.0,
      alliance: 4,
      goldRemaining: 750,
      resourceType: 2,
      resourceRemaining: 750,
    ),
    UnitBridge(
      id: BigInt.from(4),
      x: 0.5,
      y: 0.5,
      colorR: 0.9,
      colorG: 0.2,
      colorB: 0.2,
      speed: 1.8,
      isSelected: false,
      hp: 80.0,
      maxHp: 80.0,
      alliance: 1,
      goldRemaining: 0,
      resourceType: 0,
      resourceRemaining: 0,
    ),
  ];
  final List<bool> _mapGrid = List.filled(400, true);
  final Float32List _mapElevation = Float32List(400);

  @override
  Future<void> crateApiInitApp() async {}

  @override
  Future<String> crateApiPingBridge() async => "Quick-RTS Web Engine Active";

  @override
  Future<void> crateApiCreateRenderer({required int width, required int height}) async {}

  @override
  int crateApiGetTextureId() => 0;

  @override
  String crateApiGetGameStatus() => _gameStatus;

  @override
  BigInt crateApiGetSimulationChecksum() => BigInt.from(0xA1B2C3D4);

  @override
  Future<List<UnitBridge>> crateApiGetUnitList() async => List.from(_units);

  @override
  Future<List<bool>> crateApiGetMapGrid() async => _mapGrid;

  @override
  Future<Float32List> crateApiGetMapElevation() async => _mapElevation;

  @override
  Future<int> crateApiGetPlayerGold() async => _playerGold;

  @override
  Future<void> crateApiSetPlayerGold({required int gold}) async {
    _playerGold = gold;
  }

  @override
  Future<int> crateApiGetPlayerAether() async => _playerAether;

  @override
  Future<void> crateApiSetPlayerAether({required int aether}) async {
    _playerAether = aether;
  }

  @override
  Future<void> crateApiUpdateGame() async {
    // Basic simulation tick
    for (int i = 0; i < _units.length; i++) {
      if (_units[i].alliance == 0) {
        // player unit
      }
    }
  }

  @override
  Future<void> crateApiHandleInput({
    required String inputType,
    required double x,
    required double y,
  }) async {}

  @override
  Future<void> crateApiSpawnUnitAligned({
    required double x,
    required double y,
    required int alliance,
  }) async {
    final nextId = BigInt.from(_units.length + 1);
    final colorR = alliance == 0 ? 0.2 : (alliance == 1 ? 0.9 : 0.95);
    final colorG = alliance == 0 ? 0.8 : (alliance == 1 ? 0.2 : 0.75);
    final colorB = alliance == 0 ? 0.2 : (alliance == 1 ? 0.2 : 0.15);
    _units.add(UnitBridge(
      id: nextId,
      x: x,
      y: y,
      colorR: colorR,
      colorG: colorG,
      colorB: colorB,
      speed: alliance >= 3 ? 0.0 : 2.0,
      isSelected: false,
      hp: alliance >= 3 ? 1.0 : 100.0,
      maxHp: alliance >= 3 ? 1.0 : 100.0,
      alliance: alliance,
      goldRemaining: alliance == 3 ? 1000 : (alliance == 4 ? 500 : 0),
      resourceType: alliance == 3 ? 1 : (alliance == 4 ? 2 : 0),
      resourceRemaining: alliance == 3 ? 1000 : (alliance == 4 ? 500 : 0),
    ));
  }

  @override
  Future<void> crateApiSelectArea({
    required double x1,
    required double y1,
    required double x2,
    required double y2,
  }) async {
    final minX = x1 < x2 ? x1 : x2;
    final maxX = x1 > x2 ? x1 : x2;
    final minY = y1 < y2 ? y1 : y2;
    final maxY = y1 > y2 ? y1 : y2;

    for (int i = 0; i < _units.length; i++) {
      final u = _units[i];
      final isInside = (u.x >= minX && u.x <= maxX && u.y >= minY && u.y <= maxY);
      _units[i] = UnitBridge(
        id: u.id,
        x: u.x,
        y: u.y,
        colorR: u.colorR,
        colorG: u.colorG,
        colorB: u.colorB,
        speed: u.speed,
        isSelected: isInside,
        hp: u.hp,
        maxHp: u.maxHp,
        alliance: u.alliance,
        goldRemaining: u.goldRemaining,
        resourceType: u.resourceType,
        resourceRemaining: u.resourceRemaining,
      );
    }
  }

  @override
  Future<void> crateApiClearUnits() async {
    _units.clear();
  }

  @override
  Future<void> crateApiDespawnSelected() async {
    _units.removeWhere((u) => u.isSelected);
  }

  @override
  Future<void> crateApiSetUnitProperties({
    required BigInt idBits,
    required double speed,
    required double r,
    required double g,
    required double b,
  }) async {
    final idx = _units.indexWhere((u) => u.id == idBits);
    if (idx != -1) {
      final u = _units[idx];
      _units[idx] = UnitBridge(
        id: u.id,
        x: u.x,
        y: u.y,
        colorR: r,
        colorG: g,
        colorB: b,
        speed: speed,
        isSelected: u.isSelected,
        hp: u.hp,
        maxHp: u.maxHp,
        alliance: u.alliance,
        goldRemaining: u.goldRemaining,
        resourceType: u.resourceType,
        resourceRemaining: u.resourceRemaining,
      );
    }
  }

  @override
  Future<void> crateApiPaintObstacle({
    required double x,
    required double y,
    required bool isObstacle,
  }) async {
    final col = (((x + 1.0) / 2.0) * 20).clamp(0, 19).toInt();
    final row = (((y + 1.0) / 2.0) * 20).clamp(0, 19).toInt();
    final idx = row * 20 + col;
    if (idx >= 0 && idx < _mapGrid.length) {
      _mapGrid[idx] = !isObstacle;
    }
  }

  @override
  Future<String> crateApiSaveMap() async => "map_data_v1";

  @override
  Future<bool> crateApiLoadMap({required String data}) async => true;

  @override
  Future<void> crateApiPaintElevation({
    required double x,
    required double y,
    required double radius,
    required double amount,
  }) async {
    final col = (((x + 1.0) / 2.0) * 20).clamp(0, 19).toInt();
    final row = (((y + 1.0) / 2.0) * 20).clamp(0, 19).toInt();
    final idx = row * 20 + col;
    if (idx >= 0 && idx < _mapElevation.length) {
      _mapElevation[idx] = (_mapElevation[idx] + amount).clamp(0.0, 5.0);
    }
  }

  @override
  Future<void> crateApiRenderFrame() async {}

  @override
  Future<Uint8List> crateApiRenderFrameToBytes() async => Uint8List(0);

  @override
  Future<void> crateApiLoadScenario({required String scenarioName}) async {}

  @override
  String crateApiSaveScene() => '{"version":1,"player_gold":$_playerGold,"player_aether":$_playerAether}';

  @override
  bool crateApiLoadScene({required String jsonStr}) => true;

  @override
  bool crateApiLoadCampaignMission({required int missionIndex}) {
    // missionIndex updated: missionIndex
    return true;
  }

  @override
  Uint8List crateApiSaveSnapshot() => Uint8List(0);

  @override
  bool crateApiRestoreSnapshot({required List<int> data}) => true;
}
