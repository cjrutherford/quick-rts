import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:math' as math;
import 'dart:ui' as ui;
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/foundation.dart' show kIsWeb;
import 'package:app/src/rust/bridge.dart/api.dart';
import 'package:app/src/rust/bridge.dart/frb_generated.dart';
import 'package:app/src/coords.dart';
import 'package:app/src/rust/bridge.dart/web_fallback.dart';

const String mode = String.fromEnvironment('MODE', defaultValue: 'editor');


Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  if (kIsWeb) {
    RustLib.initMock(api: WebFallbackRustLibApi());
  } else {
    try {
      await RustLib.init(forceSameCodegenVersion: false);
    } catch (_) {
      RustLib.initMock(api: WebFallbackRustLibApi());
    }
  }
  runApp(const MyApp());
}

class MyApp extends StatelessWidget {
  const MyApp({super.key});

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      title: 'Quick-RTS Studio',
      debugShowCheckedModeBanner: false,
      theme: ThemeData(
        brightness: Brightness.dark,
        primaryColor: const Color(0xFF8B5CF6), // Violet accent
        scaffoldBackgroundColor: const Color(0xFF0F0F11),
        colorScheme: const ColorScheme.dark(
          primary: Color(0xFF8B5CF6),
          secondary: Color(0xFF06B6D4), // Teal
          surface: Color(0xFF1E1E24),
          error: Color(0xFFEF4444),
        ),
        cardTheme: CardThemeData(
          color: const Color(0xFF18181C),
          shape: RoundedRectangleBorder(
            borderRadius: BorderRadius.circular(8),
            side: const BorderSide(color: Color(0xFF2D2D38), width: 1),
          ),
        ),
        textTheme: const TextTheme(
          titleMedium: TextStyle(color: Colors.white, fontWeight: FontWeight.bold, letterSpacing: 0.5),
          bodyMedium: TextStyle(color: Color(0xFF9CA3AF), fontSize: 13),
        ),
      ),
      home: const RtsStudioView(),
    );
  }
}

enum EditorTool { select, spawnPlayer, spawnEnemy, spawnResource, spawnAether, paintObstacle, eraseObstacle, raiseElevation, lowerElevation }

class RtsStudioView extends StatefulWidget {
  const RtsStudioView({super.key});

  @override
  State<RtsStudioView> createState() => _RtsStudioViewState();
}

class _RtsStudioViewState extends State<RtsStudioView> {
  static const _channel = MethodChannel('com.example.rts/texture_bridge');
  
  int? _textureId;
  bool _initialized = false;
  final int _width = 768;
  final int _height = 576;

  // Editor State
  EditorTool _activeTool = EditorTool.select;
  double _camX = 0.0;
  double _camY = 0.0;
  List<UnitBridge> _units = [];
  List<bool> _mapGrid = [];
  List<double> _mapElevation = [];
  String _lastActionLog = "Initialized RTS Studio.";
  final List<String> _logs = ["RTS Studio Initialized."];
  
  // Brush Settings
  double _brushRadius = 0.15;
  double _brushStrength = 0.1;
  int _playerGold = 500;
  int _playerAether = 100;
  bool _isPlaying = false;
  String _selectedScenario = "Mission 1: Siege of Iron Pass";
  String _gameStatus = "PLAYING";
  BigInt _simulationChecksum = BigInt.zero;
  final TextEditingController _packageNameController = TextEditingController(text: "custom_battle");
  String _projectFolder = "projects/default_project";
  final TextEditingController _projectFolderController = TextEditingController(text: "projects/default_project");
  List<dynamic> _projectAssets = [];
  List<String> _projectScenes = [];
  int _leftPanelTabIndex = 0;
  Map<String, dynamic>? _selectedAsset;
  
  // Selection box dragging
  Offset? _dragStart;
  Offset? _dragEnd;

  // Selected Unit Properties Controllers
  double _inspectorSpeed = 2.0;
  double _inspectorR = 0.2;
  double _inspectorG = 0.8;
  double _inspectorB = 0.2;

  // Map I/O Controller
  final TextEditingController _mapDataController = TextEditingController();

  @override
  void initState() {
    super.initState();
    _initRenderer();
    _loadProject();
  }

  @override
  void dispose() {
    _running = false;
    _mapDataController.dispose();
    _packageNameController.dispose();
    _projectFolderController.dispose();
    super.dispose();
  }

  Future<void> _initRenderer() async {
    _logAction("Initializing Rust Renderer...");
    try {
      await createRenderer(width: _width, height: _height);
    } catch (_) {}
    _logAction("Rust Renderer Initialized.");
    
    int? texturePointer;
    if (!kIsWeb) {
      try {
        texturePointer = await _channel.invokeMethod('registerTexture');
        _logAction("Native Texture Registered: $texturePointer");
      } catch (e) {
        _logAction("Native texture registration failed: $e");
      }
    }

    await loadScenario(scenarioName: "Siege of Iron Pass");

    // Load initial map grid, resources, and units
    final grid = await getMapGrid();
    final elevation = await getMapElevation();
    final gold = await getPlayerGold();
    final aether = await getPlayerAether();
    final units = await getUnitList();

    setState(() {
      _textureId = texturePointer;
      _useZeroCopy = false; // Reliable software pixel rendering across all platforms
      _mapGrid = grid;
      _mapElevation = elevation;
      _playerGold = gold;
      _playerAether = aether;
      _units = units;
      _initialized = true;
    });

    _startLoop();
  }

  bool _running = true;
  void _startLoop() async {
    while (_running && mounted) {
      final start = DateTime.now();
      try {
        await _tick();
      } catch (_) {}
      if (!_running || !mounted) break;
      final elapsed = DateTime.now().difference(start);
      final remaining = 16 - elapsed.inMilliseconds;
      if (remaining > 0) {
        await Future.delayed(Duration(milliseconds: remaining));
      } else {
        await Future.delayed(Duration.zero);
      }
    }
  }

  ui.Image? _pixelImage;
  bool _useZeroCopy = false;
  final Color _borderColor = const Color(0xFF2D2D38);

  Future<void> _tick() async {
    if (!mounted) return;
    if (_isPlaying) {
      await updateGame();
    }
    
    // Query latest units, map grid, player gold, game status, and checksum
    final newUnits = await getUnitList();
    final newMapGrid = await getMapGrid();
    final newMapElevation = await getMapElevation();
    final newGold = await getPlayerGold();
    final newAether = await getPlayerAether();
    final status = getGameStatus();
    final checksum = getSimulationChecksum();
    
    // Update inspector values if selection changed
    final selectedUnits = newUnits.where((u) => u.isSelected).toList();
    if (selectedUnits.isNotEmpty) {
      // Use the properties of the first selected unit as template
      final first = selectedUnits.first;
      _inspectorSpeed = first.speed;
      _inspectorR = first.colorR;
      _inspectorG = first.colorG;
      _inspectorB = first.colorB;
    }

    bool textureUpdated = false;
    if (_useZeroCopy && !kIsWeb && _textureId != null) {
      try {
        await renderFrame();
        final glId = getTextureId();
        if (glId != 0) {
          final result = await _channel.invokeMethod('updateTexture', [_textureId, glId, _width, _height]);
          if (result == true) {
            textureUpdated = true;
          } else {
            _useZeroCopy = false;
          }
        }
      } catch (e) {
        _useZeroCopy = false;
      }
    }

    if (!textureUpdated) {
      final data = await renderFrameToBytes();
      if (data.isNotEmpty) {
        final completer = Completer<ui.Image>();
        ui.decodeImageFromPixels(
          data,
          _width,
          _height,
          ui.PixelFormat.rgba8888,
          (img) => completer.complete(img),
        );
        final img = await completer.future;
        if (mounted) {
          setState(() {
            _pixelImage = img;
            _units = newUnits;
            _mapGrid = newMapGrid;
            _mapElevation = newMapElevation;
            _playerGold = newGold;
            _playerAether = newAether;
            _gameStatus = status;
            _simulationChecksum = checksum;
          });
        }
      } else if (mounted) {
        setState(() {
          _units = newUnits;
          _mapGrid = newMapGrid;
          _mapElevation = newMapElevation;
          _playerGold = newGold;
          _playerAether = newAether;
          _gameStatus = status;
          _simulationChecksum = checksum;
        });
      }
    } else {
      if (mounted) {
        setState(() {
          _units = newUnits;
          _mapGrid = newMapGrid;
          _mapElevation = newMapElevation;
          _playerGold = newGold;
          _playerAether = newAether;
          _gameStatus = status;
          _simulationChecksum = checksum;
        });
      }
    }
  }

  Future<void> _publishGame() async {
    final mapData = await saveMap();
    _logAction("Triggered map save for game publishing.");
    const targetPath = "build/linux/x64/release/bundle/app";
    try {
      final dir = Directory(targetPath);
      if (!await dir.exists()) {
        await dir.create(recursive: true);
      }
      final file = File("$targetPath/published_map.rtsmap");
      await file.writeAsString(mapData);
    } catch (_) {}
    _logAction("Game Published to $targetPath");
    
    if (mounted) {
      showDialog(
        context: context,
        builder: (ctx) => AlertDialog(
          backgroundColor: const Color(0xFF18181C),
          shape: RoundedRectangleBorder(
            borderRadius: BorderRadius.circular(8),
            side: const BorderSide(color: Color(0xFF8B5CF6)),
          ),
          title: const Row(
            children: [
              Icon(Icons.publish, color: Color(0xFF8B5CF6)),
              SizedBox(width: 8),
              Text("Game Published", style: TextStyle(color: Colors.white, fontSize: 16)),
            ],
          ),
          content: const Text(
            "Game successfully published to build/linux/x64/release/bundle/app!",
            style: TextStyle(color: Color(0xFFE5E7EB), fontSize: 13),
          ),
          actions: [
            ElevatedButton(
              onPressed: () => Navigator.pop(ctx),
              style: ElevatedButton.styleFrom(backgroundColor: const Color(0xFF8B5CF6)),
              child: const Text("OK", style: TextStyle(color: Colors.white)),
            ),
          ],
        ),
      );
    }
  }

  // Canonical orthographic viewport projection [-1.0, 1.0]
  double _pixelToWorldX(double dx) {
    return WorldCoords.pixelToWorld(
      Offset(dx, 0),
      Size(_width.toDouble(), _height.toDouble()),
      Offset(_camX, _camY),
    ).dx;
  }

