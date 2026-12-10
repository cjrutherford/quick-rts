import 'save_store_base.dart';

SaveStore createPlatformSaveStore() => MemorySaveStore();

Future<String?> exportSaveFile(String json) async => null;
