@Tags(['golden'])
library;

import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/main.dart';

import '../support/fake_link.dart';
import '../support/fonts.dart';

/// The app root with `ui.theme` set in config shows that theme whatever the
/// OS asks for (D69): the end-to-end check of the theme variants.
void main() {
  setUpAll(loadBrandFonts);

  for (final theme in ['hc-light', 'hc-dark', 'dark']) {
    testWidgets('app root with ui.theme=$theme', (t) async {
      t.view.physicalSize = const Size(900, 700);
      t.view.devicePixelRatio = 1;
      addTearDown(t.view.reset);
      final link = FakeDaemonLink()
        ..configValues['ui.theme'] = '"$theme"'
        ..configValues['ui.language'] = '"es"';
      await t.pumpWidget(LemuSyncApp(link: link));
      await t.runAsync(() => Future<void>.delayed(Duration.zero));
      await t.pump();
      await t.pump(const Duration(milliseconds: 400)); // theme animation
      await expectLater(
        find.byType(MaterialApp),
        matchesGoldenFile('goldens/ui_config.$theme.es.900x700.png'),
      );
    }, skip: !Platform.isLinux);
  }
}
