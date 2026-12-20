@Tags(['golden'])
library;

import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/app_controller.dart';
import 'package:lemusync/app/app_scope.dart';
import 'package:lemusync/app/call_result.dart';
import 'package:lemusync/bridge/link/activity_model.dart';
import 'package:lemusync/bridge/link/model.dart' as dto;
import 'package:lemusync/design/tokens/colors.g.dart';
import 'package:lemusync/screens/activity/activity_screen.dart';

import '../../support/fake_link.dart';
import '../../support/fonts.dart';
import '../../support/golden.dart';
import '../harness.dart';
import 'activity_screen_test.dart' show sample;

void main() {
  setUpAll(loadBrandFonts);

  Future<void> shoot(
    WidgetTester t,
    String name,
    List<Locale> locales,
    CallResult<List<ActivityEntryDto>> result, {
    List<Size> sizes = const [Size(900, 1000)],
  }) async {
    final link = FakeDaemonLink()..nextActivity = result;
    final c = AppController(link)..start();
    addTearDown(c.dispose);
    await feed(t, link, st: status(dto.StateDto.synced, lastSyncMs: 1));
    await goldenMatrix(
      t,
      name,
      () => Builder(
        builder: (context) => AppScope(
          controller: c,
          child: SizedBox.fromSize(
            size: MediaQuery.sizeOf(context),
            child: ActivityScreen(clock: () => now),
          ),
        ),
      ),
      sizes: sizes,
      locales: locales,
      themes: const {'light': LsColors.light},
      precache: const [AssetImage('assets/brand/mark.png')],
      settle: (t) async {
        await t.pump();
        await t.pump();
      },
    );
  }

  const en = [Locale('en')];
  final skip = !Platform.isLinux;

  testWidgets('activity sizes en', (t) async {
    await shoot(
      t,
      'activity',
      en,
      CallOk(sample()),
      sizes: const [Size(390, 844), Size(900, 1000), Size(1400, 1000)],
    );
  }, skip: skip);
  testWidgets('activity es', (t) async {
    await shoot(t, 'activity', const [Locale('es')], CallOk(sample()));
  }, skip: skip);
  testWidgets('activity empty', (t) async {
    await shoot(t, 'activity_empty', en, const CallOk([]));
  }, skip: skip);
  testWidgets('activity error', (t) async {
    await shoot(
      t,
      'activity_error',
      en,
      const CallFailed(dto.ConnectionState.failed(code: 'busy', message: 'x')),
    );
  }, skip: skip);
}
