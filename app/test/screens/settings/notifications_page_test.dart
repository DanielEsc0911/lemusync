import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/app_controller.dart';
import 'package:lemusync/app/call_result.dart';
import 'package:lemusync/bridge/link/config_model.dart' show ConfigValueDto;
import 'package:lemusync/bridge/link/model.dart' as dto;
import 'package:lemusync/screens/settings/settings_screen.dart';

import '../../support/fake_link.dart';
import '../../support/fonts.dart';
import '../harness.dart';

const _classes = ['conflict_detected', 'lease_warning', 'remote_newer'];

void main() {
  setUpAll(loadBrandFonts);

  Future<FakeDaemonLink> open(
    WidgetTester t, {
    Completer<CallResult<ConfigValueDto>>? gate,
    bool enabled = true,
    bool failRead = false,
  }) async {
    t.view.physicalSize = const Size(390, 1000);
    t.view.devicePixelRatio = 1;
    addTearDown(t.view.reset);
    final link = FakeDaemonLink();
    link.configValues['ui.language'] = '"system"';
    link.nextConfigSet = const CallOk(null);
    link.configValues['notifications.enabled'] = '$enabled';
    for (final k in _classes) {
      link.configValues['notifications.$k'] = 'true';
    }
    if (failRead) {
      link.configValues.remove('notifications.remote_newer');
      link.nextConfigGetMissing = const CallFailed(
        dto.ConnectionState.failed(code: 'config', message: 'x'),
      );
    }
    final c = AppController(link)..start();
    addTearDown(c.dispose);
    await t.pumpWidget(
      harness(c, const SettingsScreen(), width: 390, height: 1000),
    );
    await feed(t, link, players: ['Daniel']);
    link.configGetGate = gate;
    await t.tap(find.text('Notifications'));
    await t.pumpAndSettle();
    return link;
  }

  Finder sw(String key) => find.byKey(ValueKey('notif-$key'));
  bool on(WidgetTester t, String key) => t.widget<Switch>(sw(key)).value;
  bool? tapEnabled(WidgetTester t, String key) =>
      t.widget<Switch>(sw(key)).onChanged == null ? false : true;

  testWidgets('reads the keys and shows their values', (t) async {
    await open(t);
    expect(on(t, 'enabled'), isTrue);
    expect(on(t, 'conflict_detected'), isTrue);
    expect(on(t, 'remote_newer'), isTrue);
    // The daemon sends no synced notice, so there is no switch for it (F2).
    expect(sw('synced'), findsNothing);
  });

  testWidgets('nothing is on or off before the read finishes', (t) async {
    final gate = Completer<CallResult<ConfigValueDto>>();
    final link = await open(t, gate: gate);
    expect(find.byType(Switch), findsNothing);
    gate.complete(const CallOk(ConfigValueDto(json: 'true')));
    await t.pumpAndSettle();
    expect(find.byType(Switch), findsNWidgets(1 + _classes.length));
    expect(link.calls.where((c) => c.startsWith('config_set')), isEmpty);
  });

  for (final k in ['enabled', ..._classes]) {
    testWidgets('toggling $k writes notifications.$k', (t) async {
      final link = await open(t);
      final before = on(t, k);
      await t.ensureVisible(sw(k));
      await t.tap(sw(k));
      await t.pumpAndSettle();
      expect(link.calls, contains('config_set notifications.$k ${!before}'));
      expect(on(t, k), !before);
    });
  }

  testWidgets('master off disables the class toggles, not hides them', (
    t,
  ) async {
    await open(t);
    await t.tap(sw('enabled'));
    await t.pumpAndSettle();
    for (final k in _classes) {
      expect(sw(k), findsOneWidget);
      expect(tapEnabled(t, k), isFalse);
    }
    expect(tapEnabled(t, 'enabled'), isTrue);
  });

  testWidgets('a failed write reverts the toggle and shows the error', (
    t,
  ) async {
    final link = await open(t);
    link.nextConfigSet = const CallFailed(
      dto.ConnectionState.failed(code: 'config', message: 'x'),
    );
    await t.ensureVisible(sw('remote_newer'));
    await t.tap(sw('remote_newer'));
    await t.pumpAndSettle();
    expect(on(t, 'remote_newer'), isTrue);
    expect(find.textContaining('settings or folders'), findsOneWidget);
  });

  testWidgets('a failed read shows the error and Retry', (t) async {
    await open(t, failRead: true);
    expect(find.byType(Switch), findsNothing);
    expect(find.textContaining('settings or folders'), findsOneWidget);
    expect(find.text('Try again'), findsOneWidget);
  });
}
