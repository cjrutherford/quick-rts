import 'package:app/src/data/save_store.dart';
import 'package:app/src/state/studio_controller.dart';
import 'package:app/src/ui/game/campaign_title.dart';
import 'package:app/src/ui/shared.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  testWidgets('title opens the campaign and reset needs confirmation', (
    tester,
  ) async {
    await tester.binding.setSurfaceSize(const Size(1200, 800));
    addTearDown(() => tester.binding.setSurfaceSize(null));
    final storage = MemorySaveStore();
    final controller = StudioController(isWeb: true, saveStore: storage)
      ..initialized = true
      ..demoUnlockAll = true;
    await controller.project.loadSave();
    controller.project.campaignCompleted = ['mission_1'];
    controller.project.save.rememberCrews(controller.project.activeCampaignId, [
      'crew',
    ]);
    controller.project.save.setCompleted('another', ['other']);
    await controller.project.persistCampaign();
    final originalSave = await controller.project.exportSave();
    var opened = false;
    await tester.pumpWidget(
      MaterialApp(
        theme: buildStudioTheme(),
        home: ListenableBuilder(
          listenable: controller,
          builder: (_, _) => CampaignTitle(
            controller: controller,
            onContinue: () => opened = true,
          ),
        ),
      ),
    );
    expect(find.textContaining('1 MISSIONS COMPLETED'), findsOneWidget);
    await tester.tap(find.text('Continue campaign'));
    expect(opened, isTrue);
    await tester.tap(find.text('Manage saves'));
    await tester.pumpAndSettle();
    final reset = find.textContaining('Reset Vanguard');
    await tester.ensureVisible(reset);
    await tester.tap(reset);
    await tester.pumpAndSettle();
    await tester.tap(find.text('Cancel'));
    await tester.pumpAndSettle();
    expect(controller.project.campaignCompleted, ['mission_1']);
    await tester.ensureVisible(reset);
    await tester.tap(reset);
    await tester.pumpAndSettle();
    await tester.tap(find.text('Confirm'));
    await tester.pumpAndSettle();
    expect(controller.project.campaignCompleted, isEmpty);
    expect(controller.demoUnlockAll, isFalse);
    expect(
      controller.project.save.veteranFlags(controller.project.activeCampaignId),
      isEmpty,
    );
    expect(controller.project.save.completed('another'), ['other']);
    await tester.ensureVisible(find.text('Close'));
    await tester.tap(find.text('Close'));
    await tester.pumpAndSettle();
    expect(find.textContaining('0 MISSIONS COMPLETED'), findsOneWidget);
    await tester.tap(find.text('Manage saves'));
    await tester.pumpAndSettle();
    await tester.enterText(find.byType(TextField), originalSave);
    await tester.ensureVisible(find.text('Import save'));
    await tester.tap(find.text('Import save'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Cancel'));
    await tester.pumpAndSettle();
    expect(controller.project.campaignCompleted, isEmpty);
    await tester.tap(find.text('Import save'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Confirm'));
    await tester.pumpAndSettle();
    expect(controller.project.campaignCompleted, ['mission_1']);
    await tester.pumpWidget(const SizedBox.shrink());
    controller.dispose();
  });

  testWidgets('title actions fit a compact window', (tester) async {
    await tester.binding.setSurfaceSize(const Size(420, 600));
    addTearDown(() => tester.binding.setSurfaceSize(null));
    final controller = StudioController(
      isWeb: true,
      saveStore: MemorySaveStore(),
    )..initialized = true;
    await controller.project.loadSave();
    await tester.pumpWidget(
      MaterialApp(
        theme: buildStudioTheme(),
        home: CampaignTitle(controller: controller, onContinue: () {}),
      ),
    );
    expect(find.text('Choose mission'), findsOneWidget);
    expect(find.text('Manage saves'), findsOneWidget);
    expect(tester.takeException(), isNull);
    await tester.pumpWidget(const SizedBox.shrink());
    controller.dispose();
  });
}