  double _pixelToWorldY(double dy) {
    return WorldCoords.pixelToWorld(
      Offset(0, dy),
      Size(_width.toDouble(), _height.toDouble()),
      Offset(_camX, _camY),
    ).dy;
  }

  void _logAction(String msg) {
    debugPrint(msg);
    setState(() {
      _lastActionLog = msg;
      _logs.insert(0, "[${DateTime.now().toLocal().toString().substring(11, 19)}] $msg");
      if (_logs.length > 50) _logs.removeLast();
    });
  }

  void _moveCamera(double dx, double dy) async {
    await handleInput(inputType: "camera_move", x: dx, y: dy);
    setState(() {
      _camX += dx;
      _camY += dy;
    });
    _logAction("Moved camera to (${_camX.toStringAsFixed(2)}, ${_camY.toStringAsFixed(2)})");
  }

  // Pointer interactions
  void _handlePointerDown(PointerDownEvent event) async {
    final worldX = _pixelToWorldX(event.localPosition.dx);
    final worldY = _pixelToWorldY(event.localPosition.dy);

    if (event.buttons == kSecondaryMouseButton) {
      // Right click: Move command
      await handleInput(inputType: "move", x: worldX, y: worldY);
      _logAction("Issued move command to selected units at (${worldX.toStringAsFixed(2)}, ${worldY.toStringAsFixed(2)})");
      return;
    }

    if (_activeTool == EditorTool.select) {
      setState(() {
        _dragStart = event.localPosition;
        _dragEnd = event.localPosition;
      });
    } else if (_activeTool == EditorTool.spawnPlayer) {
      await spawnUnitAligned(x: worldX, y: worldY, alliance: 0);
      _logAction("Spawned Player unit at (${worldX.toStringAsFixed(2)}, ${worldY.toStringAsFixed(2)})");
    } else if (_activeTool == EditorTool.spawnEnemy) {
      await spawnUnitAligned(x: worldX, y: worldY, alliance: 1);
      _logAction("Spawned Enemy unit at (${worldX.toStringAsFixed(2)}, ${worldY.toStringAsFixed(2)})");
    } else if (_activeTool == EditorTool.spawnResource) {
      await spawnUnitAligned(x: worldX, y: worldY, alliance: 3);
      _logAction("Spawned Gold Mine at (${worldX.toStringAsFixed(2)}, ${worldY.toStringAsFixed(2)})");
    } else if (_activeTool == EditorTool.spawnAether) {
      await spawnUnitAligned(x: worldX, y: worldY, alliance: 4);
      _logAction("Spawned Aether Rift at (${worldX.toStringAsFixed(2)}, ${worldY.toStringAsFixed(2)})");
    } else if (_activeTool == EditorTool.paintObstacle) {
      await paintObstacle(x: worldX, y: worldY, isObstacle: true);
      _logAction("Painted obstacle cell at (${worldX.toStringAsFixed(2)}, ${worldY.toStringAsFixed(2)})");
    } else if (_activeTool == EditorTool.eraseObstacle) {
      await paintObstacle(x: worldX, y: worldY, isObstacle: false);
      _logAction("Erased obstacle cell at (${worldX.toStringAsFixed(2)}, ${worldY.toStringAsFixed(2)})");
    } else if (_activeTool == EditorTool.raiseElevation) {
      await paintElevation(x: worldX, y: worldY, radius: _brushRadius, amount: _brushStrength);
      _logAction("Raised terrain elevation at (${worldX.toStringAsFixed(2)}, ${worldY.toStringAsFixed(2)})");
    } else if (_activeTool == EditorTool.lowerElevation) {
      await paintElevation(x: worldX, y: worldY, radius: _brushRadius, amount: -_brushStrength);
      _logAction("Lowered terrain elevation at (${worldX.toStringAsFixed(2)}, ${worldY.toStringAsFixed(2)})");
    }
  }

  void _handlePointerMove(PointerMoveEvent event) async {
    final worldX = _pixelToWorldX(event.localPosition.dx);
    final worldY = _pixelToWorldY(event.localPosition.dy);

    if (_activeTool == EditorTool.select && _dragStart != null) {
      setState(() {
        _dragEnd = event.localPosition;
      });
    } else if (_activeTool == EditorTool.paintObstacle && event.buttons == kPrimaryMouseButton) {
      await paintObstacle(x: worldX, y: worldY, isObstacle: true);
    } else if (_activeTool == EditorTool.eraseObstacle && event.buttons == kPrimaryMouseButton) {
      await paintObstacle(x: worldX, y: worldY, isObstacle: false);
    } else if (_activeTool == EditorTool.raiseElevation && event.buttons == kPrimaryMouseButton) {
      await paintElevation(x: worldX, y: worldY, radius: _brushRadius, amount: _brushStrength);
    } else if (_activeTool == EditorTool.lowerElevation && event.buttons == kPrimaryMouseButton) {
      await paintElevation(x: worldX, y: worldY, radius: _brushRadius, amount: -_brushStrength);
    }
  }

  void _handlePointerUp(PointerUpEvent event) async {
    if (_activeTool == EditorTool.select && _dragStart != null && _dragEnd != null) {
      final rect = Rect.fromPoints(_dragStart!, _dragEnd!);
      if (rect.width < 5.0 && rect.height < 5.0) {
        // Simple click select
        final worldX = _pixelToWorldX(_dragStart!.dx);
        final worldY = _pixelToWorldY(_dragStart!.dy);
        await handleInput(inputType: "select", x: worldX, y: worldY);
        _logAction("Selected unit at (${worldX.toStringAsFixed(2)}, ${worldY.toStringAsFixed(2)})");
      } else {
        // Drag box select
        final wX1 = _pixelToWorldX(_dragStart!.dx);
        final wY1 = _pixelToWorldY(_dragStart!.dy);
        final wX2 = _pixelToWorldX(_dragEnd!.dx);
        final wY2 = _pixelToWorldY(_dragEnd!.dy);
        await selectArea(x1: wX1, y1: wY1, x2: wX2, y2: wY2);
        _logAction("Box selected area from (${wX1.toStringAsFixed(2)}, ${wY1.toStringAsFixed(2)}) to (${wX2.toStringAsFixed(2)}, ${wY2.toStringAsFixed(2)})");
      }
      setState(() {
        _dragStart = null;
        _dragEnd = null;
      });
    }
  }

