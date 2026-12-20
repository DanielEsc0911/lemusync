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

  for (final (size, locale) in [
    (const Size(390, 844), 'en'),
    (const Size(1400, 900), 'en'),
    (const Size(390, 844), 'es'),
  ]) {
    testWidgets('settings notifications ${size.width.toInt()} $locale', (
      t,
    ) async {
      t.view.physicalSize = size;
      t.view.devicePixelRatio = 1;
      addTearDown(t.view.reset);
      final link = FakeDaemonLink();
      link.configValues['ui.language'] = '"system"';
      link.configValues['notifications.enabled'] = 'true';
      for (final k in ['conflict_detected', 'lease_warning', 'remote_newer']) {
        link.configValues['notifications.$k'] = 'true';
      }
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
      await feed(t, link, players: ['Daniel']);
      await t.tap(
        find.text(locale == 'es' ? 'Notificaciones' : 'Notifications'),
      );
      await t.pumpAndSettle();
      await expectLater(
        find.byType(Scaffold),
        matchesGoldenFile(
          'goldens/settings_notifications.light.$locale.${size.width.toInt()}x${size.height.toInt()}.png',
        ),
      );
    }, skip: !Platform.isLinux);
  }
}
