@Tags(['golden'])
library;

import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/app_controller.dart';
import 'package:lemusync/app/call_result.dart';
import 'package:lemusync/bridge/link/config_model.dart';
import 'package:lemusync/bridge/link/setup_model.dart';
import 'package:lemusync/screens/settings/settings_screen.dart';

import '../../support/fake_link.dart';
import '../../support/fonts.dart';
import '../harness.dart';

void main() {
  setUpAll(loadBrandFonts);

  for (final (page, size, locale) in [
    ('Emulators', const Size(390, 1300), 'en'),
    ('Emulators', const Size(1400, 900), 'en'),
    ('Emulators', const Size(390, 1300), 'es'),
    ('Advanced', const Size(390, 1300), 'en'),
    ('Advanced', const Size(1400, 900), 'en'),
    ('Advanced', const Size(390, 1300), 'es'),
  ]) {
    testWidgets('$page ${size.width.toInt()} $locale', (t) async {
      t.view.physicalSize = size;
      t.view.devicePixelRatio = 1;
      addTearDown(t.view.reset);
      final link = FakeDaemonLink();
      link.nextScan = const CallOk(
        ScanDto(
          installs: [
            InstallDto(
              emulator: 'ryujinx',
              base: '/home/deck/.config/Ryujinx',
              granted: true,
              needsGrant: [],
              accounts: [],
              saves: [],
            ),
            InstallDto(
              emulator: 'dolphin',
              base: '/home/deck/.local/share/dolphin-emu',
              granted: false,
              needsGrant: ['/home/deck/.local/share/dolphin-emu'],
              accounts: [],
              saves: [],
            ),
          ],
        ),
      );
      link.configValues['grants'] = '["/home/deck/.config"]';
      link.configValues['emulators.ryujinx.root'] =
          '"/home/deck/.config/Ryujinx"';
      link.configValues['emulators.ryujinx.game_dirs'] = '["/home/deck/Games"]';
      link.nextConfigList = const CallOk([
        ConfigEntryDto(
          key: 'ui.theme',
          value: ConfigValueDto(json: '"dark"'),
        ),
        ConfigEntryDto(
          key: 'leases.ttl_secs',
          value: ConfigValueDto(json: '300'),
        ),
        ConfigEntryDto(
          key: 'conflict_policy',
          value: ConfigValueDto(json: '"ask"'),
        ),
        ConfigEntryDto(
          key: 'notifications.enabled',
          value: ConfigValueDto(json: 'true'),
        ),
      ]);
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
      await feed(t, link);
      final wide = size.width > 1200;
      final label = switch ((page, locale)) {
        ('Emulators', 'es') => 'Emuladores',
        ('Advanced', 'es') => 'Avanzado',
        _ => page,
      };
      await t.tap(find.text(label));
      await t.pumpAndSettle();
      if (!wide) {
        // Pushed page: nothing more to do.
      }
      await expectLater(
        find.byType(Scaffold).first,
        matchesGoldenFile(
          'goldens/settings_${page.toLowerCase()}.light.$locale.${size.width.toInt()}x${size.height.toInt()}.png',
        ),
      );
    }, skip: !Platform.isLinux);
  }
}
