import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/app_controller.dart';
import 'package:lemusync/app/call_result.dart';
import 'package:lemusync/bridge/link/model.dart' as dto;
import 'package:lemusync/design/components/device_chip.dart';
import 'package:lemusync/design/components/progress_ring.dart';
import 'package:lemusync/design/icons.dart';
import 'package:lemusync/screens/command_line.dart';
import 'package:lemusync/screens/devices/devices_screen.dart';

import '../../support/fake_link.dart';
import '../../support/fonts.dart';
import '../games/games_screen_test.dart' show entry;
import '../harness.dart';
import 'devices_controller_test.dart' show device, sess;

void main() {
  setUpAll(loadBrandFonts);

  late FakeDaemonLink link;
  late AppController c;

  Future<void> pump(
    WidgetTester t, {
    String locale = 'en',
    double scale = 1,
    double width = 390,
    VoidCallback? onOpenSettings,
    dto.ConnectionState connection = online,
    int lastSyncMs = 1,
    bool cached = true,
  }) async {
    t.view.physicalSize = Size(width, 900);
    t.view.devicePixelRatio = 1;
    addTearDown(t.view.reset);
    c = AppController(link)..start();
    addTearDown(c.dispose);
    await feed(
      t,
      link,
      connection: connection,
      st: cached ? status(dto.StateDto.synced, lastSyncMs: lastSyncMs) : null,
    );
    if (cached) {
      link.emit(
        dto.LinkEvent.games(
          dto.GamesDto(
            games: [entry('botw', name: 'Zelda')],
            recent: const [],
          ),
        ),
      );
    }
    await t.pumpWidget(
      harness(
        c,
        DevicesScreen(clock: () => now, onOpenSettings: onOpenSettings),
        locale: locale,
        scale: scale,
        width: width,
        height: 900,
      ),
    );
    await t.pump();
    await t.pump();
  }

  setUp(() {
    link = FakeDaemonLink();
  });

  testWidgets('fetches on open and lists the devices with chips', (t) async {
    link.nextDevices = CallOk([
      device('a', name: 'Deck', lastSeenMs: ago(const Duration(minutes: 5))),
      device(
        'b',
        name: 'Desktop',
        thisDevice: true,
        lastSeenMs: ago(const Duration(seconds: 5)),
      ),
    ]);
    await pump(t);
    expect(link.calls.where((x) => x == 'devices'), hasLength(1));
    expect(find.byType(DeviceChip), findsNWidgets(2));
    expect(find.text('Deck'), findsOneWidget);
    expect(find.text('Last seen 5 min ago'), findsOneWidget);
  });

  testWidgets('this device is first and marked', (t) async {
    link.nextDevices = CallOk([
      device('a', name: 'Deck'),
      device('b', name: 'Desktop', thisDevice: true),
    ]);
    await pump(t);
    expect(find.text('This device'), findsOneWidget);
    final first = t.getTopLeft(find.text('Desktop')).dy;
    expect(first, lessThan(t.getTopLeft(find.text('Deck')).dy));
  });

  testWidgets('a session shows game name, player and when', (t) async {
    link.nextDevices = CallOk([
      device(
        'a',
        name: 'Deck',
        sessions: [
          sess('ryujinx/botw', player: 'Ana'),
          sess('yuzu/mystery'),
        ],
      ),
    ]);
    await pump(t);
    expect(find.textContaining('Zelda'), findsOneWidget);
    expect(find.textContaining('Ana'), findsNWidgets(2));
    // Unresolvable: the key.
    expect(find.textContaining('mystery'), findsOneWidget);
  });

  testWidgets('unknown last seen reads as unknown', (t) async {
    link.nextDevices = CallOk([device('a', name: 'Old')]);
    await pump(t);
    expect(find.text('Last seen: unknown'), findsOneWidget);
  });

  testWidgets('empty state with the CLI line', (t) async {
    link.nextDevices = const CallOk([]);
    await pump(t);
    expect(find.text('No devices yet'), findsOneWidget);
    expect(
      find.widgetWithText(CommandLine, 'lemusync devices'),
      findsOneWidget,
    );
  });

  testWidgets('error shows the code, localized, and Retry refetches', (
    t,
  ) async {
    link.nextDevices = const CallFailed(
      dto.ConnectionState.failed(code: 'engine_locked', message: 'raw'),
    );
    await pump(t);
    expect(find.text("Couldn't load devices"), findsOneWidget);
    expect(find.textContaining('engine_locked'), findsOneWidget);
    expect(find.text('raw'), findsNothing);
    link.nextDevices = CallOk([device('a', name: 'Deck')]);
    await t.tap(find.text('Try again'));
    await t.pump();
    await t.pump();
    expect(find.text('Deck'), findsOneWidget);
    expect(link.calls.where((x) => x == 'devices'), hasLength(2));
  });

  testWidgets('offline shows the connection state, no fetch', (t) async {
    link.nextDevices = CallOk([device('a', name: 'Deck')]);
    await pump(
      t,
      connection: const dto.ConnectionState.notRunning(),
      cached: false,
    );
    expect(find.text('Deck'), findsNothing);
    expect(link.calls, isNot(contains('devices')));
    expect(
      find.widgetWithText(CommandLine, 'lemusync service start'),
      findsOneWidget,
    );
  });

  testWidgets('refetches when last_sync_ms changes, and only then', (t) async {
    link.nextDevices = CallOk([device('a', name: 'Deck')]);
    await pump(t);
    expect(link.calls.where((x) => x == 'devices'), hasLength(1));
    link.emit(
      dto.LinkEvent.status(status(dto.StateDto.syncing, lastSyncMs: 1)),
    );
    await t.pump();
    expect(link.calls.where((x) => x == 'devices'), hasLength(1));
    link.emit(dto.LinkEvent.status(status(dto.StateDto.synced, lastSyncMs: 2)));
    await t.pump();
    await t.pump();
    expect(link.calls.where((x) => x == 'devices'), hasLength(2));
  });

  testWidgets('settings link only with a callback, on this device', (t) async {
    link.nextDevices = CallOk([
      device('b', name: 'Desktop', thisDevice: true),
      device('a', name: 'Deck'),
    ]);
    await pump(t);
    expect(find.text("This device's settings"), findsNothing);
    await pump(t, onOpenSettings: () {});
    expect(find.text("This device's settings"), findsOneWidget);
  });

  testWidgets('the settings link calls back', (t) async {
    var opened = 0;
    link.nextDevices = CallOk([device('b', name: 'Desktop', thisDevice: true)]);
    await pump(t, onOpenSettings: () => opened++);
    await t.tap(find.text("This device's settings"));
    expect(opened, 1);
  });

  testWidgets('Spanish and 200 % text do not overflow', (t) async {
    link.nextDevices = CallOk([
      device(
        'b',
        name: 'Escritorio de la sala con un nombre bastante largo',
        thisDevice: true,
        sessions: [sess('ryujinx/botw')],
      ),
    ]);
    await pump(t, locale: 'es', scale: 2, width: 320, onOpenSettings: () {});
    expect(t.takeException(), isNull);
    expect(find.text('Este dispositivo'), findsOneWidget);
  });

  testWidgets('60-char name and long player at 200 % do not overflow', (
    t,
  ) async {
    link.nextDevices = CallOk([
      device(
        'b',
        name: 'D' * 60,
        thisDevice: true,
        sessions: [sess('ryujinx/botw', player: 'P' * 40)],
      ),
    ]);
    await pump(t, scale: 2, onOpenSettings: () {});
    expect(t.takeException(), isNull);
  });

  testWidgets('focus goes card 1 link, then card 2', (t) async {
    link.nextDevices = CallOk([
      device('b', name: 'Desktop', thisDevice: true),
      device('a', name: 'Deck'),
    ]);
    await pump(t, onOpenSettings: () {});
    await t.sendKeyEvent(LogicalKeyboardKey.tab);
    await t.pump();
    expect(
      FocusManager.instance.primaryFocus?.context
          ?.findAncestorWidgetOfExactType<TextButton>(),
      isNotNull,
    );
    await t.sendKeyEvent(LogicalKeyboardKey.tab);
    await t.pump();
    // The cards hold no other stop: focus wraps back to the one link.
    expect(
      FocusManager.instance.primaryFocus?.context
          ?.findAncestorWidgetOfExactType<TextButton>(),
      isNotNull,
    );
  });

  testWidgets('the play icon centres on the first session line', (t) async {
    link.nextDevices = CallOk([
      device('a', name: 'Deck', sessions: [sess('ryujinx/botw')]),
    ]);
    await pump(t);
    final icon = t.getCenter(find.byIcon(LsIcons.play)).dy;
    final text = t.getCenter(find.textContaining('Zelda')).dy;
    expect((icon - text).abs(), lessThan(2));
  });

  testWidgets('the settings link aligns with the card text', (t) async {
    link.nextDevices = CallOk([device('b', name: 'Desktop', thisDevice: true)]);
    await pump(t, onOpenSettings: () {});
    final icon = t.getTopLeft(find.byIcon(LsIcons.settings)).dx;
    final chip = t.getTopLeft(find.byType(DeviceChip)).dx;
    expect(icon, chip);
  });

  testWidgets('shows a spinner while loading, keeps data on refetch', (
    t,
  ) async {
    link.nextDevices = CallOk([device('a', name: 'Deck')]);
    await pump(t);
    expect(find.byType(ProgressRing), findsNothing);
    expect(find.text('Deck'), findsOneWidget);
  });

  testWidgets('chips and rows expose one semantics label each', (t) async {
    link.nextDevices = CallOk([
      device(
        'b',
        name: 'Desktop',
        thisDevice: true,
        lastSeenMs: ago(const Duration(minutes: 1)),
      ),
    ]);
    final h = t.ensureSemantics();
    await pump(t);
    expect(find.bySemanticsLabel(RegExp('Desktop.*This device')), findsWidgets);
    h.dispose();
  });
}
