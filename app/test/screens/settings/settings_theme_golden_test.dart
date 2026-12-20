@Tags(['golden'])
library;

import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/app_controller.dart';
import 'package:lemusync/design/tokens/colors.g.dart';
import 'package:lemusync/screens/settings/settings_screen.dart';
import 'package:lemusync/screens/settings/settings_section.dart';

import '../../support/fake_link.dart';
import '../../support/fonts.dart';
import '../harness.dart';

/// The full theme matrix on Settings (the representative screen, 3d Task 16)
/// and the sections that had no golden yet.
void main() {
  setUpAll(loadBrandFonts);

  Future<void> shot(
    WidgetTester t,
    Widget screen,
    String file, {
    required LsColors themeColors,
    String locale = 'en',
    Size size = const Size(390, 844),
  }) async {
    t.view.physicalSize = size;
    t.view.devicePixelRatio = 1;
    addTearDown(t.view.reset);
    final link = FakeDaemonLink();
    link.configValues['ui.language'] = '"system"';
    final c = AppController(link)..start();
    addTearDown(c.dispose);
    await t.pumpWidget(
      harness(
        c,
        screen,
        colors: themeColors,
        width: size.width,
        height: size.height,
        locale: locale,
      ),
    );
    await feed(t, link, players: ['Daniel', 'Ana']);
    await t.pump();
    await expectLater(
      find.byType(Scaffold),
      matchesGoldenFile('goldens/$file'),
    );
  }

  for (final MapEntry(key: theme, value: colors) in themes.entries) {
    testWidgets('settings index $theme', (t) async {
      await shot(
        t,
        const SettingsScreen(),
        'settings_index.$theme.en.390x844.png',
        themeColors: colors,
      );
    }, skip: !Platform.isLinux);
  }

  for (final (section, locale) in [
    (SettingsSection.players, 'en'),
    (SettingsSection.players, 'es'),
    (SettingsSection.language, 'en'),
    (SettingsSection.about, 'en'),
  ]) {
    testWidgets('settings ${section.name} $locale', (t) async {
      await shot(
        t,
        settingsPage(section),
        'settings_${section.name}.light.$locale.390x844.png',
        themeColors: themes['light']!,
        locale: locale,
      );
    }, skip: !Platform.isLinux);
  }
}
