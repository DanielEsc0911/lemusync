@Tags(['golden'])
library;

import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/app_controller.dart';
import 'package:lemusync/screens/settings/settings_screen.dart';

import '../../support/fake_link.dart';
import '../../support/fonts.dart';
import '../harness.dart';

void main() {
  setUpAll(loadBrandFonts);

  for (final (name, size, locale) in [
    ('compact', const Size(390, 844), 'en'),
    ('medium', const Size(900, 800), 'en'),
    ('expanded', const Size(1400, 900), 'en'),
    ('compact', const Size(390, 844), 'es'),
    ('expanded', const Size(1400, 900), 'es'),
  ]) {
    testWidgets('settings index $name $locale', (t) async {
      t.view.physicalSize = size;
      t.view.devicePixelRatio = 1;
      addTearDown(t.view.reset);
      final link = FakeDaemonLink();
      link.configValues['ui.language'] = '"es"';
      final c = AppController(link)..start();
      addTearDown(c.dispose);
      await t.pumpWidget(
        harness(
          c,
          const SettingsScreen(),
          width: size.width,
          height: size.height,
          locale: locale,
        ),
      );
      await feed(t, link, players: ['Daniel', 'Ana']);
      if (locale == 'es' && size.width > 1200) {
        await t.tap(find.text('Idioma'));
        await t.pumpAndSettle();
      }
      await expectLater(
        find.byType(Scaffold),
        matchesGoldenFile(
          'goldens/settings_index.light.$locale.${size.width.toInt()}x${size.height.toInt()}.png',
        ),
      );
    }, skip: !Platform.isLinux);
  }
}
