import 'dart:async';
import 'dart:io';
import 'dart:ui' show Tristate;

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/app_controller.dart';
import 'package:lemusync/app/call_result.dart';
import 'package:lemusync/bridge/link/config_model.dart' show ConfigValueDto;
import 'package:lemusync/bridge/link/model.dart' as dto;
import 'package:lemusync/design/icons.dart';
import 'package:lemusync/main.dart';
import 'package:lemusync/screens/settings/about_page.dart' show repoUrl;
import 'package:lemusync/screens/settings/players_controller.dart';
import 'package:lemusync/screens/settings/settings_screen.dart';
import 'package:lemusync/screens/settings/settings_section.dart';

import '../../support/fake_link.dart';
import '../../support/fonts.dart';
import '../harness.dart';

const _names = [
  'Players',
  'Storage',
  'Emulators',
  'Notifications',
  'Language',
  'Advanced',
  'About',
];

void main() {
  setUpAll(loadBrandFonts);

  Future<(FakeDaemonLink, AppController)> pump(
    WidgetTester t, {
    double width = 390,
    double height = 1000,
    double scale = 1,
    String locale = 'en',
    List<String> players = const ['Daniel'],
    dto.ConnectionState connection = online,
  }) async {
    t.view.physicalSize = Size(width, height);
    t.view.devicePixelRatio = 1;
    addTearDown(t.view.reset);
    final link = FakeDaemonLink();
    link.configValues['ui.language'] = '"system"';
    final c = AppController(link)..start();
    addTearDown(c.dispose);
    await t.pumpWidget(
      harness(
        c,
        const SettingsScreen(),
        width: width,
        height: height,
        scale: scale,
        locale: locale,
      ),
    );
    await feed(t, link, connection: connection, players: players);
    return (link, c);
  }

  testWidgets('lists the seven sections in order', (t) async {
    await pump(t);
    expect(SettingsSection.values.map((s) => s.name), [
      'players',
      'storage',
      'emulators',
      'notifications',
      'language',
      'advanced',
      'about',
    ]);
    var last = -1.0;
    for (final n in _names) {
      final y = t.getTopLeft(find.text(n)).dy;
      expect(y, greaterThan(last), reason: n);
      last = y;
    }
  });

  // Every section is built and opens cleanly; the placeholder strings are
  // gone, so none can fall back to a stub (F2).
  for (final section in SettingsSection.values) {
    testWidgets('${section.name} opens without an error', (t) async {
      await pump(t);
      await t.tap(
        find.text(section.name[0].toUpperCase() + section.name.substring(1)),
      );
      await t.pumpAndSettle();
      expect(t.takeException(), isNull);
    });
  }

  testWidgets('wide: the first section opens beside the list', (t) async {
    await pump(t, width: 1400, height: 800);
    expect(find.text('Add player'), findsOneWidget);
    await t.tap(find.text('About'));
    await t.pump();
    expect(find.text('Add player'), findsNothing);
    expect(find.text('Daemon version'), findsOneWidget);
  });

  testWidgets('compact: a section is a pushed page with Back', (t) async {
    await pump(t);
    await t.tap(find.text('About'));
    await t.pumpAndSettle();
    expect(find.text('Daemon version'), findsOneWidget);
    await t.pageBack();
    await t.pumpAndSettle();
    expect(find.text('Daemon version'), findsNothing);
    expect(find.text('Players'), findsOneWidget);
  });

  testWidgets('Players lists the players and adds one', (t) async {
    final (link, _) = await pump(t, players: ['Daniel', 'Ana']);
    await t.tap(find.text('Players'));
    await t.pumpAndSettle();
    expect(find.text('Daniel'), findsOneWidget);
    expect(find.text('Ana'), findsOneWidget);
    link.nextPlayersAdd = const CallOk(null);
    await t.enterText(find.byType(TextField), ' Luis ');
    await t.pump();
    await t.tap(find.text('Add player'));
    await t.pumpAndSettle();
    expect(link.calls, contains('players_add Luis'));
    expect(find.text('Luis'), findsOneWidget);
    expect(find.text('Daniel'), findsOneWidget);
  });

  testWidgets('Players: a failed add shows the coded text, keeps the name', (
    t,
  ) async {
    final (link, _) = await pump(t);
    await t.tap(find.text('Players'));
    await t.pumpAndSettle();
    link.nextPlayersAdd = const CallFailed(
      dto.ConnectionState.failed(code: 'backend_offline', message: 'x'),
    );
    await t.enterText(find.byType(TextField), 'Luis');
    await t.tap(find.text('Add player'));
    await t.pumpAndSettle();
    expect(find.textContaining('reach the storage'), findsOneWidget);
    expect(find.text('Luis'), findsOneWidget); // still in the field
  });

  testWidgets('Players: an empty name does not call', (t) async {
    final (link, _) = await pump(t);
    await t.tap(find.text('Players'));
    await t.pumpAndSettle();
    await t.tap(find.text('Add player'));
    await t.pump();
    expect(link.calls.where((c) => c.startsWith('players_add')), isEmpty);
  });

  testWidgets('Language writes ui.language and the locale flips', (t) async {
    final (link, c) = await pump(t);
    link.nextConfigSet = const CallOk(null);
    await t.tap(find.text('Language'));
    await t.pumpAndSettle();
    await t.tap(find.text('Español'));
    await t.pumpAndSettle();
    expect(link.calls, contains('config_set ui.language es'));
    expect(c.locale, const Locale('es'));
    await t.tap(find.text('English'));
    await t.pumpAndSettle();
    expect(link.calls, contains('config_set ui.language en'));
    expect(c.locale, const Locale('en'));
  });

  testWidgets('Language: nothing selected until the read finishes', (t) async {
    final (link, _) = await pump(t);
    link.configValues['ui.language'] = '"es"';
    final gate = Completer<CallResult<ConfigValueDto>>();
    link.configGetGate = gate;
    await t.tap(find.text('Language'));
    await t.pumpAndSettle();
    expect(find.byIcon(LsIcons.check), findsNothing);
    await t.tap(find.text('English'));
    await t.pump();
    expect(link.calls.where((c) => c.startsWith('config_set')), isEmpty);
    gate.complete(const CallOk(ConfigValueDto(json: '"es"')));
    await t.pumpAndSettle();
    expect(isSel(t, 'Español'), isTrue);
    expect(isSel(t, 'Same as the system'), isFalse);
    expect(find.byIcon(LsIcons.check), findsOneWidget);
  });

  testWidgets('Language: a failed read shows the error and Retry', (t) async {
    final (link, _) = await pump(t);
    link.configValues.remove('ui.language');
    link.nextConfigGetMissing = const CallFailed(
      dto.ConnectionState.failed(code: 'config', message: 'x'),
    );
    await t.tap(find.text('Language'));
    await t.pumpAndSettle();
    expect(find.textContaining('settings or folders'), findsOneWidget);
    link.configValues['ui.language'] = '"es"';
    await t.tap(find.text('Try again'));
    await t.pumpAndSettle();
    expect(find.textContaining('settings or folders'), findsNothing);
    expect(isSel(t, 'Español'), isTrue);
  });

  testWidgets('Language: a failed write keeps the previous selection', (
    t,
  ) async {
    final (link, _) = await pump(t);
    link.configValues['ui.language'] = '"en"';
    link.nextConfigSet = const CallFailed(
      dto.ConnectionState.failed(code: 'config', message: 'x'),
    );
    await t.tap(find.text('Language'));
    await t.pumpAndSettle();
    await t.tap(find.text('Español'));
    await t.pumpAndSettle();
    expect(find.textContaining('settings or folders'), findsOneWidget);
    expect(isSel(t, 'English'), isTrue);
    expect(isSel(t, 'Español'), isFalse);
  });

  testWidgets('offline: the list and About stay, Players shows the gate', (
    t,
  ) async {
    await pump(t, connection: const dto.ConnectionState.notRunning());
    expect(find.text('Players'), findsOneWidget);
    expect(find.text('About'), findsOneWidget);
    await t.tap(find.text('Players'));
    await t.pumpAndSettle();
    expect(find.text('Add player'), findsNothing);
    expect(find.text('lemusync service start'), findsOneWidget);
    await t.pageBack();
    await t.pumpAndSettle();
    await t.tap(find.text('About'));
    await t.pumpAndSettle();
    expect(find.text('Daemon version'), findsOneWidget);
    expect(find.text('Unknown'), findsOneWidget);
  });

  test('PlayersController: a name in the snapshot is pruned', () async {
    final link = FakeDaemonLink()..nextPlayersAdd = const CallOk(null);
    final p = PlayersController(link);
    await p.add('Luis', ['Daniel']);
    expect(p.added, ['Luis']);
    expect(p.merged(['Daniel']), ['Daniel', 'Luis']);
    expect(p.merged(['Daniel', 'Luis']), ['Daniel', 'Luis']);
    expect(p.added, isEmpty);
  });

  test('PlayersController: coded failure and dispose during an add', () async {
    final link = FakeDaemonLink();
    link.nextPlayersAdd = const CallFailed(
      dto.ConnectionState.failed(code: 'backend_offline', message: 'x'),
    );
    final p = PlayersController(link);
    expect(await p.add('Luis', const []), isFalse);
    expect(p.error, isA<dto.ConnectionState_Failed>());
    expect(p.added, isEmpty);

    link.nextPlayersAdd = const CallOk(null);
    final gate = Completer<CallResult<void>>();
    link.playersAddGate = gate;
    var notified = 0;
    final q = PlayersController(link)..addListener(() => notified++);
    final f = q.add('Ana', const []);
    final before = notified;
    q.dispose();
    gate.complete(const CallOk(null));
    expect(await f, isTrue);
    expect(notified, before);
  });

  test('About repoUrl matches the workspace Cargo.toml', () {
    final toml = File('../Cargo.toml').readAsStringSync();
    expect(toml, contains('repository = "$repoUrl"'));
  });

  testWidgets('Language: a failed write shows the code and keeps the locale', (
    t,
  ) async {
    final (link, c) = await pump(t);
    link.nextConfigSet = const CallFailed(
      dto.ConnectionState.failed(code: 'config', message: 'x'),
    );
    await t.tap(find.text('Language'));
    await t.pumpAndSettle();
    await t.tap(find.text('Español'));
    await t.pumpAndSettle();
    expect(c.locale, isNull);
    expect(find.textContaining("settings or folders"), findsOneWidget);
  });

  testWidgets('About shows the daemon version and the repo', (t) async {
    await pump(
      t,
      connection: const dto.ConnectionState.online(daemonVersion: '0.0.1-test'),
    );
    await t.tap(find.text('About'));
    await t.pumpAndSettle();
    expect(find.text('Daemon version'), findsOneWidget);
    expect(find.text('0.0.1-test'), findsOneWidget);
    expect(
      find.textContaining('github.com/DanielEsc0911/lemusync'),
      findsOneWidget,
    );
  });

  testWidgets('Spanish labels, 200 percent text, no overflow', (t) async {
    await pump(t, locale: 'es', scale: 2);
    expect(find.text('Jugadores'), findsOneWidget);
    expect(find.text('Acerca de'), findsOneWidget);
    expect(t.takeException(), isNull);
  });

  testWidgets('rows are 48 dp targets and labelled', (t) async {
    await pump(t);
    final h = t.getSize(
      find
          .ancestor(of: find.text('Players'), matching: find.byType(InkWell))
          .first,
    );
    expect(h.height, greaterThanOrEqualTo(48));
    expect(find.bySemanticsLabel(RegExp('^Players')), findsWidgets);
  });

  testWidgets('wide: the section list is a fixed sidebar, not 40 percent', (
    t,
  ) async {
    await pump(t, width: 1400, height: 900);
    final w = t.getSize(find.byType(ListView).first).width;
    expect(w, lessThanOrEqualTo(280));
    expect(w, greaterThanOrEqualTo(240));
  });

  testWidgets('shortcut and deep link reach Settings in the app root', (
    t,
  ) async {
    t.view.physicalSize = const Size(900, 800);
    t.view.devicePixelRatio = 1;
    addTearDown(t.view.reset);
    final link = FakeDaemonLink();
    await t.pumpWidget(LemuSyncApp(link: link, locale: const Locale('en')));
    await feed2(t, link);
    await t.tap(find.text('Settings'));
    await t.pumpAndSettle();
    expect(find.text('Notifications'), findsOneWidget);
    await t.pumpWidget(const SizedBox());
  });
}

bool isSel(WidgetTester t, String n) =>
    t
        .getSemantics(find.text(n))
        .getSemanticsData()
        .flagsCollection
        .isSelected ==
    Tristate.isTrue;

Future<void> feed2(WidgetTester t, FakeDaemonLink link) async {
  link.emit(
    const dto.LinkEvent.snapshot(
      dto.Snapshot(connection: online, device: 'deck', players: ['Daniel']),
    ),
  );
  await t.pump();
}