  @override
  Widget build(BuildContext context) {
    const isGameMode = String.fromEnvironment('MODE', defaultValue: 'editor') == 'game';
    return Scaffold(
      body: Row(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          // Left Panel (Width: 280) - Hierarchy & Maps (hidden in game mode)
          if (!isGameMode) _buildLeftPanel(),

          // Middle Canvas Area (Expanded)
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                if (!isGameMode) _buildToolbar() else _buildGameHud(),
                Expanded(
                  child: Container(
                    color: const Color(0xFF0C0C0E),
                    alignment: Alignment.center,
                    child: Center(
                      child: SingleChildScrollView(
                        child: Column(
                          mainAxisAlignment: mainbracingAlignment(),
                          children: [
                            if (!_initialized)
                              const CircularProgressIndicator()
                            else
                              MouseRegion(
                                cursor: SystemMouseCursors.precise,
                                child: Listener(
                                  onPointerDown: _handlePointerDown,
                                  onPointerMove: _handlePointerMove,
                                  onPointerUp: _handlePointerUp,
                                  behavior: HitTestBehavior.opaque,
                                  child: Stack(
                                    children: [
                                      Container(
                                        width: _width.toDouble(),
                                        height: _height.toDouble(),
                                        decoration: BoxDecoration(
                                          color: Colors.black,
                                          border: Border.all(color: _borderColor, width: 2),
                                          boxShadow: [
                                            BoxShadow(
                                              color: const Color(0x80000000),
                                              blurRadius: 10,
                                              offset: const Offset(0, 4),
                                            ),
                                          ],
                                        ),
                                        child: (_useZeroCopy && !kIsWeb && _textureId != null)
                                            ? Texture(textureId: _textureId!)
                                            : (_pixelImage != null
                                                ? RawImage(image: _pixelImage, filterQuality: ui.FilterQuality.none)
                                                : CustomPaint(
                                                    size: Size(_width.toDouble(), _height.toDouble()),
                                                    painter: RtsCanvasPainter(
                                                      units: _units,
                                                      mapGrid: _mapGrid,
                                                      mapElevation: _mapElevation,
                                                      camX: _camX,
                                                      camY: _camY,
                                                    ),
                                                  )),
                                      ),
                                      // Marquee box drawing overlay
                                      if (_activeTool == EditorTool.select && _dragStart != null && _dragEnd != null)
                                        Positioned.fromRect(
                                          rect: Rect.fromPoints(_dragStart!, _dragEnd!),
                                          child: Container(
                                            decoration: BoxDecoration(
                                              color: const Color(0x338B5CF6), // Semitransparent violet
                                              border: Border.all(color: const Color(0xFF8B5CF6), width: 1.5),
                                            ),
                                          ),
                                        ),
                                      // Victory/Defeat Banner Overlay with Campaign Progression
                                      if (_gameStatus == "VICTORY" || _gameStatus == "DEFEAT")
                                        Positioned(
                                          top: 20,
                                          left: 40,
                                          right: 40,
                                          child: Center(
                                            child: Container(
                                              padding: const EdgeInsets.symmetric(horizontal: 24, vertical: 16),
                                              decoration: BoxDecoration(
                                                color: _gameStatus == "VICTORY"
                                                    ? const Color(0xEE064E3B)
                                                    : const Color(0xEE7F1D1D),
                                                borderRadius: BorderRadius.circular(12),
                                                border: Border.all(
                                                  color: _gameStatus == "VICTORY"
                                                      ? const Color(0xFF34D399)
                                                      : const Color(0xFFF87171),
                                                  width: 2,
                                                ),
                                                boxShadow: const [
                                                  BoxShadow(
                                                    color: Colors.black87,
                                                    blurRadius: 16,
                                                    offset: Offset(0, 6),
                                                  ),
                                                ],
                                              ),
                                              child: Column(
                                                mainAxisSize: MainAxisSize.min,
                                                children: [
                                                  Text(
                                                    _gameStatus == "VICTORY"
                                                        ? (_selectedScenario.contains("Crucible Vale")
                                                            ? "CAMPAIGN VICTORY - THE VALE IS SECURED!"
                                                            : "VICTORY - SECTOR CLEARED!")
                                                        : "DEFEAT - ALL VANGUARD FORCES LOST!",
                                                    style: const TextStyle(
                                                      fontSize: 18,
                                                      fontWeight: FontWeight.bold,
                                                      color: Colors.white,
                                                      letterSpacing: 1.2,
                                                    ),
                                                    textAlign: TextAlign.center,
                                                  ),
                                                  const SizedBox(height: 12),
                                                  Row(
                                                    mainAxisSize: MainAxisSize.min,
                                                    children: [
                                                      if (_gameStatus == "VICTORY") ...[
                                                        if (_selectedScenario.contains("Iron Pass")) ...[
                                                          ElevatedButton.icon(
                                                            onPressed: () {
                                                              _loadScenarioTemplate("Mission 2: The Obsidian Spires");
                                                              setState(() {
                                                                _isPlaying = true;
                                                              });
                                                            },
                                                            icon: const Icon(Icons.arrow_forward, size: 16, color: Colors.white),
                                                            label: const Text("PROCEED TO MISSION 2", style: TextStyle(fontSize: 11, fontWeight: FontWeight.bold, color: Colors.white)),
                                                            style: ElevatedButton.styleFrom(
                                                              backgroundColor: const Color(0xFF059669),
                                                              padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 8),
                                                            ),
                                                          ),
                                                        ] else if (_selectedScenario.contains("Obsidian Spires")) ...[
                                                          ElevatedButton.icon(
                                                            onPressed: () {
                                                              _loadScenarioTemplate("Mission 3: Convergence at Crucible Vale");
                                                              setState(() {
                                                                _isPlaying = true;
                                                              });
                                                            },
                                                            icon: const Icon(Icons.arrow_forward, size: 16, color: Colors.white),
                                                            label: const Text("PROCEED TO MISSION 3", style: TextStyle(fontSize: 11, fontWeight: FontWeight.bold, color: Colors.white)),
                                                            style: ElevatedButton.styleFrom(
                                                              backgroundColor: const Color(0xFF059669),
                                                              padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 8),
                                                            ),
                                                          ),
                                                        ] else ...[
                                                          ElevatedButton.icon(
                                                            onPressed: () {
                                                              _loadScenarioTemplate("Mission 1: Siege of Iron Pass");
                                                              setState(() {
                                                                _isPlaying = true;
                                                              });
                                                            },
                                                            icon: const Icon(Icons.replay, size: 16, color: Colors.white),
                                                            label: const Text("REPLAY FULL CAMPAIGN", style: TextStyle(fontSize: 11, fontWeight: FontWeight.bold, color: Colors.white)),
                                                            style: ElevatedButton.styleFrom(
                                                              backgroundColor: const Color(0xFF059669),
                                                              padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 8),
                                                            ),
                                                          ),
                                                        ],
                                                        const SizedBox(width: 10),
                                                      ],
                                                      ElevatedButton.icon(
                                                        onPressed: () {
                                                          _loadScenarioTemplate(_selectedScenario);
                                                          setState(() {
                                                            _isPlaying = true;
                                                          });
                                                        },
                                                        icon: const Icon(Icons.refresh, size: 16, color: Colors.white),
                                                        label: Text(
                                                          _gameStatus == "VICTORY" ? "REPLAY MISSION" : "RETRY MISSION",
                                                          style: const TextStyle(fontSize: 11, fontWeight: FontWeight.bold, color: Colors.white),
                                                        ),
                                                        style: ElevatedButton.styleFrom(
                                                          backgroundColor: _gameStatus == "VICTORY"
                                                              ? const Color(0xFF374151)
                                                              : const Color(0xFFDC2626),
                                                          padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 8),
                                                        ),
                                                      ),
                                                    ],
                                                  ),
                                                ],
                                              ),
                                            ),
                                          ),
                                        ),
                                    ],
                                  ),
                                ),
                              ),
                          ],
                        ),
                      ),
                    ),
                  ),
                ),
                _buildStatusBar(),
              ],
            ),
          ),

          // Right Panel (Width: 280) - Properties Inspector (hidden in game mode)
          if (!isGameMode) _buildRightPanel(),
        ],
      ),
    );
  }

  MainAxisAlignment mainbracingAlignment() => MainAxisAlignment.center;

  void _loadScenarioTemplate(String scenario) async {
    _logAction("Loading scenario template: $scenario...");
    if (scenario.contains("Iron Pass")) {
      loadCampaignMission(missionIndex: 0);
    } else if (scenario.contains("Obsidian Spires")) {
      loadCampaignMission(missionIndex: 1);
    } else if (scenario.contains("Crucible Vale")) {
      loadCampaignMission(missionIndex: 2);
    } else {
      await loadScenario(scenarioName: scenario);
    }
    
    final grid = await getMapGrid();
    final elevation = await getMapElevation();
    final gold = await getPlayerGold();
    final aether = await getPlayerAether();
    final units = await getUnitList();
    
    setState(() {
      _selectedScenario = scenario;
      _mapGrid = grid;
      _mapElevation = elevation;
      _playerGold = gold;
      _playerAether = aether;
      _units = units;
      _gameStatus = "PLAYING";
    });
    _logAction("Loaded scenario template: $scenario.");
  }

  void _saveSceneToFile() async {
    final jsonStr = saveScene();
    _logAction("Saved scene JSON (${jsonStr.length} bytes)");
    final dir = Directory("$_projectFolder/scenes");
    if (!await dir.exists()) {
      await dir.create(recursive: true);
    }
    final file = File("$_projectFolder/scenes/${_packageNameController.text.trim()}.rtsscene");
    await file.writeAsString(jsonStr);
    _logAction("Wrote scene to ${file.path}");
    _loadProject();
  }

  void _loadSceneFromFile() async {
    final file = File("$_projectFolder/scenes/${_packageNameController.text.trim()}.rtsscene");
    if (await file.exists()) {
      final jsonStr = await file.readAsString();
      final ok = loadScene(jsonStr: jsonStr);
      if (ok) {
        final grid = await getMapGrid();
        final elevation = await getMapElevation();
        final gold = await getPlayerGold();
        final aether = await getPlayerAether();
        final units = await getUnitList();
        setState(() {
          _mapGrid = grid;
          _mapElevation = elevation;
          _playerGold = gold;
          _playerAether = aether;
          _units = units;
          _gameStatus = "PLAYING";
        });
        _logAction("Loaded scene from ${file.path}");
      }
    } else {
      _logAction("Scene file not found: ${file.path}");
    }
  }

  Future<void> _loadProject() async {
    if (kIsWeb) {
      setState(() {
        _projectFolder = "web_project";
        _projectScenes = ["siege_of_iron_pass.rtsscene", "obsidian_spires.rtsscene", "citadel_assault.rtsscene"];
        _projectAssets = [
          {"name": "Soldier Model", "type": "model", "path": "assets/soldier.glb"},
          {"name": "Terrain Texture", "type": "texture", "path": "assets/grass.png"},
        ];
      });
      _logAction("Web Project loaded (In-memory mode).");
      return;
    }
    final folderPath = _projectFolderController.text.trim();
    if (folderPath.isEmpty) {
      _logAction("Error: Project folder path cannot be empty.");
      return;
    }
    
    try {
      final dir = Directory(folderPath);
      final projectFile = File("$folderPath/project.json");
      
      if (!await dir.exists() || !await projectFile.exists()) {
        await dir.create(recursive: true);
        await Directory("$folderPath/assets").create(recursive: true);
        await Directory("$folderPath/maps").create(recursive: true);
        
        final defaultJson = {
          "projectName": folderPath.split("/").last,
          "version": "1.0.0",
          "settings": {
            "defaultGold": 500,
            "startingUnits": 0
          },
          "scenes": [],
          "assets": []
        };
        await projectFile.writeAsString(jsonEncode(defaultJson));
        _logAction("Created new project: $folderPath");
      }
      
      final content = await projectFile.readAsString();
      final data = jsonDecode(content);
      
      setState(() {
        _projectFolder = folderPath;
        _projectAssets = data["assets"] ?? [];
        _projectScenes = List<String>.from(data["scenes"] ?? []);
        _selectedAsset = null;
      });
      
      _logAction("Loaded project '$folderPath' successfully.");
    } catch (e) {
      _logAction("Error loading project: $e");
    }
  }

  Future<void> _saveProjectConfig() async {
    try {
      final projectFile = File("$_projectFolder/project.json");
      if (!await projectFile.exists()) return;
      final content = await projectFile.readAsString();
      final data = jsonDecode(content);
      data["scenes"] = _projectScenes;
      data["assets"] = _projectAssets;
      await projectFile.writeAsString(jsonEncode(data));
    } catch (e) {
      _logAction("Error saving project configuration: $e");
    }
  }

  void _saveMapPackage() async {
    final name = _packageNameController.text.trim();
    if (name.isEmpty) {
      _logAction("Error: Package name cannot be empty.");
      return;
    }
    
    final mapData = await saveMap();
    try {
      final dir = Directory("$_projectFolder/maps");
      if (!await dir.exists()) {
        await dir.create(recursive: true);
      }
      final file = File("$_projectFolder/maps/$name.rtsmap");
      await file.writeAsString(mapData);
      
      final relativePath = "maps/$name.rtsmap";
      if (!_projectScenes.contains(relativePath)) {
        setState(() {
          _projectScenes.add(relativePath);
        });
        await _saveProjectConfig();
      }
      
      _logAction("Successfully saved package: $_projectFolder/maps/$name.rtsmap");
    } catch (e) {
      _logAction("Failed to save map package: $e");
    }
  }

  void _loadMapPackage() async {
    final name = _packageNameController.text.trim();
    if (name.isEmpty) {
      _logAction("Error: Package name cannot be empty.");
      return;
    }
    
    try {
      final file = File("$_projectFolder/maps/$name.rtsmap");
      if (!await file.exists()) {
        _logAction("Error: Map package '$_projectFolder/maps/$name.rtsmap' not found.");
        return;
      }
      final mapData = await file.readAsString();
      final success = await loadMap(data: mapData);
      if (success) {
        final grid = await getMapGrid();
        final elevation = await getMapElevation();
        final units = await getUnitList();
        setState(() {
          _mapGrid = grid;
          _mapElevation = elevation;
          _units = units;
        });
        _logAction("Successfully loaded package: $_projectFolder/maps/$name.rtsmap");
      } else {
        _logAction("Error: Failed to parse map package data.");
      }
    } catch (e) {
      _logAction("Failed to load map package: $e");
    }
  }

  Widget _buildMiniMap() {
    if (_mapGrid.isEmpty || _mapElevation.isEmpty) return const SizedBox.shrink();
    return Container(
      margin: const EdgeInsets.symmetric(vertical: 8),
      padding: const EdgeInsets.all(4),
      decoration: BoxDecoration(
        color: Colors.black,
        border: Border.all(color: const Color(0xFF2D2D38)),
        borderRadius: BorderRadius.circular(4),
      ),
      child: GridView.builder(
        shrinkWrap: true,
        physics: const NeverScrollableScrollPhysics(),
        gridDelegate: const SliverGridDelegateWithFixedCrossAxisCount(
          crossAxisCount: 20,
          mainAxisSpacing: 0.5,
          crossAxisSpacing: 0.5,
        ),
        itemCount: 400,
        itemBuilder: (context, index) {
          final walkable = _mapGrid[index];
          final elevation = _mapElevation[index];
          
          Color color;
          if (!walkable) {
            // Obstacle: Slate grey
            color = const Color(0xFF4B5563);
          } else {
            // Walkable: Elevation gradient
            if (elevation <= 0.0) {
              // Deep grass
              color = const Color(0xFF047857);
            } else if (elevation <= 0.7) {
              // Light grass/hills
              color = const Color(0xFF10B981);
            } else if (elevation <= 1.5) {
              // Rocky hills
              color = const Color(0xFFB45309);
            } else {
              // Peaks
              color = Colors.white;
            }
          }
          
          return Container(
            color: color,
          );
        },
      ),
    );
  }

  Widget _buildMapOperationsTab() {
    return SingleChildScrollView(
      padding: const EdgeInsets.all(12),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          _buildSectionHeader("Map Operations"),
          const SizedBox(height: 8),
          Row(
            children: [
              Expanded(
                child: ElevatedButton.icon(
                  onPressed: () async {
                    final mapString = await saveMap();
                    _mapDataController.text = mapString;
                    _logAction("Saved map configuration (length: ${mapString.length}).");
                  },
                  icon: const Icon(Icons.download, size: 14),
                  label: const Text("Get Data"),
                  style: ElevatedButton.styleFrom(
                    backgroundColor: const Color(0xFF1F1F24),
                    padding: const EdgeInsets.symmetric(vertical: 10),
                  ),
                ),
              ),
              const SizedBox(width: 8),
              Expanded(
                child: ElevatedButton.icon(
                  onPressed: () async {
                    if (_mapDataController.text.trim().length == 400) {
                      final success = await loadMap(data: _mapDataController.text.trim());
                      if (success) {
                        _logAction("Loaded map configuration successfully.");
                      } else {
                        _logAction("Failed loading map. Verify grid size.");
                      }
                    } else {
                      _logAction("Error: Map data must be exactly 400 characters.");
                    }
                  },
                  icon: const Icon(Icons.upload, size: 14),
                  label: const Text("Load Data"),
                  style: ElevatedButton.styleFrom(
                    backgroundColor: const Color(0xFF1F1F24),
                    padding: const EdgeInsets.symmetric(vertical: 10),
                  ),
                ),
              ),
            ],
          ),
          const SizedBox(height: 8),
          TextField(
            controller: _mapDataController,
            maxLines: 4,
            decoration: InputDecoration(
              hintText: "Map data string (400 chars of 0s and 1s)...",
              hintStyle: const TextStyle(fontSize: 11, color: Colors.grey),
              filled: true,
              fillColor: const Color(0xFF18181C),
              border: OutlineInputBorder(
                borderRadius: BorderRadius.circular(6),
                borderSide: const BorderSide(color: Color(0xFF2D2D38)),
              ),
            ),
            style: const TextStyle(fontFamily: 'monospace', fontSize: 10, color: Colors.white),
          ),
          const SizedBox(height: 8),
          _buildMiniMap(),
          const SizedBox(height: 12),
          
          _buildSectionHeader("Scenario Templates"),
          const SizedBox(height: 8),
          Row(
            children: [
              Expanded(
                child: ElevatedButton(
                  onPressed: () => _loadScenarioTemplate("Skirmish"),
                  style: ElevatedButton.styleFrom(
                    backgroundColor: const Color(0xFF1E1B4B),
                    padding: const EdgeInsets.symmetric(vertical: 8),
                  ),
                  child: const Text("Skirmish", style: TextStyle(fontSize: 10, color: Colors.white)),
                ),
              ),
              const SizedBox(width: 4),
              Expanded(
                child: ElevatedButton(
                  onPressed: () => _loadScenarioTemplate("Mining Camp"),
                  style: ElevatedButton.styleFrom(
                    backgroundColor: const Color(0xFF1F2937),
                    padding: const EdgeInsets.symmetric(vertical: 8),
                  ),
                  child: const Text("Mining", style: TextStyle(fontSize: 10, color: Colors.white)),
                ),
              ),
              const SizedBox(width: 4),
              Expanded(
                child: ElevatedButton(
                  onPressed: () => _loadScenarioTemplate("Clear"),
                  style: ElevatedButton.styleFrom(
                    backgroundColor: const Color(0xFF7F1D1D),
                    padding: const EdgeInsets.symmetric(vertical: 8),
                  ),
                  child: const Text("Reset", style: TextStyle(fontSize: 10, color: Colors.white)),
                ),
              ),
            ],
          ),
          const SizedBox(height: 16),
          
          _buildSectionHeader("Publish Map Package"),
          const SizedBox(height: 8),
          TextField(
            controller: _packageNameController,
            decoration: InputDecoration(
              hintText: "Package name...",
              hintStyle: const TextStyle(fontSize: 11, color: Colors.grey),
              filled: true,
              fillColor: const Color(0xFF18181C),
              contentPadding: const EdgeInsets.symmetric(horizontal: 8, vertical: 8),
              border: OutlineInputBorder(
                borderRadius: BorderRadius.circular(6),
                borderSide: const BorderSide(color: Color(0xFF2D2D38)),
              ),
            ),
            style: const TextStyle(fontSize: 11, color: Colors.white),
          ),
          const SizedBox(height: 8),
          Row(
            children: [
              Expanded(
                child: ElevatedButton.icon(
                  onPressed: _saveMapPackage,
                  icon: const Icon(Icons.save, size: 12),
                  label: const Text("Save", style: TextStyle(fontSize: 10)),
                  style: ElevatedButton.styleFrom(
                    backgroundColor: const Color(0xFF1E1E24),
                    padding: const EdgeInsets.symmetric(vertical: 8),
                  ),
                ),
              ),
              const SizedBox(width: 6),
              Expanded(
                child: ElevatedButton.icon(
                  onPressed: _loadMapPackage,
                  icon: const Icon(Icons.folder_open, size: 12),
                  label: const Text("Load", style: TextStyle(fontSize: 10)),
                  style: ElevatedButton.styleFrom(
                    backgroundColor: const Color(0xFF1E1E24),
                    padding: const EdgeInsets.symmetric(vertical: 8),
                  ),
                ),
              ),
            ],
          ),
          const SizedBox(height: 16),
          
          _buildSectionHeader("Brush Controls"),
          const SizedBox(height: 8),
          Text("Brush Size: ${_brushRadius.toStringAsFixed(2)}", style: const TextStyle(fontSize: 11)),
          Slider(
            value: _brushRadius,
            min: 0.05,
            max: 0.5,
            divisions: 9,
            onChanged: (val) {
              setState(() {
                _brushRadius = val;
              });
            },
          ),
          Text("Brush Strength: ${_brushStrength.toStringAsFixed(2)}", style: const TextStyle(fontSize: 11)),
          Slider(
            value: _brushStrength,
            min: 0.02,
            max: 0.4,
            divisions: 19,
            onChanged: (val) {
              setState(() {
                _brushStrength = val;
              });
            },
          ),
          const SizedBox(height: 12),
          Row(
            children: [
              Expanded(
                child: OutlinedButton(
                  onPressed: () async {
                    await clearUnits();
                    _logAction("Despawned all units.");
                  },
                  child: const Text("Clear Units", style: TextStyle(fontSize: 10, color: Colors.grey)),
                ),
              ),
              const SizedBox(width: 6),
              Expanded(
                child: OutlinedButton(
                  onPressed: () async {
                    // Paint map with walkable cells (all 1s)
                    final emptyMap = "1" * 400;
                    await loadMap(data: emptyMap);
                    _logAction("Cleared all map obstacles.");
                  },
                  child: const Text("Clear Obstacles", style: TextStyle(fontSize: 11)),
                ),
              ),
            ],
          ),
          const SizedBox(height: 16),
          _buildSectionHeader("Render Settings"),
          const SizedBox(height: 8),
          Row(
            children: [
              Checkbox(
                value: _useZeroCopy,
                activeColor: const Color(0xFF8B5CF6),
                onChanged: (val) {
                  setState(() {
                    _useZeroCopy = val ?? false;
                  });
                  _logAction(_useZeroCopy 
                      ? "Enabled Zero-Copy GPU texture sharing." 
                      : "Disabled Zero-Copy GPU texture sharing (using CPU pixel buffer fallback).");
                },
              ),
              const Expanded(
                child: Text(
                  "Zero-Copy GPU Sharing",
                  style: TextStyle(fontSize: 11, color: Colors.white),
                ),
              ),
            ],
          ),
          const SizedBox(height: 20),
          
          _buildSectionHeader("Entity Hierarchy (${_units.length})"),
          const SizedBox(height: 8),
          if (_units.isEmpty)
            Container(
              padding: const EdgeInsets.all(16),
              decoration: BoxDecoration(
                color: const Color(0xFF18181C),
                borderRadius: BorderRadius.circular(6),
              ),
              child: const Text("No units spawned yet. Shift+Click or use the Spawn Tool to add units.", textAlign: TextAlign.center, style: TextStyle(fontSize: 12)),
            )
          else
            ListView.separated(
              shrinkWrap: true,
              physics: const NeverScrollableScrollPhysics(),
              itemCount: _units.length,
              separatorBuilder: (c, i) => const SizedBox(height: 4),
              itemBuilder: (context, index) {
                final u = _units[index];
                final shortId = u.id.toString().substring(math.max(0, u.id.toString().length - 4));
                final colorVal = Color.fromARGB(
                  255, 
                  (u.colorR * 255).toInt().clamp(0, 255), 
                  (u.colorG * 255).toInt().clamp(0, 255), 
                  (u.colorB * 255).toInt().clamp(0, 255)
                );
                return InkWell(
                  onTap: () async {
                    await handleInput(inputType: "select", x: u.x, y: u.y);
                    _logAction("Selected unit $shortId via hierarchy click.");
                  },
                  child: Container(
                    padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 6),
                    decoration: BoxDecoration(
                      color: u.isSelected ? const Color(0xFF1E1B4B) : const Color(0xFF18181C),
                      border: Border.all(
                        color: u.isSelected ? const Color(0xFF8B5CF6) : const Color(0xFF2D2D38),
                        width: 1,
                      ),
                      borderRadius: BorderRadius.circular(4),
                    ),
                    child: Row(
                      children: [
                        Container(
                          width: 8,
                          height: 8,
                          decoration: BoxDecoration(color: colorVal, shape: BoxShape.circle),
                        ),
                        const SizedBox(width: 8),
                        Text(
                          "Unit #$shortId", 
                          style: TextStyle(
                            fontWeight: u.isSelected ? FontWeight.bold : FontWeight.normal,
                            color: u.isSelected ? Colors.white : const Color(0xFFE5E7EB)
                          )
                        ),
                        const Spacer(),
                        Text("(${u.x.toStringAsFixed(1)}, ${u.y.toStringAsFixed(1)})", style: const TextStyle(fontSize: 10, fontFamily: 'monospace')),
                      ],
                    ),
                  ),
                );
              },
            ),
        ],
      ),
    );
  }

  Widget _buildAssetLibraryTab() {
    return SingleChildScrollView(
      padding: const EdgeInsets.all(12),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          _buildSectionHeader("Project Assets"),
          const SizedBox(height: 8),
          if (_projectAssets.isEmpty)
            const Padding(
              padding: EdgeInsets.symmetric(vertical: 24.0),
              child: Text(
                "No assets registered. Copy images to 'assets/' and click 'Register New Asset'.",
                textAlign: TextAlign.center,
                style: TextStyle(fontSize: 11, color: Colors.grey),
              ),
            )
          else
            ListView.builder(
              shrinkWrap: true,
              physics: const NeverScrollableScrollPhysics(),
              itemCount: _projectAssets.length,
              itemBuilder: (context, index) {
                final asset = _projectAssets[index];
                final isSelected = _selectedAsset == asset;
                final imagePath = "$_projectFolder/${asset['path']}";
                final file = File(imagePath);
                
                return Card(
                  color: isSelected ? const Color(0xFF1E1B4B) : const Color(0xFF141416),
                  shape: RoundedRectangleBorder(
                    borderRadius: BorderRadius.circular(6),
                    side: BorderSide(
                      color: isSelected ? const Color(0xFF8B5CF6) : const Color(0xFF2D2D38),
                      width: 1,
                    ),
                  ),
                  child: InkWell(
                    onTap: () {
                      setState(() {
                        _selectedAsset = asset;
                      });
                    },
                    child: Padding(
                      padding: const EdgeInsets.all(8.0),
                      child: Row(
                        children: [
                          Container(
                            width: 36,
                            height: 36,
                            decoration: BoxDecoration(
                              color: const Color(0xFF1E1E24),
                              borderRadius: BorderRadius.circular(4),
                              border: Border.all(color: const Color(0xFF2D2D38)),
                            ),
                            child: file.existsSync()
                                ? ClipRRect(
                                    borderRadius: BorderRadius.circular(3),
                                    child: Image.file(
                                      file,
                                      fit: BoxFit.cover,
                                    ),
                                  )
                                : const Icon(Icons.broken_image, size: 16, color: Colors.grey),
                          ),
                          const SizedBox(width: 10),
                          Expanded(
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: [
                                Text(
                                  asset["name"] ?? "Unnamed Asset",
                                  style: const TextStyle(fontSize: 11, fontWeight: FontWeight.bold, color: Colors.white),
                                  overflow: TextOverflow.ellipsis,
                                ),
                                const SizedBox(height: 2),
                                Text(
                                  "Type: ${asset['type'] ?? 'Icon'}",
                                  style: const TextStyle(fontSize: 9, color: Colors.grey),
                                ),
                              ],
                            ),
                          ),
                        ],
                      ),
                    ),
                  ),
                );
              },
            ),
          const SizedBox(height: 12),
          ElevatedButton.icon(
            onPressed: _showRegisterAssetDialog,
            icon: const Icon(Icons.add, size: 14),
            label: const Text("Register New Asset", style: TextStyle(fontSize: 11)),
            style: ElevatedButton.styleFrom(
              backgroundColor: const Color(0xFF1E1E24),
              padding: const EdgeInsets.symmetric(vertical: 10),
            ),
          ),
        ],
      ),
    );
  }

  void _showRegisterAssetDialog() {
    final nameCtrl = TextEditingController();
    final pathCtrl = TextEditingController(text: "assets/");
    final descCtrl = TextEditingController();
    String selectedType = "Icon";

    showDialog(
      context: context,
      builder: (context) {
        return StatefulBuilder(
          builder: (context, setDialogState) {
            return AlertDialog(
              title: const Text("Register Visual Asset"),
              backgroundColor: const Color(0xFF18181C),
              shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(8), side: const BorderSide(color: Color(0xFF2D2D38))),
              content: SingleChildScrollView(
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    TextField(
                      controller: nameCtrl,
                      decoration: const InputDecoration(labelText: "Asset Name", labelStyle: TextStyle(fontSize: 12)),
                      style: const TextStyle(fontSize: 12, color: Colors.white),
                    ),
                    const SizedBox(height: 8),
                    TextField(
                      controller: pathCtrl,
                      decoration: const InputDecoration(labelText: "Relative Path (from project root)", labelStyle: TextStyle(fontSize: 12)),
                      style: const TextStyle(fontSize: 12, color: Colors.white),
                    ),
                    const SizedBox(height: 8),
                    TextField(
                      controller: descCtrl,
                      decoration: const InputDecoration(labelText: "Description", labelStyle: TextStyle(fontSize: 12)),
                      style: const TextStyle(fontSize: 12, color: Colors.white),
                    ),
                    const SizedBox(height: 12),
                    Row(
                      children: [
                        const Text("Asset Type: ", style: TextStyle(fontSize: 12)),
                        DropdownButton<String>(
                          value: selectedType,
                          dropdownColor: const Color(0xFF18181C),
                          items: ["Icon", "Texture", "Model"].map((type) {
                            return DropdownMenuItem(
                              value: type,
                              child: Text(type, style: const TextStyle(fontSize: 12)),
                            );
                          }).toList(),
                          onChanged: (val) {
                            if (val != null) {
                              setDialogState(() {
                                selectedType = val;
                              });
                            }
                          },
                        ),
                      ],
                    ),
                  ],
                ),
              ),
              actions: [
                TextButton(
                  onPressed: () => Navigator.pop(context),
                  child: const Text("Cancel"),
                ),
                ElevatedButton(
                  onPressed: () async {
                    final name = nameCtrl.text.trim();
                    final path = pathCtrl.text.trim();
                    final desc = descCtrl.text.trim();
                    if (name.isNotEmpty && path.isNotEmpty) {
                      final newAsset = {
                        "name": name,
                        "path": path,
                        "type": selectedType,
                        "description": desc,
                      };
                      setState(() {
                        _projectAssets.add(newAsset);
                      });
                      await _saveProjectConfig();
                      _logAction("Registered new asset '$name' in project.");
                    }
                    if (context.mounted) {
                      Navigator.pop(context);
                    }
                  },
                  child: const Text("Register"),
                ),
              ],
            );
          },
        );
      },
    );
  }

  // Left Panel Widget
  Widget _buildLeftPanel() {
    return Container(
      width: 280,
      decoration: const BoxDecoration(
        color: Color(0xFF141416),
        border: Border(right: BorderSide(color: Color(0xFF2D2D38), width: 1)),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          // Studio Logo Header
          Container(
            padding: const EdgeInsets.all(16),
            decoration: const BoxDecoration(
              border: Border(bottom: BorderSide(color: Color(0xFF2D2D38), width: 1)),
              gradient: LinearGradient(
                colors: [Color(0xFF1E1B4B), Color(0xFF141416)],
                begin: Alignment.topLeft,
                end: Alignment.bottomRight,
              ),
            ),
            child: Row(
              children: [
                Container(
                  padding: const EdgeInsets.all(6),
                  decoration: BoxDecoration(
                    color: const Color(0x338B5CF6),
                    borderRadius: BorderRadius.circular(6),
                  ),
                  child: const Icon(Icons.rocket_launch, color: Color(0xFF8B5CF6), size: 20),
                ),
                const SizedBox(width: 10),
                const Expanded(
                  child: Text(
                    "QUICK-RTS STUDIO",
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(
                      fontSize: 15,
                      fontWeight: FontWeight.bold,
                      letterSpacing: 1.0,
                      color: Colors.white,
                    ),
                  ),
                ),
              ],
            ),
          ),
          
          // Project Folder Select Panel
          Container(
            padding: const EdgeInsets.all(12),
            decoration: const BoxDecoration(
              border: Border(bottom: BorderSide(color: Color(0xFF2D2D38), width: 1)),
              color: Color(0xFF1A1A1E),
            ),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                const Text(
                  "ACTIVE PROJECT FOLDER:",
                  style: TextStyle(fontSize: 9, fontWeight: FontWeight.bold, color: Colors.grey, letterSpacing: 0.5),
                ),
                const SizedBox(height: 6),
                Row(
                  children: [
                    Expanded(
                      child: SizedBox(
                        height: 32,
                        child: TextField(
                          controller: _projectFolderController,
                          decoration: InputDecoration(
                            hintText: "projects/default_project",
                            hintStyle: const TextStyle(fontSize: 10, color: Colors.grey),
                            filled: true,
                            fillColor: const Color(0xFF141416),
                            contentPadding: const EdgeInsets.symmetric(horizontal: 8, vertical: 0),
                            border: OutlineInputBorder(
                              borderRadius: BorderRadius.circular(4),
                              borderSide: const BorderSide(color: Color(0xFF2D2D38)),
                            ),
                          ),
                          style: const TextStyle(fontSize: 11, color: Colors.white),
                        ),
                      ),
                    ),
                    const SizedBox(width: 6),
                    ElevatedButton(
                      onPressed: _loadProject,
                      style: ElevatedButton.styleFrom(
                        backgroundColor: const Color(0xFF8B5CF6),
                        padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 0),
                        minimumSize: const Size(40, 32),
                        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(4)),
                      ),
                      child: const Text("Load", style: TextStyle(fontSize: 10, fontWeight: FontWeight.bold, color: Colors.white)),
                    ),
                  ],
                ),
              ],
            ),
          ),
          
          // Left Panel Tabs
          Container(
            height: 36,
            decoration: const BoxDecoration(
              border: Border(bottom: BorderSide(color: Color(0xFF2D2D38), width: 1)),
              color: Color(0xFF111113),
            ),
            child: Row(
              children: [
                Expanded(
                  child: InkWell(
                    onTap: () => setState(() => _leftPanelTabIndex = 0),
                    child: Container(
                      alignment: Alignment.center,
                      decoration: BoxDecoration(
                        border: Border(
                          bottom: BorderSide(
                            color: _leftPanelTabIndex == 0 ? const Color(0xFF8B5CF6) : Colors.transparent,
                            width: 2,
                          ),
                        ),
                      ),
                      child: Text(
                        "MAP & OPERATIONS",
                        style: TextStyle(
                          fontSize: 10,
                          fontWeight: FontWeight.bold,
                          color: _leftPanelTabIndex == 0 ? Colors.white : Colors.grey,
                        ),
                      ),
                    ),
                  ),
                ),
                Expanded(
                  child: InkWell(
                    onTap: () => setState(() => _leftPanelTabIndex = 1),
                    child: Container(
                      alignment: Alignment.center,
                      decoration: BoxDecoration(
                        border: Border(
                          bottom: BorderSide(
                            color: _leftPanelTabIndex == 1 ? const Color(0xFF8B5CF6) : Colors.transparent,
                            width: 2,
                          ),
                        ),
                      ),
                      child: Text(
                        "ASSET LIBRARY",
                        style: TextStyle(
                          fontSize: 10,
                          fontWeight: FontWeight.bold,
                          color: _leftPanelTabIndex == 1 ? Colors.white : Colors.grey,
                        ),
                      ),
                    ),
                  ),
                ),
              ],
            ),
          ),
          
          Expanded(
            child: _leftPanelTabIndex == 0
                ? _buildMapOperationsTab()
                : _buildAssetLibraryTab(),
          ),
          
          // Terminal Log panel (bottom of left column)
          Container(
            height: 160,
            decoration: const BoxDecoration(
              color: Color(0xFF0F0F11),
              border: Border(top: BorderSide(color: Color(0xFF2D2D38), width: 1)),
            ),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Container(
                  padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
                  color: const Color(0xFF18181C),
                  child: const Text("SYSTEM LOGS", style: TextStyle(fontSize: 10, fontWeight: FontWeight.bold, letterSpacing: 0.8)),
                ),
                Expanded(
                  child: ListView.builder(
                    padding: const EdgeInsets.all(8),
                    itemCount: _logs.length,
                    itemBuilder: (c, i) => Text(
                      _logs[i],
                      style: const TextStyle(fontFamily: 'monospace', fontSize: 10, color: Color(0xFF10B981)),
                    ),
                  ),
                ),
              ],
            ),
          )
        ],
      ),
    );
  }

  // Right Panel Widget
  Widget _buildRightPanel() {
    final selectedUnits = _units.where((u) => u.isSelected).toList();
    final isSelected = selectedUnits.isNotEmpty;

    return Container(
      width: 280,
      decoration: const BoxDecoration(
        color: Color(0xFF141416),
        border: Border(left: BorderSide(color: Color(0xFF2D2D38), width: 1)),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Container(
            padding: const EdgeInsets.all(16),
            decoration: const BoxDecoration(
              border: Border(bottom: BorderSide(color: Color(0xFF2D2D38), width: 1)),
            ),
            child: const Text(
              "PROPERTIES INSPECTOR",
              style: TextStyle(fontSize: 13, fontWeight: FontWeight.bold, letterSpacing: 0.8),
            ),
          ),
          Expanded(
            child: isSelected 
              ? SingleChildScrollView(
                  padding: const EdgeInsets.all(16),
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [
                      Container(
                        padding: const EdgeInsets.all(12),
                        decoration: BoxDecoration(
                          color: const Color(0xFF1E1B4B),
                          borderRadius: BorderRadius.circular(6),
                          border: Border.all(color: const Color(0xFF8B5CF6), width: 1),
                        ),
                        child: Text(
                          "${selectedUnits.length} Unit(s) Selected",
                          style: const TextStyle(fontWeight: FontWeight.bold, color: Colors.white, fontSize: 14),
                          textAlign: TextAlign.center,
                        ),
                      ),
                      const SizedBox(height: 20),
                      if (selectedUnits.length == 1) ...[
                        _buildSectionHeader("Combat & Stats"),
                        const SizedBox(height: 10),
                        Text(
                          "Faction: ${selectedUnits.first.alliance == 0 ? 'Iron Vanguard (Player)' : selectedUnits.first.alliance == 1 ? 'Crimson Swarm (Enemy)' : selectedUnits.first.alliance == 2 ? 'Obsidian Order (Enemy)' : selectedUnits.first.alliance == 4 ? 'Neutral Aether Rift' : 'Neutral Gold Mine'}",
                          style: TextStyle(
                            fontWeight: FontWeight.bold,
                            color: selectedUnits.first.alliance == 0
                                ? const Color(0xFF34D399)
                                : selectedUnits.first.alliance == 1
                                    ? const Color(0xFFEF4444)
                                    : selectedUnits.first.alliance == 2
                                        ? const Color(0xFFA855F7)
                                        : selectedUnits.first.alliance == 4
                                            ? const Color(0xFF38BDF8)
                                            : const Color(0xFFFBBF24),
                          ),
                        ),
                        const SizedBox(height: 8),
                        if (selectedUnits.first.alliance == 3 || selectedUnits.first.alliance == 4 || selectedUnits.first.goldRemaining > 0) ...[
                          Text(selectedUnits.first.alliance == 4 ? "Aether Remaining: ${selectedUnits.first.goldRemaining}" : "Gold Remaining: ${selectedUnits.first.goldRemaining}"),
                          const SizedBox(height: 4),
                          LinearProgressIndicator(
                            value: selectedUnits.first.goldRemaining / (selectedUnits.first.alliance == 4 ? 500.0 : 1000.0),
                            color: selectedUnits.first.alliance == 4 ? const Color(0xFF38BDF8) : const Color(0xFFFBBF24),
                            backgroundColor: Colors.black26,
                          ),
                        ] else ...[
                          Text("HP: ${selectedUnits.first.hp.toStringAsFixed(0)} / ${selectedUnits.first.maxHp.toStringAsFixed(0)}"),
                          const SizedBox(height: 4),
                          LinearProgressIndicator(
                            value: selectedUnits.first.maxHp > 0 ? (selectedUnits.first.hp / selectedUnits.first.maxHp).clamp(0.0, 1.0) : 1.0,
                            color: const Color(0xFF10B981),
                            backgroundColor: Colors.black26,
                          ),
                        ],
                        const SizedBox(height: 20),
                      ],
                      _buildSectionHeader("Movement Properties"),
                      const SizedBox(height: 10),
                      Text("Speed: ${_inspectorSpeed.toStringAsFixed(1)}"),
                      Slider(
                        value: _inspectorSpeed,
                        min: 0.5,
                        max: 6.0,
                        divisions: 11,
                        activeColor: const Color(0xFF8B5CF6),
                        onChanged: (val) {
                          setState(() {
                            _inspectorSpeed = val;
                          });
                          _applyProperties();
                        },
                      ),
                      
                      const SizedBox(height: 20),
                      
                      _buildSectionHeader("Aesthetic Customization"),
                      const SizedBox(height: 10),
                      Text("Color - Red: ${(_inspectorR * 255).toInt()}"),
                      Slider(
                        value: _inspectorR,
                        activeColor: Colors.red,
                        onChanged: (val) {
                          setState(() => _inspectorR = val);
                          _applyProperties();
                        },
                      ),
                      Text("Color - Green: ${(_inspectorG * 255).toInt()}"),
                      Slider(
                        value: _inspectorG,
                        activeColor: Colors.green,
                        onChanged: (val) {
                          setState(() => _inspectorG = val);
                          _applyProperties();
                        },
                      ),
                      Text("Color - Blue: ${(_inspectorB * 255).toInt()}"),
                      Slider(
                        value: _inspectorB,
                        activeColor: Colors.blue,
                        onChanged: (val) {
                          setState(() => _inspectorB = val);
                          _applyProperties();
                        },
                      ),
                      
                      const SizedBox(height: 30),
                      
                      ElevatedButton.icon(
                        onPressed: () async {
                          await despawnSelected();
                          _logAction("Despawned selected units.");
                        },
                        icon: const Icon(Icons.delete_forever),
                        label: const Text("Despawn Selected"),
                        style: ElevatedButton.styleFrom(
                          backgroundColor: Colors.redAccent,
                          padding: const EdgeInsets.symmetric(vertical: 12),
                        ),
                      ),
                    ],
                  ),
                )
              : (_selectedAsset != null
                  ? SingleChildScrollView(
                      padding: const EdgeInsets.all(16),
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.stretch,
                        children: [
                          Container(
                            padding: const EdgeInsets.all(12),
                            decoration: BoxDecoration(
                              color: const Color(0xFF1E1B4B),
                              borderRadius: BorderRadius.circular(6),
                              border: Border.all(color: const Color(0xFF8B5CF6), width: 1),
                            ),
                            child: Text(
                              _selectedAsset!["name"] ?? "Asset Inspector",
                              style: const TextStyle(fontWeight: FontWeight.bold, color: Colors.white, fontSize: 14),
                              textAlign: TextAlign.center,
                            ),
                          ),
                          const SizedBox(height: 20),
                          _buildSectionHeader("Asset Details"),
                          const SizedBox(height: 10),
                          Text("Type: ${_selectedAsset!['type']}", style: const TextStyle(fontWeight: FontWeight.bold)),
                          const SizedBox(height: 6),
                          Text("Path: $_projectFolder/${_selectedAsset!['path']}", style: const TextStyle(fontSize: 11, color: Colors.grey)),
                          const SizedBox(height: 10),
                          Text("Description: ${_selectedAsset!['description'] ?? 'No description.'}", style: const TextStyle(fontSize: 11)),
                          const SizedBox(height: 20),
                          _buildSectionHeader("Visual Preview"),
                          const SizedBox(height: 12),
                          Container(
                            height: 200,
                            decoration: BoxDecoration(
                              color: const Color(0xFF1E1E24),
                              borderRadius: BorderRadius.circular(6),
                              border: Border.all(color: const Color(0xFF2D2D38)),
                            ),
                            child: ClipRRect(
                              borderRadius: BorderRadius.circular(5),
                              child: Image.file(
                                File("$_projectFolder/${_selectedAsset!['path']}"),
                                fit: BoxFit.cover,
                              ),
                            ),
                          ),
                          const SizedBox(height: 20),
                          ElevatedButton.icon(
                            onPressed: () {
                              setState(() {
                                _projectAssets.remove(_selectedAsset);
                                _selectedAsset = null;
                              });
                              _saveProjectConfig();
                              _logAction("Unregistered asset from library.");
                            },
                            icon: const Icon(Icons.delete),
                            label: const Text("Unregister Asset"),
                            style: ElevatedButton.styleFrom(backgroundColor: Colors.red.shade700),
                          ),
                        ],
                      ),
                    )
                  : const Center(
                      child: Padding(
                        padding: EdgeInsets.all(32.0),
                        child: Text(
                          "Select one or more units inside the view space to inspect properties, or select an asset in the Asset Library to view details.",
                          textAlign: TextAlign.center,
                          style: TextStyle(color: Colors.grey),
                        ),
                      ),
                    )),
          ),
        ],
      ),
    );
  }

  void _applyProperties() async {
    final selectedUnits = _units.where((u) => u.isSelected).toList();
    for (final u in selectedUnits) {
      await setUnitProperties(
        idBits: u.id,
        speed: _inspectorSpeed,
        r: _inspectorR,
        g: _inspectorG,
        b: _inspectorB,
      );
    }
  }

  // Section header builder
  Widget _buildSectionHeader(String title) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(
          title.toUpperCase(),
          style: const TextStyle(fontSize: 10, fontWeight: FontWeight.bold, letterSpacing: 0.8, color: Color(0xFF06B6D4)),
        ),
        const SizedBox(height: 2),
        const Divider(color: Color(0xFF2D2D38), height: 1),
      ],
    );
  }

  // Streamlined RTS Game HUD (for MODE=game)
  Widget _buildGameHud() {
    final vanguardCount = _units.where((u) => u.alliance == 0).length;
    final hostileCount = _units.where((u) => u.alliance == 1 || u.alliance == 2).length;

    String objectiveText = "Repel Crimson Swarm & destroy the Hive";
    if (_selectedScenario.contains("Obsidian Spires")) {
      objectiveText = "Mine Aether & eliminate Obsidian Sentinels";
    } else if (_selectedScenario.contains("Crucible Vale")) {
      objectiveText = "Survive dual flank & eradicate Swarm and Obsidian forces";
    }

    return Container(
      height: 48,
      padding: const EdgeInsets.symmetric(horizontal: 16),
      decoration: const BoxDecoration(
        color: Color(0xFF111115),
        border: Border(bottom: BorderSide(color: Color(0xFF2D2D38), width: 1)),
      ),
      child: Row(
        children: [
          Row(
            children: [
              const Icon(Icons.shield, color: Color(0xFF34D399), size: 18),
              const SizedBox(width: 8),
              Text(
                _selectedScenario.toUpperCase(),
                style: const TextStyle(fontWeight: FontWeight.bold, fontSize: 12, color: Colors.white, letterSpacing: 0.8),
              ),
            ],
          ),
          const SizedBox(width: 16),
          Expanded(
            child: Container(
              padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
              decoration: BoxDecoration(
                color: const Color(0xFF1E1E24),
                borderRadius: BorderRadius.circular(6),
                border: Border.all(color: const Color(0xFF374151)),
              ),
              child: Text(
                "OBJECTIVE: $objectiveText",
                style: const TextStyle(fontSize: 11, fontWeight: FontWeight.w600, color: Color(0xFFD1D5DB)),
                overflow: TextOverflow.ellipsis,
              ),
            ),
          ),
          const SizedBox(width: 16),
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
            decoration: BoxDecoration(
              color: const Color(0xFF1C1917),
              borderRadius: BorderRadius.circular(4),
              border: Border.all(color: const Color(0xFF78350F)),
            ),
            child: Row(
              children: [
                const Icon(Icons.monetization_on, color: Color(0xFFFBBF24), size: 14),
                const SizedBox(width: 4),
                Text("$_playerGold", style: const TextStyle(color: Color(0xFFFBBF24), fontWeight: FontWeight.bold, fontSize: 11)),
              ],
            ),
          ),
          const SizedBox(width: 8),
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
            decoration: BoxDecoration(
              color: const Color(0xFF0C1929),
              borderRadius: BorderRadius.circular(4),
              border: Border.all(color: const Color(0xFF0284C7)),
            ),
            child: Row(
              children: [
                const Icon(Icons.diamond, color: Color(0xFF38BDF8), size: 14),
                const SizedBox(width: 4),
                Text("$_playerAether", style: const TextStyle(color: Color(0xFF38BDF8), fontWeight: FontWeight.bold, fontSize: 11)),
              ],
            ),
          ),
          const SizedBox(width: 12),
          Text("Vanguard: $vanguardCount", style: const TextStyle(color: Color(0xFF34D399), fontWeight: FontWeight.bold, fontSize: 11)),
          const SizedBox(width: 8),
          Text("Hostiles: $hostileCount", style: const TextStyle(color: Color(0xFFEF4444), fontWeight: FontWeight.bold, fontSize: 11)),
          const SizedBox(width: 12),
          ElevatedButton.icon(
            onPressed: () {
              setState(() {
                _isPlaying = !_isPlaying;
              });
            },
            icon: Icon(_isPlaying ? Icons.pause : Icons.play_arrow, size: 14, color: Colors.white),
            label: Text(_isPlaying ? "PAUSE" : "PLAY", style: const TextStyle(fontSize: 10, fontWeight: FontWeight.bold, color: Colors.white)),
            style: ElevatedButton.styleFrom(
              backgroundColor: _isPlaying ? Colors.red.shade700 : const Color(0xFF047857),
              padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
            ),
          ),
        ],
      ),
    );
  }

  // Central Editor View Toolbar Widget
  Widget _buildToolbar() {
    return Container(
      height: 48,
      padding: const EdgeInsets.symmetric(horizontal: 16),
      decoration: const BoxDecoration(
        color: Color(0xFF141416),
        border: Border(bottom: BorderSide(color: Color(0xFF2D2D38), width: 1)),
      ),
      child: SingleChildScrollView(
        scrollDirection: Axis.horizontal,
        child: Row(
          children: [
            const Text("SCENARIO:", style: TextStyle(fontSize: 10, fontWeight: FontWeight.bold, color: Colors.grey, letterSpacing: 0.5)),
            const SizedBox(width: 8),
            DropdownButton<String>(
              value: _selectedScenario,
              dropdownColor: const Color(0xFF18181C),
              style: const TextStyle(fontSize: 11, color: Colors.white, fontWeight: FontWeight.bold),
              underline: const SizedBox.shrink(),
              items: [
                "Mission 1: Siege of Iron Pass",
                "Mission 2: The Obsidian Spires",
                "Mission 3: Convergence at Crucible Vale",
                "Skirmish",
                "Mining Camp",
              ].map((s) {
                return DropdownMenuItem(
                  value: s,
                  child: Text(s),
                );
              }).toList(),
              onChanged: (val) {
                if (val != null) {
                  setState(() {
                    _selectedScenario = val;
                  });
                  _loadScenarioTemplate(val);
                }
              },
            ),
            const SizedBox(width: 12),
            ElevatedButton.icon(
              onPressed: _publishGame,
              icon: const Icon(Icons.publish, size: 14, color: Colors.white),
              label: const Text("PUBLISH GAME", style: TextStyle(fontSize: 10, fontWeight: FontWeight.bold, color: Colors.white)),
              style: ElevatedButton.styleFrom(
                backgroundColor: const Color(0xFF8B5CF6),
                padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
                shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(4)),
              ),
            ),
            const SizedBox(width: 8),
            ElevatedButton.icon(
              onPressed: _saveSceneToFile,
              icon: const Icon(Icons.save, size: 14, color: Colors.white),
              label: const Text("SAVE SCENE", style: TextStyle(fontSize: 10, fontWeight: FontWeight.bold, color: Colors.white)),
              style: ElevatedButton.styleFrom(
                backgroundColor: const Color(0xFF2563EB),
                padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 8),
                shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(4)),
              ),
            ),
            const SizedBox(width: 8),
            ElevatedButton.icon(
              onPressed: _loadSceneFromFile,
              icon: const Icon(Icons.folder_open, size: 14, color: Colors.white),
              label: const Text("LOAD SCENE", style: TextStyle(fontSize: 10, fontWeight: FontWeight.bold, color: Colors.white)),
              style: ElevatedButton.styleFrom(
                backgroundColor: const Color(0xFF4B5563),
                padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 8),
                shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(4)),
              ),
            ),
            const SizedBox(width: 16),
            const Text("TOOLS:", style: TextStyle(fontSize: 10, fontWeight: FontWeight.bold, color: Colors.grey, letterSpacing: 0.5)),
            const SizedBox(width: 12),
            _toolBtn(EditorTool.select, Icons.select_all, "Select Box"),
            _toolBtn(EditorTool.spawnPlayer, Icons.person_add, "Spawn Player"),
            _toolBtn(EditorTool.spawnEnemy, Icons.person_add_disabled, "Spawn Enemy"),
            _toolBtn(EditorTool.spawnResource, Icons.monetization_on, "Gold Mine"),
            _toolBtn(EditorTool.spawnAether, Icons.diamond, "Aether Rift"),
            _toolBtn(EditorTool.paintObstacle, Icons.brush, "Paint Wall"),
            _toolBtn(EditorTool.eraseObstacle, Icons.layers_clear, "Erase Wall"),
            _toolBtn(EditorTool.raiseElevation, Icons.landscape, "Raise Terrain"),
            _toolBtn(EditorTool.lowerElevation, Icons.terrain, "Lower Terrain"),
            const SizedBox(width: 16),
            ElevatedButton.icon(
              onPressed: () {
                setState(() {
                  _isPlaying = !_isPlaying;
                });
                _logAction(_isPlaying ? "Started playtest simulation." : "Paused playtest simulation.");
              },
              icon: Icon(_isPlaying ? Icons.pause : Icons.play_arrow, size: 14, color: Colors.white),
              label: Text(_isPlaying ? "PAUSE PLAYTEST" : "START PLAYTEST", style: const TextStyle(fontSize: 10, fontWeight: FontWeight.bold, color: Colors.white)),
              style: ElevatedButton.styleFrom(
                backgroundColor: _isPlaying ? Colors.red.shade700 : const Color(0xFF047857),
                padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 8),
                shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(4)),
              ),
            ),
            const SizedBox(width: 16),
            const Text("CAMERA CONTROLS:", style: TextStyle(fontSize: 10, fontWeight: FontWeight.bold, color: Colors.grey, letterSpacing: 0.5)),
            const SizedBox(width: 8),
            _camBtn(Icons.arrow_back, -0.4, 0.0),
            _camBtn(Icons.arrow_forward, 0.4, 0.0),
            _camBtn(Icons.arrow_upward, 0.0, 0.4),
            _camBtn(Icons.arrow_downward, 0.0, -0.4),
          ],
        ),
      ),
    );
  }

  Widget _toolBtn(EditorTool tool, IconData icon, String label) {
    final active = _activeTool == tool;
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: 4),
      child: Tooltip(
        message: label,
        child: InkWell(
          onTap: () {
            setState(() {
              _activeTool = tool;
            });
            _logAction("Selected tool: $label");
          },
          child: Container(
            padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
            decoration: BoxDecoration(
              color: active ? const Color(0xFF8B5CF6) : const Color(0xFF1E1E24),
              borderRadius: BorderRadius.circular(4),
              border: Border.all(color: active ? const Color(0xFFA78BFA) : const Color(0xFF2D2D38)),
            ),
            child: Row(
              children: [
                Icon(icon, size: 16, color: active ? Colors.white : Colors.grey),
                const SizedBox(width: 4),
                Text(label, style: TextStyle(fontSize: 11, fontWeight: FontWeight.bold, color: active ? Colors.white : Colors.grey)),
              ],
            ),
          ),
        ),
      ),
    );
  }

  Widget _camBtn(IconData icon, double x, double y) {
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: 2),
      child: InkWell(
        onTap: () => _moveCamera(x, y),
        child: Container(
          width: 28,
          height: 28,
          decoration: BoxDecoration(
            color: const Color(0xFF1E1E24),
            borderRadius: BorderRadius.circular(4),
            border: Border.all(color: const Color(0xFF2D2D38)),
          ),
          child: Icon(icon, size: 14, color: Colors.grey),
        ),
      ),
    );
  }

  // Bottom Status Bar Widget
  Widget _buildStatusBar() {
    final selectedUnits = _units.where((u) => u.isSelected).toList();
    return Container(
      height: 28,
      padding: const EdgeInsets.symmetric(horizontal: 12),
      decoration: const BoxDecoration(
        color: Color(0xFF141416),
        border: Border(top: BorderSide(color: Color(0xFF2D2D38), width: 1)),
      ),
      child: SingleChildScrollView(
        scrollDirection: Axis.horizontal,
        child: Row(
          children: [
            const Icon(Icons.info, size: 12, color: Color(0xFF06B6D4)),
            const SizedBox(width: 6),
            ConstrainedBox(
              constraints: const BoxConstraints(maxWidth: 300),
              child: Text(
                _lastActionLog,
                style: const TextStyle(fontSize: 11, overflow: TextOverflow.ellipsis, color: Color(0xFFE5E7EB)),
              ),
            ),
            const SizedBox(width: 16),
            Text(
              "Checksum: 0x${_simulationChecksum.toRadixString(16).toUpperCase()}",
              style: const TextStyle(fontSize: 10, fontFamily: 'monospace', color: Color(0xFF06B6D4), fontWeight: FontWeight.bold),
            ),
            const SizedBox(width: 16),
            Text(
              "Camera: (${_camX.toStringAsFixed(1)}, ${_camY.toStringAsFixed(1)})",
              style: const TextStyle(fontSize: 10, fontFamily: 'monospace', color: Colors.grey),
            ),
            const SizedBox(width: 16),
            Text(
              "Gold: $_playerGold",
              style: const TextStyle(fontSize: 10, fontWeight: FontWeight.bold, color: Color(0xFFFBBF24)),
            ),
            const SizedBox(width: 12),
            Text(
              "Aether: $_playerAether",
              style: const TextStyle(fontSize: 10, fontWeight: FontWeight.bold, color: Color(0xFF38BDF8)),
            ),
            const SizedBox(width: 16),
            Text(
              "Selected: ${selectedUnits.length}",
              style: const TextStyle(fontSize: 10, fontWeight: FontWeight.bold, color: Color(0xFF8B5CF6)),
            ),
            const SizedBox(width: 16),
            Text(
              "Total: ${_units.length}",
              style: const TextStyle(fontSize: 10, color: Colors.grey),
            ),
          ],
        ),
      ),
    );
  }
}


