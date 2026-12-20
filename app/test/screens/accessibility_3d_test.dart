import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/app_controller.dart';
import 'package:lemusync/app/call_result.dart';
import 'package:lemusync/bridge/link/activity_model.dart';
import 'package:lemusync/bridge/link/devices_model.dart';
import 'package:lemusync/bridge/link/model.dart' as dto;
import 'package:lemusync/design/tokens/colors.g.dart';
import 'package:lemusync/screens/activity/activity_screen.dart';
import 'package:lemusync/screens/devices/devices_screen.dart';
import 'package:lemusync/screens/settings/settings_screen.dart';
import 'package:lemusync/screens/settings/settings_section.dart';

import '../support/fake_link.dart';
import '../support/fonts.dart';
import 'harness.dart';

/// The 3d screens (Activity, Devices, Settings and every section) at 200 %
/// text and 320 px in all four themes, plus focus order and reduce motion.
void main() {
  setUpAll(loadBrandFonts);

  late FakeDaemonLink link;
  late AppController c;

  void make() {
    link = FakeDaemonLink()
      ..nextActivity = CallOk([
        ActivityEntryDto(
          tsMs: BigInt.from(ago(const Duration(minutes: 2))),
          kind: ActivityKindDto.sync_,
          game: 'The Legend of Zelda: Breath of the Wild',
          player: 'Daniel',
        ),
        ActivityEntryDto(
          tsMs: BigInt.from(ago(const Duration(hours: 3))),
          kind: ActivityKindDto.error,
          code: 'backend_offline',
        ),
      ])
      ..nextDevices = CallOk([
        DeviceDto(
          id: 'deck',
          name: 'Steam Deck de la sala de estar',
          lastSeenMs: BigInt.from(ago(const Duration(minutes: 1))),
          thisDevice: true,
          sessions: [
            DeviceSessionDto(
              stream: 'ryujinx/botw',
              player: 'Ana',
              game: 'botw',
              sinceMs: BigInt.from(ago(const Duration(minutes: 5))),
            ),
          ],
        ),
        const DeviceDto(
          id: 'old',
          name: 'Old',
          lastSeenMs: null,
          thisDevice: false,
          sessions: [],
        ),
      ]);
    link.configValues['ui.language'] = '"system"';
    c = AppController(link)..start();
    addTearDown(c.dispose);
  }

  Future<void> open(
    WidgetTester t,
    Widget screen, {
    LsColors colors = LsColors.light,
    double scale = 2,
    double width = 320,
    double height = 800,
    bool reduce = false,
  }) async {
    t.view.physicalSize = Size(width, height);
    t.view.devicePixelRatio = 1;
    addTearDown(t.view.reset);
    make();
    await t.pumpWidget(
      harness(
        c,
        screen,
        colors: colors,
        scale: scale,
        width: width,
        height: height,
        locale: 'es',
        disableAnimations: reduce,
      ),
    );
    await feed(t, link, st: status(dto.StateDto.synced, lastSyncMs: 1));
    await t.pump();
    await t.pump();
    await t.pump(const Duration(milliseconds: 100));
  }

  for (final MapEntry(key: theme, value: colors) in themes.entries) {
    final screens = <String, Widget Function()>{
      'Activity': () => ActivityScreen(clock: () => now),
      'Devices': () => DevicesScreen(clock: () => now),
      'Settings': () => const SettingsScreen(),
      for (final s in SettingsSection.values)
        'Settings ${s.name}': () => Material(child: settingsPage(s)),
    };
    for (final MapEntry(key: name, value: build) in screens.entries) {
      testWidgets('$name at 200% and 320 in $theme: no overflow', (t) async {
        await open(t, build(), colors: colors);
        expect(t.takeException(), isNull);
      });
    }
  }

  testWidgets('Settings: Tab walks the sections in order', (t) async {
    await open(t, const SettingsScreen(), scale: 1, width: 390);
    final order = <String>[];
    for (var i = 0; i < SettingsSection.values.length; i++) {
      await t.sendKeyEvent(LogicalKeyboardKey.tab);
      await t.pump();
      final f = FocusManager.instance.primaryFocus!.context!;
      final texts = <String>[];
      void visit(Element e) {
        if (e.widget is Text) texts.add((e.widget as Text).data ?? '');
        e.visitChildren(visit);
      }

      (f as Element).visitChildren(visit);
      order.add(texts.firstWhere((x) => x.isNotEmpty, orElse: () => ''));
    }
    expect(order, [
      'Jugadores',
      'Almacenamiento',
      'Emuladores',
      'Notificaciones',
      'Idioma',
      'Avanzado',
      'Acerca de',
    ]);
  });

  testWidgets('Settings sections are labelled buttons in semantics', (t) async {
    await open(t, const SettingsScreen(), scale: 1, width: 390);
    final h = t.ensureSemantics();
    for (final label in ['Jugadores', 'Almacenamiento', 'Acerca de']) {
      expect(find.bySemanticsLabel(label), findsOneWidget);
    }
    h.dispose();
  });

  for (final (name, build) in <(String, Widget Function())>[
    ('Activity', () => ActivityScreen(clock: () => now)),
    ('Devices', () => DevicesScreen(clock: () => now)),
  ]) {
    testWidgets('reduce motion: $name runs no animation', (t) async {
      await open(t, build(), scale: 1, reduce: true);
      expect(t.binding.transientCallbackCount, 0);
    });
  }
}
