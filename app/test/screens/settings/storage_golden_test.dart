@Tags(['golden'])
library;

import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/app_controller.dart';
import 'package:lemusync/app/call_result.dart';
import 'package:lemusync/bridge/link/doctor_model.dart';
import 'package:lemusync/screens/settings/settings_screen.dart';

import '../../support/fake_link.dart';
import '../../support/fonts.dart';
import '../harness.dart';

void main() {
  setUpAll(loadBrandFonts);

  for (final (name, size, locale, ok) in [
    ('compact', const Size(390, 844), 'en', true),
    ('expanded', const Size(1400, 900), 'en', true),
    ('expanded', const Size(1400, 900), 'es', false),
  ]) {
    testWidgets('settings storage $name $locale', (t) async {
      t.view.physicalSize = size;
      t.view.devicePixelRatio = 1;
      addTearDown(t.view.reset);
      final link = FakeDaemonLink()
        ..configValues['ui.language'] = '"system"'
        ..configValues['backend'] = '{"kind":"s3","endpoint":"https://r2.example.com","bucket":"saves","region":"auto","root":"lemusync","access_key_id":"AKIA"}'
        ..nextDoctor = CallOk([
          const HealthCheckDto(name: 'keystore', ok: true),
          HealthCheckDto(
            name: 'backend',
            ok: ok,
            code: ok ? null : 'backend_auth',
          ),
          HealthCheckDto(name: 'repo', ok: ok, code: ok ? null : 'skipped'),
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
      await t.tap(find.text(locale == 'es' ? 'Almacenamiento' : 'Storage'));
      await t.pumpAndSettle();
      await expectLater(
        find.byType(Scaffold),
        matchesGoldenFile(
          'goldens/settings_storage.light.$locale.${size.width.toInt()}x${size.height.toInt()}.png',
        ),
      );
    }, skip: !Platform.isLinux);
  }
}
