@Tags(['golden'])
library;

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/app_controller.dart';
import 'package:lemusync/app/call_result.dart';
import 'package:lemusync/bridge/link/flow_model.dart';
import 'package:lemusync/design/tokens/colors.g.dart';
import 'package:lemusync/screens/games/stream_section.dart';

import '../../support/fake_link.dart';
import '../../support/fonts.dart';
import '../harness.dart';

void main() {
  setUpAll(loadBrandFonts);

  Future<void> shoot(
    WidgetTester t,
    String name, {
    LsColors colors = LsColors.light,
    String locale = 'en',
    double scale = 1,
    double width = 390,
    double height = 640,
    bool expand = false,
  }) async {
    t.view.physicalSize = Size(width, height);
    t.view.devicePixelRatio = 1;
    addTearDown(t.view.reset);
    final c = AppController(FakeDaemonLink());
    addTearDown(c.dispose);
    final history = HistoryDto(
      versions: [
        for (var i = 0; i < 6; i++)
          VersionDto(
            id: 'v$i',
            createdMs: BigInt.from(ago(Duration(hours: 3 * i + 1))),
            device: ['deck', 'phone', 'laptop'][i % 3],
            files: 3,
            bytes: BigInt.from(2400000),
            head: i == 0,
            tookOver: false,
          ),
      ],
      backups: const [],
    );
    await t.pumpWidget(
      harness(
        c,
        Padding(
          padding: const EdgeInsets.all(16),
          child: CustomScrollView(
            slivers: [
              StreamSection(
                player: 'Daniel',
                history: CallOk(history),
                lease: null,
                now: now,
                onRestore: (_) {},
                onRetry: () {},
              ),
            ],
          ),
        ),
        colors: colors,
        locale: locale,
        scale: scale,
        width: width,
        height: height,
        disableAnimations: true,
      ),
    );
    await t.pump();
    if (expand) {
      await t.tap(find.byType(TextButton));
      await t.pump();
    }
    await expectLater(
      find.byType(MaterialApp),
      matchesGoldenFile('goldens/$name.png'),
    );
  }

  testWidgets('collapsed light', (t) => shoot(t, 'stream_collapsed.light.en'));
  testWidgets(
    'collapsed dark',
    (t) => shoot(t, 'stream_collapsed.dark.en', colors: LsColors.dark),
  );
  testWidgets(
    'collapsed es',
    (t) => shoot(t, 'stream_collapsed.light.es', locale: 'es'),
  );
  testWidgets(
    'collapsed 200% text',
    (t) => shoot(t, 'stream_collapsed.light.en.x2', scale: 2, height: 900),
  );
  testWidgets(
    'collapsed compact',
    (t) => shoot(t, 'stream_collapsed.light.en.320', width: 320),
  );
  testWidgets(
    'expanded light',
    (t) => shoot(t, 'stream_expanded.light.en', expand: true, height: 900),
  );
  testWidgets(
    'expanded dark',
    (t) => shoot(
      t,
      'stream_expanded.dark.en',
      colors: LsColors.dark,
      expand: true,
      height: 900,
    ),
  );
}