class RtsCanvasPainter extends CustomPainter {
  final List<UnitBridge> units;
  final List<bool> mapGrid;
  final List<double> mapElevation;
  final double camX;
  final double camY;

  RtsCanvasPainter({
    required this.units,
    required this.mapGrid,
    required this.mapElevation,
    required this.camX,
    required this.camY,
  });

  @override
  void paint(Canvas canvas, Size size) {
    // 1. Background
    final bgPaint = Paint()..color = const Color(0xFF14191E);
    canvas.drawRect(Offset.zero & size, bgPaint);

    // 2. Terrain Grid (20x20)
    const cols = 20;
    const rows = 20;
    for (int r = 0; r < rows; r++) {
      for (int c = 0; c < cols; c++) {
        final idx = r * cols + c;
        final isWalkable = (idx < mapGrid.length) ? mapGrid[idx] : true;
        final elev = (idx < mapElevation.length) ? mapElevation[idx] : 0.0;

        final worldX1 = (c / cols) * 2.0 - 1.0;
        final worldX2 = ((c + 1) / cols) * 2.0 - 1.0;
        final worldY1 = (r / rows) * 2.0 - 1.0;
        final worldY2 = ((r + 1) / rows) * 2.0 - 1.0;

        final p1 = WorldCoords.worldToPixel(Offset(worldX1, worldY1), size, Offset(camX, camY));
        final p2 = WorldCoords.worldToPixel(Offset(worldX2, worldY2), size, Offset(camX, camY));
        final tileRect = Rect.fromPoints(p1, p2);

        Color tileColor;
        if (!isWalkable) {
          tileColor = const Color(0xFF374151); // Impassable obstacle
        } else if (elev > 0.05) {
          final intensity = (elev * 35).clamp(0, 90).toInt();
          tileColor = Color.fromARGB(255, 30 + intensity, 65 + intensity, 40 + intensity);
        } else {
          final isEven = (r + c) % 2 == 0;
          tileColor = isEven ? const Color(0xFF1C2B21) : const Color(0xFF17241B);
        }

        canvas.drawRect(tileRect, Paint()..color = tileColor);
        canvas.drawRect(
          tileRect,
          Paint()
            ..color = const Color(0x1AFFFFFF)
            ..style = PaintingStyle.stroke
            ..strokeWidth = 0.5,
        );
      }
    }

    // 3. Units & Resources
    for (final u in units) {
      final center = WorldCoords.worldToPixel(Offset(u.x, u.y), size, Offset(camX, camY));
      final color = Color.fromRGBO(
        (u.colorR * 255).clamp(0, 255).toInt(),
        (u.colorG * 255).clamp(0, 255).toInt(),
        (u.colorB * 255).clamp(0, 255).toInt(),
        1.0,
      );

      if (u.alliance == 3 || u.alliance == 4) {
        // Resource nodes (Gold = Amber, Aether = Teal)
        const radius = 11.0;
        final path = Path()
          ..moveTo(center.dx, center.dy - radius)
          ..lineTo(center.dx + radius, center.dy)
          ..lineTo(center.dx, center.dy + radius)
          ..lineTo(center.dx - radius, center.dy)
          ..close();
        canvas.drawPath(path, Paint()..color = color);
        canvas.drawPath(
          path,
          Paint()
            ..color = Colors.white70
            ..style = PaintingStyle.stroke
            ..strokeWidth = 1.5,
        );
        final label = u.resourceType == 1 ? "GOLD" : "AETHER";
        final tp = TextPainter(
          text: TextSpan(text: label, style: const TextStyle(color: Colors.white, fontSize: 8, fontWeight: FontWeight.bold)),
          textDirection: TextDirection.ltr,
        )..layout();
        tp.paint(canvas, Offset(center.dx - tp.width / 2, center.dy - radius - 11));
      } else {
        const radius = 9.0;
        canvas.drawCircle(center, radius, Paint()..color = color);
        canvas.drawCircle(
          center,
          radius,
          Paint()
            ..color = Colors.black54
            ..style = PaintingStyle.stroke
            ..strokeWidth = 1.5,
        );

        if (u.isSelected) {
          canvas.drawCircle(
            center,
            radius + 3.5,
            Paint()
              ..color = const Color(0xFF00FFCC)
              ..style = PaintingStyle.stroke
              ..strokeWidth = 2.0,
          );
        }

        // HP bar
        const barWidth = 22.0;
        const barHeight = 3.0;
        final barRect = Rect.fromLTWH(center.dx - barWidth / 2, center.dy - radius - 6, barWidth, barHeight);
        canvas.drawRect(barRect, Paint()..color = Colors.black87);
        final hpRatio = (u.maxHp > 0 ? (u.hp / u.maxHp) : 1.0).clamp(0.0, 1.0);
        final fillRect = Rect.fromLTWH(center.dx - barWidth / 2, center.dy - radius - 6, barWidth * hpRatio, barHeight);
        canvas.drawRect(fillRect, Paint()..color = hpRatio > 0.3 ? const Color(0xFF22C55E) : const Color(0xFFEF4444));
      }
    }
  }

  @override
  bool shouldRepaint(covariant RtsCanvasPainter oldDelegate) => true;
}
